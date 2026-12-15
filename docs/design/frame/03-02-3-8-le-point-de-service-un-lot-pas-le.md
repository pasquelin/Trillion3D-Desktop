# frame — 3.8 Le point de service : un lot, pas le conducteur … 3.14 Ce que le design ne suppose pas de la machine (DEC-105)
Index : [frame.md](../frame.md)

### 3.8 Le point de service : un lot, pas le conducteur

**Ce qu'il est.** Pour une piste, le moment entre deux lots de pas où son monde est rentré. Le
conducteur ne fait que le **constater** (quelques lectures : demandes de module, numéro de vidage
des caches, pression, recompilation prête, redimensionnement demandé, échéance de relecture de la
topologie) et, si quelque chose attend, lance le **lot de service**. Rien ne s'exécute chez lui.

**Accord avec `core.md` (`428e254`), confirmé ici.** `core.md` écrit que `start`, `stop`, `trim`
et `settings_changed` sont acceptés à la frontière et exécutés au point de service suivant
« comme des tâches de service sur les workers, postées par le conducteur, jamais sur son thread »,
chacune avec un `ServiceContext` qui prête le `&mut World` de chaque piste rentrée qu'elle touche,
les autres pistes continuant. **Ce design le confirme** et en donne la forme : ces tâches de
service sont les nœuds d'**un lot** (`run_graph_owned`), dont l'entrée possédée contient les mondes
des pistes rentrées concernées et les `RunningModule` à servir (prêtés par la façade, rendus à la
fin) ; le `ServiceContext` est ce que reçoit un nœud exclusif de ce lot. C'est la seule façon, en
Rust sûr, de prêter `&mut World` à une tâche sur un worker : le monde doit lui être déplacé. Une
piste dont le lot de pas est en vol est servie à son retour, par un lot à elle.

