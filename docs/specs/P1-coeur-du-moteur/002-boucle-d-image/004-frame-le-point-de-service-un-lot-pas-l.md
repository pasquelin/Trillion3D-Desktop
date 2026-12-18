# frame — 3.8 Le point de service : un lot, pas le conducteur … 3.14 Ce que le design ne suppose pas de la machine (DEC-105) (partie 1/2)
Index : [frame.md](001-frame-sommaire-et-validation.md)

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