**Le lot de service** — graphe, dans cet ordre (une dépendance du nœud suivant sur le précédent,
pour que l'ordre soit le même à chaque partie et que le relevé le reproduise) :

| # | Nœud | Genre | Ce qu'il fait | Budget |
|---|------|-------|---------------|--------|
| S1 | **registre des réglages ▪** | exclusif ; seulement dans le lot de la piste principale, quand des entrées attendent | l'écrivain des **valeurs** du registre (`reglages.md` §3.10, point 12 du tour d'accord ; la naissance et le retrait d'une piste sont écrits par S2, ci-dessous) : le registre et les entrées partent dans l'entrée possédée du lot ; validation, résolution, version v ; v est déposée dans la file datée de chaque piste, au premier pas qu'elle n'a pas commencé ; elle s'applique à l'étape 1c (§3.7) | ≤ 1 µs par réglage scalaire changé (`reglages.md`) ; hors du budget de la piste quand aucune autre tâche n'attend |
| S2 | **commandes globales ▪** | exclusif ; lot de la piste principale | les commandes de portée globale acceptées à la frontière de la piste principale (`commandes.md` §3.15), qui touchent plusieurs mondes, les modules ou les pistes : **création et retrait de pistes** (ci-dessous) ; leur réponse part ensuite. S2 n'écrit **jamais** un document de scène : une commande globale qui en concerne un (fermeture du projet, fichier changé sur le disque) dépose une demande que le S4 de la piste d'édition exécute (`scene.md` §3.15) | sous le budget du lot |
| S3 | **modules ▪** | exclusif | `stop`, puis `install` d'un module allumé (la part de `start` qui pose dans le monde ce que `prepare` a construit en travail de fond, point 3 du tour d'accord), puis `settings_changed` des modules dont un ensemble a changé, chacun avec son `ServiceContext` ; **c'est S3 qui pose le `ModulePresence` du module** : à « présent » quand `install` a réussi, à « absent » au début de `stop` | une part du budget du lot : `module.install_budget_fraction` (`core.md`) **du budget du lot**, pour `stop`, `install` et `settings_changed` ensemble (ci-dessous, « Sa borne ») ; un module qui ne tient pas reste `pending` et continue au service suivant ; **tant que les graphes qui correspondent au nouveau jeu de modules de la piste ne sont pas compilés, S3 ne touche pas au module** : il reste `pending`, et rien ne change au service suivant non plus jusqu'à ce qu'ils le soient |
| S4 | **projection de scène ▪** | exclusif | `apply_pending(track, &mut World, budget)` de `t3dd_scene` (`scene.md` `35b7bf8`, §3.11), et rien d'autre : **aucune session de scène n'est prêtée** au lot, tout l'état de la scène propre à la piste vit dans son monde (une ressource), ce qui laisse deux lots de service de deux pistes tourner ensemble sans partager quoi que ce soit ; la scène y **emploie** `CreationBatch` / `World::apply_creation_batch` pour poser ce qu'elle charge ; elle y réserve les handles d'un chargement par `World::reserve_entities` **par tranches** (au plus `scene.load.reserve_chunk` entités par tranche, sous le budget), pendant que le travail de fond remplit les tranches déjà réservées ; elle y remplace un document relu (`scene.reload`) ; elle y exécute les demandes déposées par S2 (`scene.md` `379ff38`) ; seulement si la scène a annoncé du travail pour cette piste (une lecture atomique sinon) ; une tranche de groupes entiers | `ecs.apply.batch_budget_fraction` × pas nominal (`ecs.md`, 0,125 : 1,04 ms à 120 pas par seconde), borné par ce qui reste du budget du lot ; mode `at_once` : ci-dessous |
| S5 | vidage des caches | parallèle, puis exclusif | vidage des caches : un nœud parallèle par magasin (`trim_nodes` de `ecs.md`), qui vide son magasin par sa part du stockage ; puis un nœud exclusif, qui a l'entrée en `&mut`, appelle `World::trim` pour ce qui n'est pas d'un magasin (voies, files, listes du plan, journal, ressources), puis vide les modules servis (`RunningModule::trim(&mut self, …)`) module après module, en sautant un module dont le `ModulePresence` est à « absent » ; un module arrêté par le S3 du même lot porte un `ModulePresence` à « absent » : l'ordonnanceur ne joue aucun de ses nœuds. `release_capacity` des emplacements de la piste. `ServiceBundle::served` reste ce qui possède les modules servis ; aucun nœud parallèle ne touche l'entrée du lot. En P1, un magasin ne disparaît pas d'un monde en marche (`ecs.md` §3.2, §3.4) | ce qui reste du budget du lot : les nœuds des magasins en parallèle, puis le nœud exclusif des modules, qui s'arrête au budget entre deux modules ; un `trim` inachevé reprend toujours au service suivant, magasin par magasin ou module par module |
| S6 | **liaison et installation ▪** | exclusif | lie et installe le graphe de pas (et, pour une piste `predicting`, son graphe de resimulation, §3.15), et lie le graphe de service suivant ; si la liaison ou l'installation est refusée (`BindRefused`, `task.inbox_too_small`), l'ancien graphe sert jusqu'au service suivant, et les nœuds d'un module que S3 vient d'arrêter n'y font rien : leur `ModulePresence` est à « absent ». Pour lier, S6 crée une `StorageBinding` (`World::storage_binding()`), la passe à `CompiledGraph::bind`, puis la rend ; il installe par `Scheduler::install_graph(slot, BoundGraph)` : c'est le seul endroit où un graphe **de pas** est remplacé, puisque aucune exécution du graphe de pas de la piste n'est alors en vol (son monde est dans l'entrée du lot de service) ; le graphe de service en vol n'est jamais remplacé par S6, le conducteur installe le graphe lié au retour du lot. Un `bind` refusé (`task.bind_failed`) rend le graphe compilé, repris au service suivant ; un nœud lié à un thread y réserve sa place dans la boîte de ce thread, et une boîte trop petite refuse l'installation (`task.inbox_too_small`) : l'ancien graphe reste, l'erreur est rendue à la commande qui a demandé le changement ; les nœuds du graphe lié prennent leur `StorageShare` par `StorageBinding::share` pendant la liaison (jamais dans un pas : `EcsError::ShareInStep`) ; les parts de l'ancien graphe sont rendues avec lui ; redimensionnement de l'anneau ou de l'historique si demandé ; si la cadence change (`reload(resource("track_clock"))`, §3.3), nouvelle ancre, anneau rechargé avec les défauts `auto` dérivés recalculés, historique des pas refait | — |

Un nœud parallèle sans travail a un plan nul et finit sur place ; un nœud exclusif n'a pas de plan
(`ExclusiveTask`, `ordonnanceur.md` §4) : sans travail, il rend `Continue` dès sa première lecture.
Dans les deux cas, cela ne coûte qu'un appel. **Pourquoi cet ordre** : les réglages
d'abord, pour que l'installation et la projection voient les valeurs de la version qu'ils
accompagnent ; les pistes avant les modules, pour qu'un module allumé au même point de service
soit installé aussi dans un monde qui vient de naître ; les modules avant la projection, pour qu'une
scène qui nomme les composants d'un module allumé par la même commande les trouve ; le vidage des
caches après tout ce qui alloue ; l'installation du graphe en dernier, quand les systèmes à
inscrire sont connus.

**Compiler, lier, installer ; qui installe le graphe de service.** Tout graphe est compilé hors de la frame par un travail de fond, sans le monde ; lié dans le lot de service, hors d'un pas ; installé ensuite. Le graphe de pas est lié et installé par S6 ; le graphe de service est lié par S6 et installé par le conducteur au cycle où le lot de service rentre, avant le lot suivant de la piste. Un graphe qui n'est pas lié n'est jamais installé. Le graphe de service d'une piste est installé par le
conducteur, entre deux lots de cette piste : avant son premier lot, puis au retour de son lot de
service, quand aucun de ses lots n'est en vol. Le nœud S6 ne remplace que le graphe de pas. Ce que
cela coûte au conducteur : une prise exclusive de la cellule de l'emplacement et un échange de
pointeur (`ordonnanceur.md` §3.7), sans allocation ni compilation, puisque le graphe a été compilé
hors de la frame par un travail de fond et lié par S6 (ou S2) dans le lot qui vient de rentrer ; il le fait au cycle où le lot de service rentre, **avant** de lancer le lot
suivant de la piste, qui part donc toujours avec le graphe à jour. Un graphe de service compilé
mais pas encore lié attend le service suivant ; l'ancien graphe sert d'ici là.

**Changer le jeu de modules d'une piste.** Un changement du jeu de modules d'une piste se fait en deux temps : d'abord les graphes qui lui correspondent sont compilés, hors de la frame ; puis, à un même point de service, S3 arrête ou installe le module, S6 lie et installe le graphe de pas et lie le graphe de service, et le conducteur installe le graphe de service au retour du lot. Le pas suivant ne joue jamais un nœud d'un module arrêté. Un nœud dont la cible a disparu ne joue rien (plan nul pour un nœud parallèle ; fin sur place pour tout nœud d'un module absent) et ne prend aucun accès. L'hôte des modules crée, à l'étape `declare` de chaque module, un `ModulePresence` à « absent », qu'il passe à chaque nœud du module par `NodeSpec::presence` ; le nœud S3 le pose à « présent » quand `install` a réussi et à « absent » au début de `stop`. Tout nœud d'un module absent, de pas ou de service, parallèle ou exclusif, finit sur place sans plan ni tâche (`ordonnanceur.md` §3.7, étape 2) et ne prend aucun accès : le pas suivant ne joue jamais un nœud d'un module arrêté, même si le nouveau graphe n'a pas pu s'installer.

**Créer et retirer une piste** (demande de `scene.md`). `scene.open {into: new_track}` est un
travail de fond qui décode et prépare ; à sa fin, une commande globale « piste nouvelle pour ce
document » passe au nœud S2 : un monde neuf est créé (`World::with_reserved_id`, `ecs.md`), la piste est
ajoutée à la table du conducteur au retour du lot (la table grandit, §3.4), **en pause**, et sa
projection initiale arrive par S4 aux points de service suivants. **Ses premiers graphes** : Une commande qui crée une piste n'arrive au nœud S2 qu'avec les deux premiers graphes de la piste déjà compilés, par le travail de fond qui prépare la piste. S2 crée le monde et lie les deux graphes (trois pour une piste qui naît `predicting`, §3.15) ; le conducteur les installe tous au retour du lot, avant le premier lot de la piste. Une piste n'existe jamais sans ses graphes. Pour une piste qui naît, le travail de fond qui la prépare réserve l'identité de son monde par `WorldId::reserve()`, compile ses deux graphes pour `ReservedWorldId::id()`, puis remet la réservation au lot de service ; le nœud S2 crée le monde par `World::with_reserved_id`, qui consomme la réservation, et lie les deux graphes à ce monde : la comparaison des identités à la liaison tient alors telle quelle, pour une piste qui naît comme pour une piste qui tourne. **Ses réglages naissent au même
nœud** : après avoir créé le monde, S2 appelle `track_born(track, scene)` sur le registre des réglages,
qui est dans l'entrée possédée du lot (S2 est exclusif) ; le registre résout les réglages
`scope = track` de cette piste et rend leurs copies publiées, insérées dans le monde avant son pas
0. S1 ne peut pas le faire : il passe avant S2 et ne sait pas si la commande qui crée la piste va
réussir. Au retrait d'une piste, S2 appelle le pendant (`track_removed(track)`), qui retire ses
valeurs du registre. La règle « un seul écrivain » se lit donc ainsi : le registre n'est écrit que
par des nœuds exclusifs du lot de service de la piste principale, l'un après l'autre — S1 pour les
valeurs, S2 pour la naissance et le retrait d'une piste. La relancer est l'affaire de
`scene.md` : le réglage `scene.load.resume` (`at_end` par défaut, ou `never`) ; une piste d'édition
n'est jamais relancée. À la fermeture d'un document qui l'a créée, une commande globale
retire la piste : son lot de pas n'est plus relancé ; au retour de son monde, S2 l'arrête (les
modules en retirent leurs copies, `reglages.md` §3.9) et le monde est rendu par une tâche de fond.
Ce design ne déclare donc ni `world.create` ni `frame.track.create` : une piste naît avec un monde,
et c'est la commande qui crée le monde (`scene.open`, ou un outil de test) qui la demande.

**Le mode `at_once` de `scene.md`** (« tout appliquer en une fois, au-delà du budget », pour un
écran de chargement). Le lot de service le permet sans rien bloquer d'autre : S4 reçoit alors un
budget **illimité** pour cette piste, et applique toute la projection en un lot. Ce que cela
coûte, et à qui :
- **la piste chargée** ne joue aucun pas pendant ce lot (elle est de toute façon en pause tant
  qu'elle charge) : c'est la « frame longue » annoncée, mesurée et relevée
  (`frame.service.overrun`, durée) ;
- **les autres pistes** continuent leurs lots ; elles ne partagent que les workers : sur une
  machine à peu de cœurs, leurs pas peuvent prendre du retard, qui est compté comme tout retard
  (rattrapage, puis abandon) ;
- **l'étage d'images** continue : il présente les autres pistes et, pour la piste chargée, son
  dernier état publié (rien, si elle vient de naître) ; P2 peut y montrer un écran de chargement.
  Aucune image n'attend le lot ;
- le conducteur n'est pas touché : il dort et décide comme d'habitude.

`at_once` n'est permis que pour une piste en pause (une piste qui joue passe en `progressive`, et
la réponse le dit par l'avertissement `scene.reveal_downgraded`) : un monde qui simule ne doit pas sauter de temps pour un chargement.

Hors du lot, sans monde : le conducteur poste la tâche de vidage du journal si un anneau est non
vide, et, au plus une fois par `task.topology.reread_interval_ms` (2 s par défaut,
`ordonnanceur.md` §3.15), la **tâche de relecture de la topologie** ; il ne la fait pas lui-même
(une relecture complète coûte 2,96 µs au p99, plus que sa borne de cycle : `prep-ordonnanceur` E, machine de
mesure seulement, commit mesuré `51bdf39`, versé en `6312072`). Aucun réveil n'est ajouté :
ces deux constats ne se font qu'à un cycle qui a lieu de toute façon (retour d'un lot) ; quand tout
dort, rien n'est relu, et la relecture se fait au premier lot qui suit le réveil.

**Sa borne.** Hors du mode `at_once`, un lot de service s'arrête de lui-même au budget
`frame.service.budget_fraction` (un quart du pas nominal de la piste : 2,1 ms à 120 pas par
seconde) ; ce qui reste continue au point de service suivant. Les pas de la piste attendent donc
au plus ce budget ; c'est compté et relevé (`frame.service.deferred_ticks`). Ces budgets sont des
fractions du pas : à 120 pas par seconde, les points de service sont deux fois plus fréquents et
deux fois plus courts qu'à 60, et ce qu'un chargement progressif ou une file de commandes avance
**par seconde** ne dépend pas de la cadence.

**Les budgets des nœuds sont des parts du budget du lot** (amendement du 2026-11-19). Le lot tient au
plus `frame.service.budget_fraction` du pas ; aucun nœud n'a un budget qui le dépasse, et leurs parts
se prennent dans ce budget, dans l'ordre des nœuds : S3 (`stop`, `install`, `settings_changed`
ensemble) a au plus `module.install_budget_fraction` **du budget du lot** (le réglage de `core.md`,
lu comme une fraction du lot et non du pas : avec son défaut de 0,25, 1/16 du pas, 0,52 ms à 120 pas
par seconde, et les trois autres quarts restent aux autres nœuds, ce que dit son raisonnement) ; S4
a `ecs.apply.batch_budget_fraction` du pas, borné par ce qui reste du lot ; S5 a ce qui reste.
Un nœud qui atteint sa part s'arrête entre deux unités (un module, un groupe, un magasin) et reprend
au service suivant. `core.md` définit `module.install_budget_fraction` ainsi, comme une part du
budget du lot de service.

**Ce qui ne passe jamais au point de service** : ce qui lit un fichier ou compile. C'est la coupe de
`start` en `prepare` (travail de fond, bande `Deferred`, sans le monde) et `install` (nœud S3, sous
le budget), retenue par le tour d'accord (point 3) : `module.enable` rend `pending` jusqu'à
l'installation.

**Un document de scène et ses pistes** (point 12 du tour d'accord, réponse de `scene.md`
`35b7bf8`, §3.15). Un document est écrit par la **frontière de sa piste d'édition** (nœud 1) ou par
le **nœud S4 de cette même piste**, jamais ailleurs : il vit dans le monde de cette piste, qui n'a
qu'un écrivain à la fois par possession. Une commande sur un document arrive à la bonne piste par
le champ `track` de son enveloppe ; arrivée à une autre, elle est refusée (`scene.wrong_track`).
Les autres mondes cibles reçoivent leurs paquets de projection par leur file datée (nœud 1 (e)),
relevés et rejoués à leur pas.

**Pendant ce temps** : les autres pistes continuent leurs lots ; l'étage de sortie continue ses
images, avec les emplacements déjà publiés, et l'interpolation de la piste servie reste sur son
dernier pas (rien de nouveau n'est publié) ; un module dont les données vivent dans l'étage de
sortie (P3) est servi par un lot qui possède l'état de la sortie, et les images sautées pendant ce
lot sont comptées (`frame.image_skipped`).

### 3.9 Publication par pas et interpolation

**Ce que la simulation publie.** Au nœud 9 de chaque pas, les tâches d'extraction lisent les
lignes **marquées pendant ce pas** (marques de ligne de `ecs.md`), par le filtre
`AnyRowsChanged<(GlobalPlacement, LatePresented, CpuInterpolated)>` que `ecs.md` fournit (§3.7,
`15dd586`), et écrivent,
dans la case de chacun de leurs blocs (sortie rangée par bloc, §3.6), des enregistrements de 64
octets, alignés sur 16 ; le bilan échange ensuite chaque case contre une voie de l'emplacement :

| Champ | Taille | Pourquoi |
|-------|-------:|----------|
| indice d'instance | 4 | l'index de l'entité dans son monde, sans sa génération, en P1 comme en P3 ; chaque consommateur le traduit dans ses propres tables : le rendu, sur la carte, par sa table entité → place (`renderer.md` §3.4, §3.5), si bien qu'un même enregistrement sert au rendu, aux lumières et aux autres *(amendement 55 point 1, demande F-R1 de `renderer.md` ; brouillon, à valider par l'agent qui conduit, DEC-233 ; remplace « indice dense que le rendu attribue (P3) ; en P1, l'index de l'entité ; l'attribution est une exigence transmise au design du rendu (P3) »)* |
| drapeaux | 4 | téléportation, cisaillé, apparition, disparition, entrée et sortie des ensembles `LatePresented` et `CpuInterpolated` (§3.12) |
| position, partie haute | 12 | `f32` de la position `f64` |
| position, partie basse | 12 | `f32` du reste (`p − haute`) : la carte graphique, qui n'a pas de `f64` sous Metal, reconstruit une position relative à la caméra exacte au millimètre loin de l'origine, en soustrayant d'abord les parties hautes |
| rotation | 16 | quaternion `f32` |
| échelle | 12 | `f32` |
| réserve | 4 | alignement |

Une voie par bloc changé : l'ordre des enregistrements est celui des blocs, le même à chaque
partie et quel que soit le nombre de workers. Le nœud 10 relève la longueur de chaque voie à la
fin du pas : c'est l'index des segments, par pas. Les entités immobiles ne coûtent rien, une fois reçues par la publication complète qui ouvre la suite (amendement 21 point 1). Les modules
publient de même leurs canaux (P3 : lumières ; P6b : os) ; `reglages.md` y publie les ensembles
de réglages dont le tic a avancé (son attente 2).

**Qui garde l'état précédent (B5).** Personne dans le monde (`ecs.md` §3.12) ; et l'extraction n'en
a pas besoin non plus. La règle de l'interpolation n'utilise que le **dernier état publié** :

> à la réception de l'état de fin du pas k, `(t_{k+1}, état)` : `précédent ← dernier.état`
> (ou `état` si téléportation), `dernier ← (t_{k+1}, état)`.

C'est juste même si l'entité n'a pas bougé à chaque pas : son état au début du pas k **est** son
dernier état publié. Vérifié le 2026-11-17 par un test compilé contre une vérité calculée, avec des
pas sans mouvement et des rafales : écart nul. Le consommateur — la carte graphique pour le rendu,
l'interpolateur du processeur pour le reste — garde donc deux états par entité **en mouvement**.

**Deux consommateurs, et pourquoi le rendu interpole sur la carte graphique (B4).** Ce que coûte
chaque voie, calculé sur la taille des données (états de 52 octets, sortie de 40 octets, l'index
de l'état et le pas du dernier état compris) :

| Entités en mouvement | **Processeur à chaque image** : relire précédent et dernier, écrire la sortie (≈ 152 o par entité) | même chose à 120 images par seconde | **Carte graphique** : processeur à chaque pas = écrire les changements (64 o par entité changée) ; à chaque image = un nombre (l'instant affiché) | processeur, à 120 pas par seconde (défaut, DEC-116) |
|---:|---:|---:|---:|---:|
| 10³ | 152 Kio | 18 Mio/s | 64 Kio par pas | 7,7 Mio/s |
| 10⁵ | 15 Mio | 1,8 Gio/s | 6,4 Mio par pas | 768 Mio/s |
| 10⁶ | 152 Mio | **18 Gio/s** | 64 Mio par pas | 7,7 Gio/s |

**Ce que la cadence de 120 change à ce calcul.** L'écriture des changements se fait à chaque pas,
dans les deux voies : la voie « processeur à chaque image » la paie **et** ajoute sa relecture par
image. À 120 pas par seconde, cette écriture double (7,7 Gio/s à 10⁶ entités qui bougent à chaque
pas, contre 3,8 à 60) : l'écart entre les deux voies se resserre, sans s'inverser (18 Gio/s de plus
par image côté processeur, contre un nombre par image côté carte graphique). La décision reste
donc la même ; ce qui change est le coût de la publication elle-même, qui suit la cadence.

Le temps se lit en divisant par le débit mémoire du processeur, que le banc préparatoire a mesuré
(Q-W7, ci-dessous). Règle de Q-W7 : le temps de la voie « processeur à
chaque image » à 10⁶ entités est publié ; si la publication à 10⁶ entités ne tient pas sous
1,5 ms sur les workers de frame, le design le dit et propose l'amendement
« colonnes à double tampon » (§11) ; depuis DEC-223, c'est un point à trancher par la mesure (TM-F2,
ci-dessous). À 120 pas par seconde, 1,5 ms est 18 % d'un pas (9 % à 60) :
le seuil reste celui de la demande de banc, et le rapport de P1 dit la part du pas qu'il prend.
**Mesuré (Q-W7), sur la machine de mesure seulement** : la publication de 10⁶ entités prend **1,68 ms
sur 8 workers**, au-dessus du seuil de 1,5 ms ; la voie « processeur à chaque image » (D1) 1,98 ms ; le
débit ne monte plus au-delà de 5 à 7 threads et **s'effondre à 11 et 12** (tous les cœurs pris, les
threads se gênent) ; à 5 threads, la publication tient (1,22 ms). D'où deux changements :
- **le nombre de threads de la publication devient un réglage**, `frame.publish.threads`, dont le défaut
  se lit de faits (DEC-105) :
  - **le fait `memory.copy_saturation_threads`** : le nombre de threads au-delà duquel le débit de copie
    du processeur cesse de monter. Une tâche de fond de la boucle le mesure par une courte série de
    copies (jamais dans une frame), la façade le publie, et il est **absent** tant que la mesure n'est
    pas faite. La valeur est propre à la machine : elle se range **par machine**, dans le dossier de
    cache de l'utilisateur (le fait `os.user_cache_dir`), jamais dans le projet ; sans ce dossier, elle
    ne vit que le temps du processus, et la mesure se refait au lancement suivant. Un changement de
    topologie (`task.topology.changed`) la rend absente et relance la mesure ;
  - **le repli, tant que le fait est absent** : le nombre d'unités disponibles du **niveau de cœurs le
    plus rapide que le processus a le droit d'employer** (`cpu.levels`, le premier niveau dont `CpuLevel::units_in_use` n'est pas nul, amendement 21 point 38), borné par le nombre de workers de frame.
    Sa raison : la mesure montre que l'effondrement vient quand les threads débordent sur tous les cœurs
    (11 et 12 sur cette machine), pas tant qu'ils restent sur un seul niveau ; ce fait existe sur toutes
    les plateformes (`t3dd_topology`, une seule ligne sur une machine d'un seul niveau), et il ne
    suppose rien de la machine. Ce n'est pas l'optimum (8 threads donnent 1,68 ms ici, contre 1,22 ms à
    5) : c'est une borne sûre jusqu'à la mesure ;
  - jamais « tous les workers » par principe. Coût pour un jeu : quelques millisecondes de fond au
    premier lancement sur une machine, puis rien ;
- **le double tampon de colonnes** (§11) ne se décide **qu'après la remesure de la partie D au calme** :
  d'autres programmes prenaient des cœurs pendant la mesure, ce qui pénalise surtout les nombres de
  threads proches du nombre de cœurs. **À trancher par la mesure (TM-F2, §13)** : *défaut pris en
  attendant* : **pas de double tampon** ; la publication copie les seules entités qui ont bougé, sur
  `frame.publish.threads` threads (défaut dérivé ci-dessus) — à 5 threads, la mesure chargée tient déjà
  le seuil (1,22 ms) ; *banc* : `prep-frame-attente`, partie D au calme (série de nuit) ; *règle* : le
  budget absolu de Q-W7 (10⁶ entités publiées sous 1,5 ms sur les workers de frame, au meilleur nombre
  de threads mesuré) ; tenu, pas de double tampon ; manqué au calme, le design propose l'amendement
  « colonnes à double tampon », qui touche aussi `ecs.md`. Ce qui reste derrière une interface pour que
  ce changement ne touche pas le reste : la publication ne lit les colonnes que par les marques de
  ligne et le placement d'`ecs.md` (`GlobalPlacement`, `frame-L4`), et l'emplacement ne publie que des
  voies (§3.6) ; ni les consommateurs (interpolation, rendu) ni le format des voies ne changeraient.
Les autres plateformes restent conçues, à mesurer : le point de saturation de 5 à 7 threads est celui
d'un M2 Max.
Même sans ce chiffre, la décision se prend
maintenant : la voie « processeur à chaque image » fait parcourir à 10⁶ entités 18 Gio par
seconde de mémoire pour un résultat que la carte graphique obtient en lisant deux états de plus
dans une passe qui lit déjà les transformations.

- **Le rendu (P3) interpole sur la carte graphique.** Rien n'est supposé de la mémoire (DEC-148,
  seconde passe) : P2 lit si la mémoire est partagée entre le processeur et la carte graphique
  (fait `gpu.memory_unified`), et il y a **deux chemins écrits**. Mémoire partagée (la machine de
  mesure, les téléphones, beaucoup de consoles) : les voies de l'emplacement **sont** des tampons
  visibles par la carte graphique (P2 les alloue) ; l'extraction y écrit directement, sans copie de
  plus. Carte graphique séparée, avec sa mémoire et un bus à franchir : les voies sont copiées
  **une fois par pas**, jamais par image, et le coût de ce transfert se mesure (DEC-173) ; la forme
  de la copie est une exigence transmise aux designs de la carte graphique (P2) et du rendu (P3).
  Par pas, la carte graphique range les changements dans deux tableaux d'instances (précédent,
  dernier) ; par image, le processeur ne pose que l'instant affiché, et le nuanceur qui lit les
  transformations des instances interpole. Coût processeur par image : **constant**, quel que soit
  le nombre d'entités, sur les deux chemins. Plusieurs cartes graphiques : chacune a ses tampons ;
  le choix de celle qui rend est à P2.
- **Le processeur interpole seulement ce dont le jeu a besoin de ce côté** : la caméra, l'écouteur
  et les sources du son (P6b), les points d'ancrage d'interface au-dessus d'objets (P3b), ce que
  le curseur peut désigner (P3b), et l'étage de sortie d'essai de P1. L'ensemble suivi est celui des entités qui portent le commutateur
  `CpuInterpolated` (§3.12, avec ses commandes) ; chaque consommateur lit dans `CpuInterpolation`
  les entités qui l'intéressent ; le coût est proportionnel à cet ensemble, pas au monde.
- **Bascule** : `frame.interpolation.render_path = auto` vaut « carte graphique » dès qu'un étage
  de rendu existe, « processeur » sinon (hôte sans GPU : rien à rendre, rien à interpoler hors de
  l'ensemble inscrit). Une petite population coûterait peut-être moins sur le processeur qu'un envoi à la
  carte graphique `[à mesurer : P3, seuil en nombre d'entités en mouvement]` : P3 mesure le seuil et peut faire de `auto` une règle à seuil,
  sans changer ce que publie l'emplacement.

**L'extraction ne copie que ce qui a vraiment bougé (B5), accordé avec `ecs.md` (`dca7ceb`,
§3.12).** La propagation écrit `GlobalPlacement` par `set_if_changed` ou par la tranche suivie, qui
compare de même : une ligne n'est marquée que si sa valeur change, quelle que soit la façon dont le
jeu a écrit `Placement`. L'extraction lit ces marques : un mouvement de 10 % des entités écrit par
tranches ne fait copier que ces 10 %. Le saut voulu se lit par le bit de téléportation du magasin
de `Placement`, effacé après la publication ; le saut d'un pas raté est reporté sur la publication suivante (amendement 21 point 33).

**Le placement global est affine** (`ecs.md` : position `f64` et matrice 3 × 3 `f32`, pour porter le
cisaillement d'un enfant tourné sous un parent étiré). L'enregistrement de 64 octets garde sa forme
(position haute et basse, rotation, échelle) : une matrice sans cisaillement se publie exacte ; une
matrice cisaillée se publie par sa décomposition polaire la plus proche, avec le bit « cisaillé »
dans le champ des drapeaux, et se compte (`ecs.spatial.sheared_rows`). La forme matrice exacte
d'un enregistrement cisaillé est au design du rendu (P3), qui lira ce bit ; l'interpolation du
processeur l'interpole comme les autres, ce qui est exact pour tout ce qui n'est pas cisaillé.

**L'instant affiché et le mode `auto` (A2, B3).** L'image montre l'instant `τ = début de
l'image − D`, où **D est le retard de publication** : du moment où un pas est dû au moment où sa
publication est prise, mesuré sur les derniers pas (le centile `frame.interpolation.delay_quantile_permille` sur
`frame.interpolation.delay_window_ticks` pas), plus une marge (`delay_margin_fraction`). Comme le
pas k part au début de son intervalle (§3.3), l'état de fin du pas est publié en avance sur le
temps réel ; D ne couvre que le calcul, pas un pas entier. D varie lentement, d'au plus
1/`frame.interpolation.delay_slew_fraction` de pas par image, pour que l'image ne saute pas (au retour d'un cas qui montre le dernier pas, D est pris entier, sous le fondu du cas : amendement 21 point 35) ; une
image qui arrive avant la publication qu'il lui faut garde le dernier état (ou extrapole, si c'est
le mode, jusqu'à `frame.interpolation.extrapolate_max_ticks` pas au plus, puis garde l'état
extrapolé) et le compte (`frame.interpolation.starved`), et D augmente de
1/`frame.interpolation.starved_raise_fraction` de pas.

**Le centile en temps constant, sans allocation.** Les retards des pas de la fenêtre sont gardés
dans un anneau de `delay_window_ticks` valeurs, réservé quand le réglage prend effet, et comptés
dans un histogramme fixe de 64 classes en progression géométrique, d'un 256ᵉ de pas à 4 pas (une
classe couvre environ 12 % de sa valeur), plus une **dernière classe ouverte** pour tout retard
au-delà de 4 pas (à 120 pas par seconde, les classes fermées vont de 33 µs à 33 ms). Chaque pas
ajoute une valeur et retire la plus ancienne (deux incréments) ; le centile se lit en parcourant au plus 65 compteurs. S'il tombe dans une classe fermée, D prend sa
borne haute, ce qui l'arrondit vers le haut ; s'il tombe dans la classe ouverte, D prend la
**valeur brute** la plus grande parmi les retards de cette classe encore dans la fenêtre, tenue
par une file monotone (pas, valeur) réservée pour `delay_window_ticks` entrées : chaque valeur y
entre et en sort une fois, coût constant amorti. Aucun retard n'est donc ramené à 4 pas, et D
n'est jamais sous-estimé, même sur une petite machine où un pas met plus de 4 pas à être pris. Coût :
constant, quelle que soit la fenêtre ; zéro allocation ; fait par le nœud exclusif du lot d'image
qui prend les emplacements, jamais par le conducteur.

Quatre modes (`frame.interpolation.mode`), dont `auto` par défaut :

| Rapport entre la cadence des images R_i et celle des pas R_s | Ce que fait `auto` |
|---------------------------------------------------------------|--------------------|
| R_i = R_s, à la tolérance de verrouillage près | **verrouillage de phase** : le pas part D avant le début de l'image ; chaque image montre exactement le pas qui vient d'être publié (α = 1) : ni retard d'interpolation, ni saccade |
| R_i = m·R_s, m entier (images à 240 et pas à 120 ; images à 120 et pas à 60) | verrouillage de phase et interpolation : m images par pas, à α régulièrement espacés |
| R_s = m·R_i (pas à 120, images à 60 : le cas d'un écran à 60 Hz avec la cadence par défaut) | verrouillage de phase : les m pas d'une image partent en un lot juste avant elle, et l'image montre le dernier (α = 1) |
| aucun rapport simple, ou cadence variable de l'écran | interpolation avec D mesuré, sans verrouillage |
| **seconde passe (T-CPU-21, DEC-154)** : cadence variable de l'écran, et l'horloge de présentation dit qu'une image peut partir dès qu'elle est prête (`PresentationClock::may_follow_sim`, §3.16) | **`follow_sim`** : l'image part quand le pas vient d'être publié et montre ce pas (α = 1), dans la plage de l'écran ; latence minimale, aucune interpolation. Le défaut final de ce cas se décide en P2 sur B7 (`bench/frame-pipeline`, « allure ») : tant qu'il n'est pas décidé, `auto` le prend seulement si l'horloge le permet |

`interpolate`, `latest`, `extrapolate` et, depuis la seconde passe, `follow_sim` forcent un comportement pour tous les cas (`follow_sim` forcé sur un écran qui ne l'admet pas est refusé avec sa raison, `frame.follow_sim_unavailable`). La tolérance
de verrouillage (`frame.cadence.lock_tolerance_ppm`) couvre les écrans à 119,88 Hz face à des pas
à 120, et à 59,94 Hz face à deux pas par image : la simulation suit alors l'écran et dérive du temps réel d'au plus cette tolérance, sans
effet sur ce qu'elle calcule.

**Ce que P2 doit fournir pour que la règle s'applique** : depuis la seconde passe (T-LAT-8,
DEC-154), un **contrat commun à toutes les plateformes**, l'horloge de présentation
(`PresentationClock`, §3.16), et non plus la seule interface d'Apple : la cadence nominale de l'écran
où se trouve la fenêtre et sa plage de cadence variable, l'**heure d'affichage visée** de l'image
suivante, la **fin GPU** de la précédente, l'heure réelle d'affichage rapportée, l'état de la
génération d'images, la cadence d'images choisie (limiteur), et un **événement** quand la fenêtre
change d'écran ou que la cadence change. Chaque plateforme la remplit (Apple : lien d'affichage de
Metal ; Windows : file d'images attendable de DXGI ; Vulkan : heures de présentation
`present_timing`, sinon `present_wait` ; Android : chorégraphe et bibliothèque de rythme des
images) ; en P1, l'étage d'essai en donne une simulée. **Quand l'écran change en marche**, le nœud exclusif de l'image de chaque étage (`OutputCadence::choose`, jamais le conducteur, comme pour D)
recalcule le cas à l'image suivante ; D et le verrouillage passent à la nouvelle valeur en
`frame.interpolation.blend_ticks` pas (par défaut `auto` : 67 ms, `frame.interpolation.blend_span_ms`,
convertis en pas à la cadence de la piste, DEC-224 ; §3.14), pour que l'image ne saute pas : jamais vers un instant plus ancien que celui de l'image précédente, dessinée en `interpolate` pendant un fondu vers un cas dont le mode montre le dernier pas, D pris entier au retour à un cas mesuré (amendement 21 point 35) ; le changement est émis
(`frame.cadence_changed`). En P1, l'étage d'essai joue le rôle de l'écran avec
`frame.output.rate_hz`.

### 3.10 La scène immobile : la simulation s'endort et le dit

**Activation des systèmes** (déduite des accès, `ecs.md` §3.6) :

| Activation | Comment | Effet sur le sommeil |
|------------|---------|----------------------|
| sur changement (défaut, « réactif ») | le système ne lit que des données suivies | ne garde pas la piste éveillée |
| à chaque pas | il lit `SimClock`, qui change à chaque pas ; ou il est déclaré `always` | garde la piste éveillée |
| à une échéance | paramètre `WakeAt` : le pas où il veut être rappelé, ou une durée simulée après laquelle il veut l'être (ci-dessous) | la piste dort jusqu'à la plus proche échéance |

**Une échéance en durée, pour ne pas dépendre de la cadence (DEC-116).** `WakeAt::after(ticks)`
compte des pas : écrit pour 60 pas par seconde, « dans 60 pas » ne vaut plus qu'une demi-seconde à
120. `WakeAt::after_duration(duration_ns)` reçoit une durée **simulée** et la change en numéro de
pas au moment de l'appel, par l'ancre de cadence en cours (§3.3) : le premier pas dont le début
est au moins à l'instant demandé. Le calcul est en entiers, le même à chaque partie : le rejeu
reste exact. Une échéance déjà posée garde son numéro de pas si la cadence change ensuite ; le
manuel conseille la durée à tout code de jeu qui pense en secondes, et l'export web signale le
code qui compte en pas (§13).

Au nœud 10, la piste **s'endort** si : le pas n'a rien écrit, aucun système « à chaque pas » n'est
actif, aucune commande n'a été appliquée, et `frame.idle.sleep` est vrai. « Le pas n'a rien écrit »
se lit par `World::written_in(step: VersionRange, executed: &NodeSet) -> bool` de `ecs.md` (§3.6,
`5734fe3`), que le nœud de bilan appelle avec la plage de versions du pas et les nœuds exécutés :
O(types écrits par les nœuds exécutés), sans compteur partagé pendant les tâches. La version d'un
type n'est écrite que si une ligne a vraiment changé (une lecture à travers `TrackedMut`,
`set_if_changed` d'une valeur égale, une tranche récrite avec les mêmes valeurs n'écrivent rien) et
`SimClock` n'est pas comptée : un système « réactif » qui tourne sans rien changer n'empêche donc
pas la piste de s'endormir.

**Deux échéances au même pas** (CL-11). La file des `WakeAt` ne garde qu'un numéro de pas par
système, et le nœud de bilan n'en tire que le plus petit : elle ne décide d'aucun ordre. Deux
systèmes rappelés au même pas tournent dans ce pas, dans l'ordre que fixe le graphe (leurs accès,
puis leur rang dans le graphe), le même à chaque partie, quel que soit l'ordre où les échéances
ont été posées. Une échéance au pas d tourne au pas d, pas au suivant.

Sauter les pas k+1 … d-1 revient à les jouer : sans entrée changée, sans commande et sans système
qui dépende du temps, ils ne changent rien. Le numéro de pas saute, le temps simulé avance comme
s'ils avaient été joués, le rejeu donne le même monde. Une déclaration fausse se révèle par
`frame.idle.verify` (les pas sautés sont joués et toute écriture est signalée, avec les systèmes
qui ont écrit) et par `frame.idle.check`.

**Ce qui tourne, ce qui dort, ce qui réveille.**

| État | Ce qui tourne | Ce qui dort | Ce qui réveille |
|------|---------------|-------------|-----------------|
| piste **endormie** | rien de la simulation ; aucun lot ; aucune image | le conducteur ; les workers ; les threads de `link` | une commande (`WakeHandle`) ; l'échéance d ; la fin d'un travail de fond qui écrit (par une commande) ; en P2, une entrée ou une demande d'image du système |
| piste **en pause** | une commande lance un lot à zéro pas | idem | une commande ; `frame.step` |
| piste **éveillée sans rien changer** | un lot par pas, systèmes sautés par leurs plans ; **aucune image** : seul un pas publié qui a changé quelque chose fait dessiner (amendement 22 point 10 (b)) | les étages de sortie qui la montrent, mis au repos (amendement 22 point 10 (a)) | — |

**Ce qui tourne pendant une pause, et les trois horloges de la spec.** La spec décrit trois horloges
par monde (réelle, de jeu, hors pause) pour qu'un menu ou une caméra libre avancent pendant que le
jeu est en pause. Ici, une piste en pause ne joue **aucun** pas : son monde ne change que par une
commande. Ce qui doit bouger pendant la pause vit ailleurs, où il n'est pas en pause : un menu ou
une interface dans une autre piste ou dans l'interface (P3b), qui a son propre `SimClock` ; une
caméra libre dans l'étage de sortie, qui avance à chaque image par la présentation tardive (§3.12),
sans toucher au monde en pause. Le temps « hors pause » d'un monde est donc le `SimClock` d'une
autre piste, et le temps réel n'est jamais offert aux systèmes de simulation. Raison : un monde en
pause qui changerait quand même par des systèmes « hors pause » ne se rejouerait qu'en relevant
ces pas ; ici, une pause ne change rien, et le rejeu n'a rien à relever.

**Le journal sans interrogation (B6), retenu par `core.md` (`428e254`, §3.5).** Plus aucun
minuteur de vidage : celui qui écrit dans un anneau **vide** réveille le conducteur par
`WakeHandle`, et le conducteur poste la tâche de vidage. La condition du réveil est **tranchée**
(point 4 du tour d'accord) : pas « le conducteur dort », puisqu'il dort entre chaque réveil,
pendant le jeu aussi (§3.5) — la première écriture après chaque vidage le réveillerait, jusqu'à
une fois par pas et par thread écrivain —, mais **« la boucle est au repos »** : une valeur atomique « réveil armé », alignée, posée par le
conducteur quand plus aucun lot n'est en vol (toutes les pistes dorment ou sont en pause) et
retirée quand il en lance un ; l'écrivain qui voit son anneau passer de vide à non vide la lit
(une lecture relâchée) et, si elle est posée, l'échange contre « non armé » avant de réveiller.
**La forme, chez `core.md` (`ee9006c`)** : le journal, en couche 0, ne connaît pas `t3dd_frame` ;
il garde la valeur « réveil armé » et un `std::task::Waker` que chaque hôte lui pose à son lancement et retire à son arrêt (`core.md` amendement 25 point 205), posé au
démarrage (`hold_idle_waker`, puis `IdleWakerHold::set_waker`), construit depuis le `WakeHandle` de ce design (le réveil du
`Waker` appelle `WakeHandle::wake`) ; le conducteur arme et désarme par les crochets de service
de la façade, qui appellent `arm_idle_wake` et `disarm_idle_wake`. Pendant le jeu, une lecture de plus à la première écriture après un vidage, et aucun
réveil ; au repos, un seul réveil pour une rafale d'écritures.

**Réveils restants quand une piste dort** : la lecture de la pression mémoire, que `core.md` espace
jusqu'à 10 s au repos (`memory.pressure.idle_poll_max_ms`) : **0,1 réveil par seconde** venu du
socle ; rien d'autre de la part du moteur — le gardien du temps de l'ordonnanceur ne dort avec
échéance que pour un minuteur armé (`ordonnanceur.md` §3.9), et la topologie n'est pas relue au
repos (§3.8).

| Seuils proposés pour C-5 côté CPU (build sans instrumentation, `link` éteint) | Toute machine | Machine de mesure |
|----------------------------------------------------------------------------------|---------------|----------------------|
| pas joués, images produites, allocations, piste endormie ou en pause | **0** | 0 |
| réveils du processus vus du système, sur 60 s | **≤ 1 par seconde** en moyenne (0,1 attendu du socle ; la marge couvre ce que le système fait de son côté dans le processus) | idem |
| temps CPU du processus | publié | **≤ 1 ms par seconde** (0,1 % d'un cœur) |
| piste éveillée sans rien changer : CPU de tous les threads par pas | publié | ≤ 25 µs (3 ms par seconde à 120 pas par seconde, 0,3 % d'un cœur ; le double de 60 : c'est ce que le sommeil évite) |

Les seuils en **comptes** valent sur toute machine (DEC-105) ; celui en temps CPU vaut sur la machine
de mesure, et se vérifie contre le coût d'un réveil mesuré (Q-W5, ci-dessous), puis par
`bench/scene-immobile-cpu`. Règle de Q-W5 : si le réveil mesuré rend le seuil
en temps intenable au nombre de réveils permis, ce seuil en temps est revu au rapport de P1 ; les
seuils en comptes ne bougent pas. **Mesuré (Q-W5), sur la machine de mesure seulement : le seuil de C-5
est tenable** ; à un réveil par seconde, le processus consomme 12,1 µs de CPU par seconde (1,2 % du seuil
de 1 ms par seconde), un réveil coûte de 5,8 à 11,3 µs de CPU. Les autres plateformes restent à mesurer
par `bench/scene-immobile-cpu`.

**La boucle le dit.** `frame.status` rend, par piste, l'état, depuis quel pas, la prochaine échéance
et ce qui l'a posée, **les systèmes qui gardent la piste éveillée**, les pas sautés ; pour le
conducteur, ses réveils par seconde et leurs motifs. `frame.slept` et `frame.woke` le portent au
moment où l'état change.

### 3.11 Le rejeu exact

| Doit être identique | Pourquoi c'est le cas ici |
|---------------------|---------------------------|
| le document de départ et les sources d'identifiants | `core.md`, `scene.md` |
| la cadence et ses changements | réglage changé par commande, relevé avec son numéro de pas |
| les commandes des surfaces, chacune à son pas, dans son rang | nœud 1 ; ordre total `(piste, pas, rang)` ; celles des systèmes sont recalculées |
| les entrées, chacune à son pas (P2) | même mécanisme |
| en mode variable, la durée de chaque pas | relevée |
| des systèmes déterministes | aucun système de simulation ne lit le temps réel ; ordre fixé par les accès et par la clé des tampons différés (`ecs.md`) ; d'une machine à l'autre, `math.deterministic` |
| l'aléa | rangé dans le monde, sans état (`WorldSeed`, `Random`, `ecs.md` §3.17) |
| les actions de jeu, avec leur estampille | relevées une fois, à leur pas, avec joueur, numéro et origine (`commandes.md` §3.16) ; réimposées par le rejeu |

**Le périmètre de l'exactitude, écrit pour ne pas promettre trop** (DEC-136). « Exact » veut
dire au bit près **sur le même binaire et la même plateforme** : c'est ce que tiennent le rejeu,
les tests et l'accord solo contre pistes appariées (§3.15). D'une architecture à l'autre, le
bit près ne vaut qu'avec `math.deterministic` (`core.md` §3.12, qui dit ce que l'option garantit
et ce qu'elle ne garantit pas). Le multijoueur par défaut n'en a pas besoin : le monde qui fait
foi corrige les clients (DEC-136).

**Ne doivent pas** être identiques : l'écran, la cadence des images, le verrouillage de phase, D,
l'échelle de temps, le mode d'horloge, le nombre de workers, l'heure, le sommeil. Le test
`replay_is_exact_across_rates` (§12) le vérifie. Un script rejoué porte le numéro de pas de chaque
appel ; en `as_fast_as_possible`, une piste endormie saute au pas de la prochaine commande datée.

### 3.12 La latence, de l'entrée à l'image (B3)

**La chaîne, étape par étape.** Notations : T_s le pas nominal (8,3 ms à 120 Hz, la cadence par
défaut ; 16,7 ms à 60 Hz), T_i l'intervalle
entre deux images, d_s le retard de publication d'un pas (de son échéance à sa publication), D le
retard d'affichage, L_r le rendu complet (préparation, GPU, attente de présentation, balayage :
P2). « Premier effet visible » : la première image où l'entrée change quelque chose.

| Étape | `interpolate` à un pas de retard (première passe, à la Gaffer) | **`auto`, D mesuré** (défaut) | `latest` | `extrapolate` |
|-------|---|---|---|---|
| 1. attendre la frontière du pas suivant | 0 à T_s, moyenne T_s/2 | idem ; **verrouillé**, la frontière est placée D avant l'image | idem | idem |
| 2. calculer et publier le pas | d_s | d_s | d_s | d_s |
| 3. retard d'affichage | T_s | **D ≈ d_s + marge** (D ≥ d_s par construction) | 0 | 0 |
| 4. attendre le début de l'image | 0 à T_i | ≈ 0 verrouillé ; 0 à T_i sinon | 0 à T_i | 0 à T_i |
| 5. rendu complet | L_r | L_r | L_r | L_r |
| défaut visible | aucun | aucun | saccades quand R_i n'est pas un multiple de R_s | dépassements aux changements de direction |
| moyenne, 120 pas et 120 images par seconde (défaut), sans le rendu | 4,2 + d_s + 8,3 + 4,2 ms | 4,2 + 2 d_s + marge + ≈ 0 ms (verrouillé, α = 1) | 4,2 + d_s + 4,2 ms | idem |

À 120 pas et 120 images par seconde, avec un pas publié en 2 ms et la marge par défaut (1/16 de
pas, 0,52 ms) : `auto` ≈ 4,2 + 2 + 2,5 + 0 ≈ 8,7 ms avant le rendu, contre ≈ 4,2 + 2 + 8,3 + 4,2 ≈
18,7 ms pour l'interpolation à un pas de retard de la première passe, soit environ 10 ms plus tôt.
À 60 pas par seconde, la cadence que la passe précédente conseillait, `auto` donnait ≈ 8,3 + 2 + 3
≈ 13,3 ms : 120 pas par seconde retirent environ 4,6 ms, surtout sur l'attente de la frontière
(T_s/2). Ces chiffres sont des sommes de termes, pas des mesures ; d_s lui-même est mesuré.

**Face à Unreal, d'après la spec** (`core-boucle-de-frame.md`, sections 4 et 6, CL-9 ; rien n'est
mesuré) : les entrées sont pompées au début de la frame (attente moyenne d'une demi-frame), la
caméra est mise à jour à la fin du tick du monde, le rendu de cette frame se fait pendant que le jeu
calcule la suivante (le jeu peut avoir une frame d'avance sur le rendu), et la soumission au GPU
peut avoir deux frames de recouvrement dans le mode par défaut ; la spec conclut à une latence
d'entrée de plus d'une frame, non mesurée. Unreal n'a pas le pas de retard de l'interpolation, mais
il a ces frames de recouvrement ; ce design n'en ajoute aucune côté simulation (les étages se
recouvrent sans que l'image attende une frame de plus).

**Ce que le joueur pilote ne paie pas le pas fixe.** Trois moyens, du plus général au plus ciblé :

1. **le verrouillage de phase** (§3.9) : quand les cadences s'accordent, le pas qui lit l'entrée
   part juste avant l'image qui le montre ;
2. **le mode `latest`**, choisi par `auto` quand les pas sont au moins aussi fréquents que les
   images et verrouillés : aucun retard d'interpolation ; à 120 pas par seconde, c'est le cas
   de tout écran à 60 ou 120 Hz ;
3. **la présentation tardive** (`LatePresentation`), plus que la caméra : le jeu marque les entités
   que le joueur pilote (son personnage, l'arme qu'il tient, un objet qu'il traîne). Au début de
   chaque image, l'étage de sortie appelle une fonction **d'affichage seulement**, écrite par le
   jeu (P7), qui reçoit le dernier état publié et les entrées arrivées depuis la dernière frontière,
   et rend la transformation affichée. La simulation reste seule à décider (pas fixe, rejeu
   exact) ; l'écart entre ce qui est montré et ce que le pas suivant calcule se résorbe en
   `frame.late.blend_ticks` pas (par défaut `auto` : 33 ms, `frame.late.blend_span_ms`, convertis en
   pas à la cadence de la piste, DEC-224 ; §3.14). Pour ces entités, les étapes 1 à 3 disparaissent : il reste
   l'attente du début de l'image et le rendu. La caméra en est le premier cas (T-LAT-3).

**Comment on marque, comment on lit (règle n°3).** Les deux ensembles que l'étage de sortie
traite à part sont des **commutateurs** de l'ECS (un bit par ligne, `ecs.md` §3.5), déclarés par
`t3dd_frame` : `LatePresented` (présentation tardive) et `CpuInterpolated` (l'ensemble que
l'interpolateur du processeur suit, §3.9). Basculer un commutateur ne déplace aucune entité. Un
système les bascule par une écriture ; un agent ou un terminal par les commandes de l'ECS,
sans commande de plus ici : `component.enable` / `component.disable` (`type` = `LatePresented` ou
`CpuInterpolated`, `entity` ou un filtre `with`) pour changer l'ensemble, `entity.list` avec
`with` et `enabled` pour le lire, `component.describe` pour le décrire. Basculer l'un de ces commutateurs
marque la ligne à la version du nœud, et un basculement qui ne change rien ne marque rien
(confirmé par `ecs.md` §3.5, §3.7, `15dd586`) : une ligne qui bascule est donc publiée au pas par
le filtre de l'extraction (§3.9), même immobile, avec un bit d'entrée ou de sortie
d'ensemble dans les drapeaux de son enregistrement ; l'étage de sortie tient ses ensembles à jour
à partir de ces seuls enregistrements, en temps proportionnel aux bascules. `frame.status` donne
la taille de chaque ensemble. Défaut d'un projet : la caméra active porte `LatePresented`.

**Ce qui tranchera, en P2.** Depuis la seconde passe (étude `etude-affichage-latence.md` §7) : D se
mesure à partir de l'horloge de présentation (`PresentationClock`, §3.16), sur les vraies heures
d'affichage et de fin GPU, et non plus sur la sortie d'essai ; **l'entrée est datée par le système**,
pas au moment où le moteur la lit ; l'interface de la présentation tardive reçoit en plus **l'heure
d'affichage visée** de l'image (`LatePresentation::present`, §4). `presentation.md` définit le protocole de C-7 (marqueurs du moteur :
horodatage de l'entrée par le système, horodatage de la présentation) et le banc
`bench/latence`. Seuil proposé : **sur la même scène et à la même cadence d'images, latence
médiane et p99 de l'entrée au premier effet visible plus faibles que celles d'Unreal**, pour la
caméra et pour le personnage du joueur, avec les réglages par défaut. Si le seuil est manqué,
l'ordre des remèdes est écrit : marge de D, puis présentation tardive par défaut pour le
personnage. La cadence par défaut des pas n'est plus un remède : elle est déjà de 120 (DEC-116) ;
un projet peut la monter encore, à ses frais de calcul.

**Ce que P1 fige, ce qu'il ne fige pas.** Figé : le pas dû au début de son intervalle, la mesure de
D, le mode `auto` et ses quatre cas, le format de publication, l'interface de la présentation
tardive (un canal de l'emplacement que la sortie remplit avant d'interpoler), la cadence par
défaut des pas (120, décidée par le mainteneur, DEC-116 ; réglable). Non figé : la marge de D,
les entités en présentation tardive par défaut, la place des entrées par rapport au nœud de
frontière ; P2 les tranche par la mesure.

### 3.13 Ce que P1 livre et mesure, ce qui est prévu pour P2

| | P1 livre et mesure sur `examples/p1-simulation` | P2 (`presentation.md`, `gpu.md`), P3 (`renderer.md`) |
|---|---|---|
| étages | la simulation et un **étage de sortie d'essai** à `frame.output.rate_hz` : il applique les emplacements, interpole sur le processeur l'ensemble inscrit et calcule une empreinte, comme le ferait la préparation d'une image ; `auto` y joue avec cette cadence | la préparation réelle, l'étage GPU, ses fins au port, la borne d'images en vol ; l'interpolation sur la carte graphique (P3) |
| cadence | pas en `realtime` ou `as_fast_as_possible` ; verrouillage de phase sur la sortie d'essai | cadence de l'écran, verrouillage sur l'instant de présentation, démarrage tardif d'une image |
| attente du conducteur | `ParkWaiter` ; depuis la seconde passe, `HelperSleepWaiter`, le repli sûr de Windows, écrit et testé par la CI (§3.16) | `ParkWaiter` sur un thread dédié (recommandé) ou la boucle d'événements du système ; sous Windows, l'attente à minuteur haute résolution réveillable, par la crate-frontière de la plateforme, dossier préparé ici (§10, DEC-154) ; **l'attente du système avant la lecture de l'entrée** (objet d'attente de DXGI, `present_wait`, lien d'affichage de Metal, bibliothèque de rythme d'Android) |
| entrées | aucune (des commandes) | lecture au plus tard, datation par numéro de pas au nœud 1, présentation tardive |
| mesures | C-2, C-5 côté CPU, recouvrement des étages, retard des pas sur leur échéance, D et ses images affamées, coût de la boucle, rejeu exact, extraction à 10³ … 10⁶ | P2 : C-5 côté GPU, C-6, C-7 face à Unreal, à la cadence par défaut de 120 pas par seconde (DEC-116) ; P3 : C-6 face à Unreal et C-10 sur CMP-1 (`bench/cmp-objets-dynamiques`) |

**Instrumentation (reçu de P0, DEC-093).** Dans un build instrumenté, le conducteur est le seul à
poser la marque de fin de frame du profileur : une par image quand un étage de sortie existe, une
par pas de la piste principale sinon, une marque nommée par piste pour les autres. Chaque lot,
chaque nœud exclusif et le cycle du conducteur ouvrent une zone. Les exceptions de DEC-093 valent
telles quelles ; les threads du client du profileur réveillent le processus pendant que la scène
dort : **C-5 se mesure sans instrumentation** (`05-criteres-chiffres.md`, règle 8).

### 3.14 Ce que le design ne suppose pas de la machine (DEC-105)

**Aucun défaut n'est une durée calculée à une cadence donnée ni un nombre de cœurs** : les bornes
de la boucle sont en pas, en fractions du pas, ou des règles sur `frame.sim.rate_hz` (§9). La
règle de forme, depuis DEC-116 : un **coût de calcul par pas** (budget de frontière, de service,
de projection) se dit en fraction du pas, et suit donc la cadence ; le **retard rattrapable**
avant l'abandon de temps, du temps réel perdu, se dit en durée, et ne bouge pas quand la cadence
change (§3.6). Les **fondus** de l'image (`frame.interpolation.blend_ticks`, `frame.late.blend_ticks`)
se disent aussi **en durée** depuis DEC-224 (question 5, option (a)) : un fondu est ce qu'une personne
voit passer dans le temps, il dure donc le même temps à l'écran à toute cadence. Les deux réglages
valent `auto`, déduit de `frame.interpolation.blend_span_ms` (67) et `frame.late.blend_span_ms` (33)
et de la cadence de la piste, arrondi à l'entier le plus proche, au moins 1 pas : 8 et 4 pas à 120
pas par seconde (rien ne change à la cadence par défaut), 4 et 2 à 60, 16 et 8 à 240 ; l'auteur peut
toujours poser un nombre de pas. Le code qui fond (`frame-L4`) lit un nombre de pas et ne change pas ;
la règle `auto` est à `frame-L6`. La fenêtre de mesure de D reste en pas, mesurée à plusieurs
cadences ; §9 dit sa durée à 120, et §13 ce qui reste à trancher par la mesure (TM-F5 pour la
valeur des fondus). La cadence des pas est un choix de gameplay, pas une donnée de la machine ;
la cadence de l'écran est lue (P2) et suivie (§3.9).

**La cadence n'est jamais baissée par le moteur.** Elle change ce que calcule la simulation (réglage
`simulation`) : le moteur ne la baisse pas de lui-même sur une machine qui ne tient pas 120 pas par
seconde. Il rattrape, puis abandonne du temps, et le dit (`frame.time_dropped`, `frame.status`) ;
c'est au projet (ou à une sortie, §13) de choisir une cadence plus basse.

**Sur une très petite machine** (un ou deux cœurs, un seul niveau ; la règle de `ordonnanceur.md` donne
alors un worker de frame et un worker de service, le conducteur à côté) :

- le cycle ne change pas : même nombre de réveils du conducteur par pas, mêmes lots ;
- le **recouvrement des étages devient logique, plus physique** : le lot de pas et le lot d'image
  tombent dans les files du même worker et s'exécutent l'un après l'autre ; aucun n'attend l'autre,
  ils se partagent le cœur. D s'allonge d'autant, mesuré, et l'image reste juste ;
- avec un seul worker de frame, le conducteur **enchaîne** le lot d'image derrière le lot de pas
  par `run_graph_after` quand les deux sont dus ensemble : un réveil de moins par image ;
- si le pas et l'image ne tiennent plus dans le pas nominal, le rattrapage puis l'abandon de temps
  s'appliquent, comptés et dits ; la simulation ralentit sur le temps réel au lieu de s'emballer.
  À 120 pas par seconde, le pas nominal n'a que 8,3 ms : une très petite machine y arrive plus tôt
  qu'à 60, et le moteur ne baisse pas la cadence pour autant (ci-dessus) ;
- **C-5 sans cœur libre** : une piste endormie ne lance rien, donc ses seuils en comptes tiennent
  tels quels (0 pas, 0 image, ≤ 1 réveil par seconde) ; quand le processeur est pris par d'autres
  programmes, les réveils du moteur restent ceux-là, seul leur délai grandit ;
- **quand le matériel change en marche** (mode basse consommation, cœurs retirés) : rien ici ne
  dépend du nombre de workers ; D suit la mesure ; l'ordonnanceur suit la topologie.

**Sur une machine de quatre cœurs d'un seul niveau** (la règle de `ordonnanceur.md` donne trois
workers de frame et un de service, le conducteur à côté, déclaré `Sleeping`) : c'est le cas
ordinaire en plus étroit. Le lot de pas et le lot d'image tournent en même temps sur des workers
différents ; un lot de service prend un worker de frame le temps de son budget, et les autres
pistes gardent les deux autres ; d_s et donc D s'allongent, mesurés. Rien ne change dans la
structure ni dans les défauts, qui sont en pas. Le banc `bench/frame-pipeline` passe aussi sous
ce profil (ordonnanceur réglé à trois workers de frame et un de service, §12).

**Sur un écran très rapide** (seconde passe, étude `etude-affichage-latence.md` §7) : la cadence de
l'écran suit l'écran, 240 ou 480 Hz, lue, sans plafond en dur (`frame.output.rate_hz` va jusqu'à
1 000, `frame.history.image_rate_ceiling_hz` jusqu'à 4 000) ; une image à 480 Hz dure 2,08 ms, et
l'attente du conducteur reste valable : elle règle l'heure de départ, sa précision se mesure et se
dit (§3.16) ; le banc `bench/frame-pipeline` a un cas à 480 Hz (sortie et pas, §12).

**Sur une très grosse machine** : plus de workers raccourcissent d_s et donc D ; rien d'autre ne
change. Le seul coût qui croît avec la population et pas avec les cœurs est la publication, bornée
aux entités qui ont bougé.

