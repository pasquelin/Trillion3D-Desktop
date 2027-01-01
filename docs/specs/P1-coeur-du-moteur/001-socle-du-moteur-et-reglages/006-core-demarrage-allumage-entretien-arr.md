# core — 3.5 `t3dd_journal` : le journal du moteur, sans allocation ni dispute … 3.10 Un moteur qui aide l'auteur (décidé : DEC-108) (partie 2/2)
Index : [core.md](001-core-sommaire-et-validation.md)

### 3.7 Démarrage, allumage, entretien, arrêt (EX-4, EX-9)

Un module a **six étapes**, les mêmes dans tous les scénarios ; `start` est coupé en deux,
`prepare` et `install`, pour qu'un module qui lit ses fichiers n'arrête jamais sa piste
(tour d'accord final, point 3 ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) :

| Étape | Ce qu'elle fait | Ce qu'elle a le droit de toucher | Où elle tourne | Budget |
|-------|-----------------|----------------------------------|----------------|--------|
| `declare` | dit, par données, ses commandes, ses réglages, ses étiquettes mémoire, ses canaux de journal, ses codes d'erreur, ses types de composants (réflexion) | **seulement sa propre valeur de déclarations**, rendue à la façade : ni le monde, ni l'ordonnanceur, ni fichier, ni état global. Pure : deux appels donnent la même chose | le thread de la façade, au démarrage | aucun (pure et brève) |
| `prepare` | tout ce qui est long et ne demande **pas** le monde : lire ses fichiers, décoder, allouer ses réserves, construire ses tables, lancer ses propres tâches de fond | lecture des registres **gelés** ; l'ordonnanceur pour ses propres tâches (`spawn_fixed`, `open_lane`, `arm_timer`) ; ses fichiers et ses I/O ; sa propre valeur préparée. **Jamais le monde**, jamais un registre en écriture | **tâche en boîte de la bande `Deferred`** de l'ordonnanceur (`spawn_boxed`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), hors de tout lot de pas ; les modules d'un même rang en parallèle ; les pistes continuent pendant ce temps | pas de budget de pas ; le seuil d'avertissement `engine.module_prepare_warn_ms` signale une préparation lente au journal |
| `install` | met en place ce que `prepare` a préparé : ressources dans le monde, systèmes et nœuds à inscrire, ensembles de réglages publiés | sa valeur préparée (consommée) ; **sa propre** `StartOutput` ; le monde des pistes rentrées, par le `ServiceContext` | **nœud exclusif S3 (modules) du lot de service** (ci-dessous), après les `stop` | **une part du budget du lot de service** (`module.install_budget_fraction`, lu comme une fraction du lot et non du pas : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8, « Les budgets des nœuds sont des parts du budget du lot ») ; le premier passage installe tout le lancement, même au-delà de cette part (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) ; un dépassement est un défaut du module, journalisé avec sa durée |
| `trim` | rend ce qu'il garde en réserve, selon la portée demandée (§6.4) | **seulement ce qu'il possède** (`&mut self`) ; pas le monde : ce qu'un module garde dans le monde est vidé côté monde : ses magasins par les nœuds parallèles de S5 (`trim_nodes(world)` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, un par magasin), le reste du monde (ressources, voies, files) par `World::trim`, au début du nœud exclusif de S5 | **nœud exclusif de S5 (vidage des caches)**, qui a l'entrée du lot en `&mut` et appelle le `trim` des modules servis, module après module ; à côté, un nœud parallèle par magasin du monde | ce qui reste du budget du lot ; un `trim` inachevé le dit dans son `TrimReport` et reprend au service suivant |
| `settings_changed` | prend en compte un ensemble de réglages changé (`163-reglages-sommaire-et-validation.md` §3.10) | ce qu'il possède ; le monde par le `ServiceContext` | nœud exclusif S3, après les `install` | la même part du budget du lot |
| `stop` | rend tout ce que `prepare` et `install` ont pris | ce qu'il possède, le monde par le `ServiceContext` ; après `stop`, ses étiquettes mémoire valent zéro et il n'a aucun système ordonnancé (test, §12) | nœud exclusif S3, avant les `install` | la même part du budget du lot, sauf au premier passage, qui n'en coupe aucun (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) |

Ce qui est déclaré existe et se lit même quand le module est éteint (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.2).

**L'indicateur de présence de chaque module** (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` `277d128`, §3.7). L'hôte
des modules (`t3dd_module`, possédé par la façade) crée, à l'étape `declare` de chaque module,
un `ModulePresence` à « absent » (`ModulePresence::new_absent()`, un type de `t3dd_tasks` qui
ne sait rien des modules), et le **garde toute la vie du moteur**, à côté de l'état du module.
Il le passe à chaque nœud du module par `NodeSpec::presence` quand les nœuds du module entrent
dans un graphe. Le nœud S3, et lui seul, le pose à « présent » (`set_present`) quand `install`
a réussi, et à « absent » (`set_absent`) au début de `stop`, avant que `stop` ne rende quoi que
ce soit. Tout nœud d'un module absent, de pas ou de service, a un plan nul et ne prend aucun
accès : le pas suivant ne joue jamais un nœud d'un module arrêté, même si le nouveau graphe n'a
pas pu s'installer. Un changement du jeu de modules attend que ses graphes soient compilés,
hors de la frame ; S3 n'arrête ou n'installe le module qu'à ce point de service.
`t3dd_module` dépend déjà de `t3dd_tasks` (§3.1) et `t3dd_tasks` ne dépend d'aucun module ni
de `t3dd_module` : aucune boucle.

**L'ordre, total et reproductible.** Le socle démarre dans l'ordre de ses couches, fixé par
le graphe des crates. Puis les modules présents : **rang** = longueur du plus long chemin
de `requires` jusqu'à lui ; ordre de démarrage = rang croissant, puis nom croissant. Jamais
l'ordre d'une table de hachage, jamais l'horloge. **L'arrêt suit l'ordre inverse de ce tri**
(rang décroissant, puis nom décroissant), le même à chaque lancement : un module s'arrête
toujours avant ceux qu'il requiert, qu'il peut donc utiliser jusqu'à son arrêt.

**Le démarrage en parallèle, sans verrou et sans dépendre de l'horloge.**

1. `declare` de chaque module présent rend une valeur privée (ci-dessous, étape 3 : dans
   l'ordre du tri, sans worker). La façade **fusionne** ces valeurs dans les registres **dans
   l'ordre du tri**, l'une après l'autre, puis **gèle** les registres de commandes et de
   réglages (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` : gel avant la première frame). Un doublon (commande, domaine,
   code d'erreur, réglage) fait échouer le démarrage en nommant les deux modules.
2. Les modules d'un même rang font leur `prepare` **en parallèle**, en tâches de fond :
   chacun ne lit que les registres gelés et rend **sa propre** valeur préparée. Aucun ne
   voit celle d'un autre ; aucun registre n'est écrit, donc aucun verrou.
3. Quand tout le rang est préparé, les `install` passent **dans l'ordre du tri**, chacun un
   nœud exclusif du lot de service : chacun écrit sa `StartOutput`, que le lot applique
   aussitôt. Le résultat est le même d'un lancement à l'autre, quel que soit l'ordre des
   fins de `prepare`.
4. Une étape qui échoue : la valeur préparée ou la sortie est jetée ; les modules déjà
   installés (rangs inférieurs, et ceux du même rang déjà passés) s'arrêtent dans l'ordre
   inverse du tri ; l'erreur nomme le module et son code.

**Qui assemble ce que porte `StartOutput`** (tour d'accord final, point 1, tranché) : la
sortie d'un module porte ses déclarations de systèmes (`&'static SystemDecl`) et ses nœuds ;
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` fournit le **gabarit** du graphe d'un pas (frontière et horloge, lectures,
systèmes, plan d'application, magasins, entités et journal, réactions, publication,
bilan) ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` fournit les **nœuds de systèmes et d'application** ; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
**compile** le graphe et l'exécute. Ce socle ne fait que porter les déclarations de
`install` jusqu'à eux, dans l'ordre du tri ; l'installation d'un graphe recompilé est elle
aussi un travail du lot de service.

**L'ordre de démarrage du moteur entier** (accords avec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) :

1. La façade lance l'horloge monotone (`MonotonicClock::start`, §4 : l'origine de `Nanos`, sans
   étalonnage depuis l'ancien texte `002-ce-que-la-compilation-de-core-l1-a-trouve` (archive)) ; l'étalonnage du chronomètre d'un fil
   (`ThreadStopwatch::calibrate`, §4) n'est plus ici : la façade le poste en tâche de service à la fin
   du démarrage, une seule fois pour tout le processus (§3.3, spec 172) ; elle passe l'horloge monotone au journal
   (`t3dd_journal::set_clock`, §3.5) ; elle
   tire aussi de l'entropie du système la graine des tables à graine (`install_hash_seed`, §3.4).
   `t3dd_alloc` lit **une fois** la page, la ligne de cache, la mémoire physique et la mémoire
   que le processus a le droit d'utiliser (`read_machine_memory_facts`, §6.3) ; la mémoire
   permise et la pression sont ensuite relues à l'intervalle de la pression (§6.4) ; `t3dd_topology` lit la topologie avec elles
   (`read_topology(line, page)`). Des faits fournis au lieu d'être lus
   (`setting.facts_override`, `--fact`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) remplacent cette lecture : c'est le
   seul moyen de forcer une machine (tour d'accord final, point 7). Une mémoire permise fournie
   au lancement l'emporte aussi sur les relectures de la marche (précision du lot
   `issues-controle-github`, demande 117 : la première relecture remettait la mémoire de la
   machine à la place du fait fourni). Avec ces faits, la façade
   lit **une fois** les quatre dossiers de l'utilisateur que demande `163-reglages-sommaire-et-validation.md` (§3.6) :
   `os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir`, par
   la bibliothèque standard seule (variables d'environnement et dossier personnel, selon le
   système : table de `163-reglages-sommaire-et-validation.md` §3.6), sans `unsafe` ni dépendance ; un dossier que le
   système ne donne pas est un fait **absent**, jamais deviné.
2. La façade déclare l'ensemble `EngineCoreSettings` (domaines `memory`, `journal`, `name`,
   `id`, `module`, `engine` : au singulier, grammaire de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3) pour les crates de couche 0,
   et, à côté, l'ensemble `CommandCoreSettings` : les réglages de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4 des
   domaines `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`,
   `history` et `persist`, pour `t3dd_command`, qui les reçoit en valeurs ordinaires
   (`CommandSettingsValues`, passée à `RegistryBuilder::new` à sa construction ; §9, « Les
   réglages de `t3dd_command` ») ; le journal et la mémoire tournent
   d'abord sur les **défauts déclarés** (et les règles `derived`).
3. `declare` de chaque module présent, dans l'ordre du tri : pur et bref, il n'a besoin
   d'aucun worker.
4. Le registre de réglages lit ses fichiers, résout, puis **se gèle**, avec celui des
   commandes (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` : gel avant la première frame).
5. La façade crée l'**ordonnanceur** (`SchedulerConfig` résolu, `CpuTopology`), avant tout
   `prepare` ; il s'arrêtera en dernier.
6. La façade passe aux crates de couche 0 leurs valeurs résolues (des valeurs ordinaires,
   comme à chaque changement ensuite).
7. Dans un hôte qui aura un conducteur, la façade crée d'abord le tableau des sorties
   (`OutputBoard`, `002-boucle-d-image` A24.4), sur le fil qui mènera le conducteur, et
   le donne à l'hôte (`ModuleHost::give_activity_releaser`, sa poignée `ActivityReleaser`) et au
   `ServiceContext` du premier lot de service (`output`) ; puis `prepare` des modules, rang par
   rang, en parallèle dans un rang (`spawn_boxed` et attente coopérative de la façade) ; puis
   `install` dans l'ordre du tri, dans ce premier lot de service, tous avant le premier pas et
   même au-delà de leur part, puis les services que les modules ont demandés, de même (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8). Un hôte sans conducteur ne
   crée pas de tableau (`output` vaut `None`). L'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 268.
8. La façade crée le conducteur de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, lui donne le tableau des sorties et l'attente de
   l'hôte, et implémente ses `ServiceHooks` ; la première frame part.

**Allumer et éteindre pendant le jeu.** `module.enable` dépose une demande que l'hôte applique
à sa passe suivante, au nœud S3 (le même lot de service en production) ; l'hôte lance alors
`prepare` du module (et de ceux qu'il requiert et qui sont éteints) en tâche de fond ; `install`
passe au nœud S3 du point de service qui suit la fin de `prepare`. `module.disable` refuse si un module
demandé allumé le requiert (la réponse les nomme) ou, avec `cascade`, éteint aussi ceux-là, dans
l'ordre inverse du tri. Ces refus, et « rien à faire », sont décidés par l'hôte et portés par la
réponse finale ; après `pending`, `module.get_switch_outcome` les rend (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) points 265
et 267). Ce que « sans redémarrer » permet ou non pour un module donné : son
design le dit (brief, DEC-101) ; `module.enable` rend alors `unavailable` avec la raison.

**Le lot de service : où et quand tourne l'entretien des modules** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8 ; tour
d'accord final, point 2, confirmé par écrit par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). Le conducteur ne fait que
décider. Tout travail de service qui touche un monde ou un module — `install`, `trim`,
`settings_changed`, `stop`, commandes de portée globale, résolution des réglages, projection en
attente d'une scène, installation d'un graphe — tourne dans un **lot de service possédé**
(`run_graph_owned` de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), sur les workers de frame (bande `Frame`). Le vidage du
journal et la relecture de la topologie **n'y sont pas** : ce sont des tâches à charge fixe de la
bande `Service`, sans monde, que le conducteur poste à un cycle qui a lieu de toute façon
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.12 ; passe de cohérence du 2026-11-19). Précision du
2026-12-20 (demande 42) : une demande de la pompe de l'ordonnanceur (relecture, application de
`task.*`) ne demande un lot de plus que si le poste de la pompe est refusé. Une pompe déjà postée
passe une fois de plus et prend la demande. Sans cette règle, une machine chargée affame la
pompe (classe la plus basse) et le conducteur au repos lance un lot à chaque cycle ; l'essai
`a_pump_in_flight_asks_no_lot_for_a_rereading` le tient. Le vidage des caches
(`trim`), lui, est dans le lot : c'est son nœud S5. Ses nœuds sont ceux que nomme `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§3.8),
dans cet ordre :

| Nœud | Ce qui y tourne | Forme |
|------|-----------------|-------|
| S1 registre des réglages | l'unique écrivain du registre (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) : résolution, version | exclusif |
| S2 commandes globales | commandes de portée globale ; création et retrait des pistes | exclusif |
| S3 modules | `stop` des modules qui s'éteignent (ordre inverse du tri), puis `install` des modules préparés (ordre du tri), puis `settings_changed` des modules dont un ensemble a changé | exclusif, un `ServiceContext` par appel |
| S4 projection de scène | `apply_pending` de `t3dd_scene` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) | exclusif |
| S5 vidage des caches | les magasins du monde (`trim_nodes(world)` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), le reste du monde (`World::trim`), `trim` de chaque module servi (§6.4), `release_capacity` des emplacements de frame | d'abord un nœud parallèle par magasin, fabriqué par `trim_nodes(world)` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §4, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) ; puis un nœud **exclusif**, qui a l'entrée du lot en `&mut`, appelle `World::trim` pour ce qui n'est pas d'un magasin, puis vide les modules servis (`RunningModule::trim(&mut self, …)`) module après module (un nœud parallèle ne touche jamais l'entrée du lot, où vivent les modules servis : `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.8) |
| S6 installation | le graphe recompilé de la piste | exclusif | **L'entrée possédée du lot**
contient les mondes des pistes rentrées et les `RunningModule` que la façade prête ; elle
revient au conducteur par le port de fin. Le **`ServiceContext`** est ce que reçoit un nœud
**exclusif** de ce lot : un accès `&mut` à cette entrée (le monde de chaque piste rentrée qu'il
touche, et le module visé).

| Étape | Acceptée | Exécutée |
|-------|----------|----------|
| `install` (allumage) | `module.enable` à la frontière de commandes d'un pas | au point de service qui suit la fin de `prepare`, entre deux pas |
| `stop` (extinction) | `module.disable` à la frontière | au point de service qui suit, entre le pas k et le pas k+1 |
| `trim` | `memory.trim`, ou la pression lue au point de service | au nœud S5 du lot de service qui suit ; les arènes, par leur worker |
| `settings_changed` | un réglage d'un ensemble du module a changé à une frontière | idem |
| `stop` à l'arrêt | `engine.stop` | quand tous les mondes sont rentrés, dans l'ordre inverse du tri, rang par rang ; **après** la copie des changements non enregistrés (ci-dessous) |

**Arrêter sans perdre le travail** (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 270 ; `006-scenes-et-sauvegarde` A22.3 et A22.9 ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`012-commandes-surface-de-commande.md` §9.1](../007-commandes-et-pilotage/012-commandes-surface-de-commande.md) ; DEC-270, DEC-274). Avant d'arrêter quoi que
ce soit, la façade demande à chaque module en marche son gardien de travail non enregistré
(`RunningModule::keep_unsaved(&self) -> Option<Box<dyn UnsavedKeeper>>`, `None` par défaut et
quand rien n'est modifié : aucun coût), par l'hôte, au nœud S3 d'un lot de service. Le gardien
ne lit pas les pages : un document peut vivre dans le monde d'une autre piste ; `keep_unsaved`
ferme les modifications du module (`close_edits`), dépose une demande d'instantané à chaque piste
qui tient de son travail, servie par le nœud S4 du lot de service de cette piste (pause et
sommeil compris : la demande en fait jouer un), et le gardien attend ces instantanés avant
d'écrire (point 274) ; une piste retirée avant d'avoir servi, dont les documents ont donc tous
été fermés propres, compte comme servie pour le gardien ; une piste qui ne sert pas dans la borne fait refuser l'arrêt comme une
copie qui échoue. Elle fait
avancer chaque gardien dans un travail de fond (`UnsavedKeeper::step(&mut self, ctx: &mut
JobCtx<'_>) -> Result<JobStep, CommandError>`, jusqu'à `JobStep::Done`), dans la borne
`engine.stop.user_files_budget_ms` (la même que l'attente des fichiers du joueur, l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive)
point 21). Une copie qui échoue, ou qui n'a pas fini à la borne, fait **refuser** l'arrêt
(`engine.unsaved_not_kept`, avec les documents et l'erreur) avant que rien ne soit arrêté : le
moteur continue, rien n'est perdu ; la personne rappelle `engine.stop`, enregistre, ou choisit
`discard_unsaved`. Les copies faites sont nommées par le résultat (document, rang), écrites au
journal au niveau `warn`, et `scene.reload {document, backup}` les remet après la réouverture.
`engine.stop {discard_unsaved: true}` saute cette étape : marquée `no_way_back(loses_work)`, elle
attend, à chaque appel, l'accord d'une personne (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2), qu'aucune option de
lancement, aucun réglage, aucun droit ne donne d'avance (DEC-274).

**Pendant la copie, rien ne se modifie** (point 271, M3). `keep_unsaved` garde `&self`, comme
`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` l'écrit : le module pose ce refus par un drapeau atomique qu'il tient (levé par
`close_edits`, que `keep_unsaved` appelle d'abord, baissé par `stop_refused`), que ses commandes
qui modifient lisent, avec une barrière au seul passage « propre → modifié » d'un document (la
règle à deux barrières du point 274, qui tient contre une piste qui tourne en parallèle) ; coût : un mot
par module qui en a besoin, une lecture par commande de modification, hors de l'image (point
273, m2). Un module à qui la façade demande son
gardien refuse, dès cet instant, **qu'il en rende un ou `None`** (une modification faite ensuite
dans un module qui n'avait rien à garder serait perdue tout autant), celles de ses commandes qui
modifieraient son travail non enregistré (code
`module.stop_underway`, déclaré par `t3dd_module`, le message dit que le moteur s'arrête et
qu'il faut rappeler la commande si l'arrêt est refusé) ; c'est une règle du contrat
`UnsavedKeeper`, que chaque module qui en implémente un tient sur ses propres commandes (la scène :
ses commandes `edit` et `destroy` sur un document). L'enregistrement (`persist`) reste permis :
il ne perd rien. Le refus tient jusqu'à l'arrêt du module. Un arrêt refusé (une copie échouée ou
trop longue) : la façade lâche les gardiens, puis appelle, par l'hôte au nœud S3, sur chaque
module à qui elle avait demandé le sien, `RunningModule::stop_refused(&mut self)` (méthode
fournie, vide par défaut), qui rouvre ses commandes. Essai (lot `arret-garde-travail`, avec un
module d'essai) : `edits_are_refused_while_the_stop_keeps_copies` (pendant la copie, une
modification reçoit `module.stop_underway` ; après un arrêt refusé, la même passe ; faute posée :
pas de refus, la modification se fait après la copie et l'arrêt la perd).

**Un arrêt demandé par le système** (un signal, la fermeture de session, l'application que le
système termine ; point 271, M2) n'est pas une commande et **ne peut pas être refusé** ; il fait
**aussi** la copie, dans la même borne `engine.stop.user_files_budget_ms`, abrégée au temps que le
système laisse quand il le dit. La façade écrit d'abord au journal, au niveau `warn`, les
documents qu'elle va copier ; puis la copie ; une copie qui échoue ou dépasse la borne est écrite
au niveau `error`, avec les documents dont le travail est perdu, et l'arrêt continue. Si le
système tue le processus avant (il ne laisse parfois que quelques secondes, ou rien), la première
ligne reste : on sait ce qui était en jeu. Le temps que chaque système laisse et la façon dont il
le dit sont `[à vérifier : documentation de chaque système, au départ du lot qui reçoit l'arrêt du
système]` ; la règle ne suppose aucune durée (DEC-148). Essai : `a_system_stop_keeps_what_it_can`
(un arrêt du système simulé ; la copie faite ; puis une copie qui échoue : la ligne `error` nomme
les documents, l'arrêt continue). Qui reçoit les signaux du système,
ce qu'ils demandent, ce que fait un signal pendant un arrêt et ce qui reste à la fin de l'hôte :
L'ancien texte `051-l-arret-sur-un-signal-du-systeme` (archive), points 2 à 8.

**Un seul signal suffit** *(précision du 2026-12-28, demande 170)*. Un superviseur envoie un seul signal. Un appel du
système peut retenir l'arrêt sans borne : la création d'un pipeline, que rien ne peut couper. L'arrêt d'un hôte
demandé par un signal finit donc en `engine.stop.first_signal_exit_ms` au plus (9 000 ms ; 0 : sans borne). Passé ce temps,
le journal le dit et le processus finit, avec le code du signal, comme après un second signal. La borne attend la fin de
l'arrêt sur un fil à elle, créé au signal : aucun coût avant. Elle ne finit ni une exécution suivante du même hôte, ni un
programme qui survit à son moteur : l'éditeur peut demander à la personne que faire de ses changements.
Neuf secondes laissent cinq secondes aux fichiers du joueur, puis quatre à la carte et aux modules. Le journal est ainsi écrit avant les dix secondes après lesquelles certains superviseurs
tuent. Les fichiers du joueur ne sont jamais coupés : si `engine.stop.user_files_budget_ms` dure plus que la borne,
le processus attend sa fin, comptée du début de l'arrêt. Essais `the_bound_of_a_stop_never_cuts_the_files_of_the_player_short`,
`a_stop_that_hangs_after_one_signal_is_bounded`, `the_bound_of_a_stop_never_ends_the_next_run`,
`one_signal_ends_a_stop_that_hangs`.

**L'ordonnanceur s'arrête depuis le fil de l'hôte** (point 278 (m) ; `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive)
point 20). L'hôte arrête son ordonnanceur depuis son propre fil, avant de lâcher sa poignée et avant
de vider et fermer le fichier du journal, par `Scheduler::stop_here` : un arrêt qui ne dépend pas des
autres poignées de l'ordonnanceur et attend, comme `stop`, la fin des pas en cours et la sortie des
workers de frame, là où son fil peut attendre (sous le web, il n'attend pas) ; `Arc::try_unwrap` ne
décide plus si l'hôte arrête. L'hôte écrit ensuite au journal les piles de panique encore en
attente (`Scheduler::write_last_stacks`), avant de fermer le fichier. Un thread bloqué dans le hook
de panique retient cette écriture au plus le reste de `engine.stop.user_files_budget_ms` : une seule
échéance, prise au début de l'arrêt, borne les fichiers du joueur d'abord, puis la fin des travaux
des commandes (`005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1, demande 174), puis les fichiers du joueur
changés entre-temps, puis cette attente. Les deux hôtes suivent cet ordre (demande 177), et le journal
nomme chaque fichier laissé. Les
piles que rien ne retient s'écrivent même passé l'échéance. Le journal dit, si des piles manquent,
au niveau `warn`, combien de piles manquent. Essai `engine_stop_waits_while_a_task_command_holds_the_scheduler`. Lot : `tasks-fin-sans-blocage`, par
exception sur `crates/t3dd_engine/src/stop.rs` (le seul appel de l'arrêt, la documentation de `StopReport::workers_left` et les commentaires qui nomment l'arrêt de l'hôte ; `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 20, accord du 2026-12-01, écrit par l'architecte, validé par DEC-233 après sa conformité) et sur
`crates/t3dd_engine/tests/l7a_host.rs` (cet essai). Lot : `tasks-fin-sans-blocage`, par exception sur `crates/t3dd_module/src/opener.rs` (la seule ligne `# Errors` de `ModuleOpener::open_lane`, le code `task.lane_too_large` ; `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 14, accord des paniques du troisième relais, écrit par l'architecte, validé par DEC-233 après sa conformité ; versé ici le 2026-12-02 par l'agent qui conduit).

**Une panique qui arrête le moteur** (point 278 (n) ; `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24 et l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive)
point 21 (d) ; point 278 (n)). Une panique d'un nœud du gabarit ou d'un nœud exclusif du lot de
service, ou, quand `task.panic.on_system` vaut `stop`, d'un nœud de système (l'exécution finit en
`task.node_panicked`), et, sous le même réglage, le sujet `task.worker_panicked` que la pompe des
sujets de la façade (`TaskEvents`) lit à son point de service (lu par le conducteur à chaque cycle,
réveillé par la panique au repos : l'ancien texte `050-un-module-dit-qu-une-de-ses-ressources-est-rechargee` (archive)), font arrêter le moteur dans l'ordre
par la façade, qui publie d'abord `engine.stopped_on_panic` (§9), avec la source `template_node`,
`system` ou `worker`. L'issue d'une exécution qui échoue ne dit pas encore l'origine du nœud :
demandée à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`. Rien de cela n'est codé aujourd'hui : lot `core-L7b`
(dans `run/**`, et par une exception neuve sur `service_only/mod.rs`, à écrire dans sa ligne) ;
essais `engine_stops_in_order_on_a_worker_panic_when_on_system_is_stop`,
`engine_stops_in_order_on_a_system_panic_when_on_system_is_stop` et
`engine_stops_in_order_on_a_template_node_panic`. D'ici là, en `stop`, le worker finit et le moteur
continue.

**La pompe d'un fil attaché** (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 24 ; point 279).
`AttachedThread::pump` rend `Result<PumpReport, TaskError>` et refuse `task.wait_inside_task` quand
il est appelé depuis une tâche (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 24). La façade n'appelle pas
`pump` (ni ce design ni `crates/t3dd_engine/src`, lus le 2026-11-30) ; si un lot l'y appelle, c'est
sur le fil de l'hôte, hors de toute tâche, et l'erreur remonte en `EngineError` de même code, jamais
avalée.

Pendant un lot de service, la piste dont le monde est dans l'entrée ne lance pas de lot de
pas ; les autres pistes continuent ; le budget d'un nœud est une part du budget du lot, lui-même
une fraction du pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8), donc, après le premier lot, qui installe tout le lancement, une piste n'attend jamais plus qu'une fraction de pas
par étape de module. `module.enable` et
`module.disable` rendent leur enveloppe quand `install` ou `stop` est fini ; si cela dure plus
que l'attente que l'appelant a demandée (ce qui arrive surtout pendant `prepare`), la réponse
est `pending` avec un numéro de travail (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.2), puis `module.started` ou
`module.stopped` quand elle finit. La réponse finale porte l'issue que l'hôte a écrite pour la
demande, et `module.get_switch_outcome {invocation}` la rend à qui a reçu `pending` (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) points 265 et 267).

**Ce que la façade fait, et ce qui revient à d'autres** (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, entrée 8) :

| Attendu | Ici | Ailleurs |
|---------|-----|----------|
| inscrire les commandes du socle puis de chaque module présent, dans l'ordre de démarrage | oui (étape 1 ci-dessus) | la forme de `add_set` : `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` |
| geler le registre avant la première frame | oui | — |
| fournir l'exécution des tâches de fond (`BackgroundRunner`) | la façade le branche | son exécution : `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` |
| démarrer `link` selon le profil de l'hôte | oui : l'état initial d'un module dépend du profil d'hôte (développement, jeu livré, sans fenêtre) et du réglage du module | ce que fait `link` : `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` |
| annoncer les capacités de l'hôte (`gpu`, `window`, `editor`…) | oui : déduites des modules présents et allumés et du type d'hôte | leur usage : `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.13 |
| déclarer les commandes du socle (`journal.*`, `memory.*`, `error.*`, `name.*`, `engine.*`, `profiling.status`, `profiling.trace.*`) | oui (§9) ; `module.*` sont déclarées par `t3dd_module` | celles de l'ECS, de la frame, des réglages, de la scène : leurs designs |

### 3.8 Le socle commun : chaque besoin a une place

| Besoin commun | Crate | Ce qui est établi ici |
|---------------|-------|------------------------|
| Maths : vecteurs, matrices, quaternions, positions du monde en `f64`, volumes englobants, rayons, courbes de couleur, suites à graine ; lots SIMD | `t3dd_math` | §3.11 ; dessous par la mesure |
| Handles générationnels, identifiants stables, temps, erreurs ; formes de donnée des modules (`ModuleName`, `KnownModule`, `HostSet`, `HostKind`, `HostProfile`) | `t3dd_base` | §3.3, §3.6, §4 |
| Journal du moteur | `t3dd_journal` | §3.5 (amende la ligne du brief qui le mettait dans `t3dd_base`) |
| Allocateur global, arènas de tâche, tampons de frame, pools, étiquettes mémoire, pression, vidage des caches, allocateur de comptage | `t3dd_alloc` | §6 |
| Hachage des tables, empreinte de contenu, noms internés, files bornées, anneaux (un producteur ; un écrivain et des lecteurs sans verrou), petits conteneurs, ensembles de bits | `t3dd_collections` | §3.4 — la ligne « à placer par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` » du brief |
| Alignement sur la ligne de cache (128 octets ici) | `t3dd_alloc` (`CacheAligned<T>`) | §6.3 |
| Lecture de la machine : page, ligne de cache, mémoire physique et permise, pression ; niveaux de cœurs pour la topologie | `t3dd_alloc` pour la mémoire, la page, la ligne et la pression ; `t3dd_topology` pour les cœurs | par système, une bibliothèque à interface sûre ou un fichier du noyau lu par la bibliothèque standard (§6.3) ; `sysctl` est partagé avec `t3dd_topology` sur les systèmes d'Apple (l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive)) |
| Descripteurs, état et cycle de vie des modules ; l'annuaire comme donnée (sa forme, `KnownModule`, est dans `t3dd_base`) | `t3dd_module` | §3.6, §3.7 |
| Zones et compteurs de profilage | `t3dd_profiling` | livré en P0 |
| Topologie du processeur, placement des threads | `t3dd_topology` | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` |
| Cadence rationnelle, instant rationnel, code temporel, horloge murale ; étiquettes d'espace colorimétrique et d'unité de lumière (seconde passe, DEC-181) | `t3dd_base` | §3.3, §3.13 ; les conversions de couleur, plus tard, à `t3dd_math` (P3c) |
| Signal de pression mémoire des systèmes d'Apple : la fonction de rappel tourne sur un fil de la file globale du système, hors de l'ordonnanceur et de toute image ; une mise à jour atomique, rien d'autre (l'ancien texte `045-la-pression-des-systemes-d-apple-sans-allocation-le-signal` (archive), DEC-311) | `t3dd_apple_pressure_signal` (crate-frontière, couche 0) | L'ancien texte `045-la-pression-des-systemes-d-apple-sans-allocation-le-signal` (archive) |
| Disposition d'un signal sous les systèmes de la famille Unix : savoir, avant d'y poser un gestionnaire, si le lanceur l'ignore ; un seul appel `sigaction` sans action neuve (l'ancien texte `051-l-arret-sur-un-signal-du-systeme` (archive), point 12) | `t3dd_unix_signal_disposition` (crate-frontière, couche 0) | L'ancien texte `051-l-arret-sur-un-signal-du-systeme` (archive) |
| Fil « périphérique » : un thread dédié qui attend un appareil (carte de capture, paquet du réseau, horloge extérieure) sans occuper de worker (seconde passe, DEC-181) | `t3dd_tasks` | `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.23 ; la règle : §3.13 |
| Dessin de débogage : formes et textes écrits comme des données dans des tampons par pas, compilés à vide quand le module `debug` est absent (seconde passe, DEC-144) | `t3dd_debug_draw` (couche 1, nom réservé) | §3.15 ; la crate naît avec son premier dessin (P3b), pas en P1 |
| Fournisseur de versions : git appelé par son programme, derrière une interface qui admettra d'autres outils (seconde passe, DEC-145) | `t3dd_project` (outil) | §3.15 |

Un besoin commun qui apparaît plus tard s'ajoute à cette table par un amendement de ce
design ; il ne naît pas dans une crate de rendu ou de jeu.

### 3.9 Ce que ce design fournit aux six autres designs de P1, et ce qu'il leur laisse

| Design | Reçoit d'ici | Lui reste |
|--------|--------------|-----------|
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | `CacheAligned<T>` ; le **contrat des arènes de tâche** (§6.1 : niveau (a) honoré, niveau (b) non offert) ; la page et la ligne de cache lues une fois (`read_machine_memory_facts`) ; `BoundedQueue<T>`, `SpscRing<T>` ; l'inscription de chaque worker et thread dédié au journal (§3.5) ; le contrat des **tâches de service** hors du graphe de frame (vidage du journal, lecture de la pression, relecture de la topologie ; le vidage des caches, lui, est le nœud S5 du lot de service, §3.7) et le signal de vidage des arènes (§6.4) ; les étapes `prepare` en parallèle et le lot de service où passent `install`, `trim`, `settings_changed`, `stop` (§3.7) ; la sonde d'allocation par tâche du mode diagnostic de C-2 (§12) | workers, vol de travail, classes de qualité de service, cœurs efficacité, crate-frontière éventuelle des appels au système |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | `RawHandle`, `define_handle!`, `Pool<T>` par blocs et sa règle de génération ; l'arène de tâche pour les données de travail d'un système ; `FastMap` ; `WorldPosition` (f64) et les maths ; l'étiquette mémoire par module | disposition des entités, format de l'identifiant d'entité pour la réplication (D12), détection de changement ; un module éteint n'a aucun système (DEC-101) ; `World::trim`, nœud de S5, pour ses magasins ; son journal de structure, borné par une règle qui lit `memory.allowed_bytes` (§6.3) |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | `Nanos`, `NanoDuration`, `FrameIndex`, `TickIndex`, `MonotonicClock`, `UtcTime` ; `FrameBuffer<T>` pour ce qui traverse les étages ou attend la frontière ; le **point de service** à la frontière de frame, où le lot de service passe l'allumage d'un module (nœud S3) et le vidage des caches (nœud S5), et où le vidage du journal est posté à part, en tâche de service à charge fixe hors du lot (§3.7) | anneau des frames en vol (profondeur réglable), pas fixe, interpolation, pause |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `ErrorCode` et `EngineError` à son enveloppe ; `RawHandle` et sa forme textuelle ; `IdSource` ; `UtcTime` ; le journal du moteur et ses commandes `journal.*` (§3.5, §9) ; `SequencedRing` pour ses anneaux d'événements et son journal de session ; `BoundedQueue` pour ses files ; l'annuaire, l'état et l'historique des modules (§3.6) ; l'étape `declare` ; `ContentHash` pour l'empreinte du catalogue | forme de la déclaration, transports, schémas, codes généraux ; « module absent » et « module éteint » comme réponses (DEC-101) ; le module `link` |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | la table des réglages de ce design (§9) ; l'étape `declare` qui inscrit les réglages d'un module ; les faits du socle, dont les quatre dossiers de l'utilisateur (`os.user_*_dir`, §3.7) | registre, portées, profils ; un réglage d'un module absent n'existe pas, celui d'un module éteint se lit et dit qu'il est éteint |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | `StableId` et `IdSource` (la source des objets d'un document vit chez lui) ; `ContentHash`, `NameId` ; l'**annuaire des modules** (§3.6) pour nommer un module manquant | format, versions, migration ; état restaurable de la source d'identifiants ; ce qui est gardé tel quel d'un composant dont le module est absent (rien n'est perdu en silence) |

**Depuis la seconde passe** (DEC-181), tous reçoivent aussi d'ici `Rate`, `RationalTime`,
`Timecode`, `WallTime`, `ColorSpace` et `PhotometricUnit` (§3.3, §3.13) : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` pour la
cadence des pistes et des sorties, l'horloge image par image et les horloges extérieures ;
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` pour ses types de réglage rationnel et d'espace colorimétrique ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` pour la
réflexion (unités de lumière, espace d'une couleur) ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` pour le temps des courbes et
des pistes ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` pour les commandes datées sur le temps d'une séquence ;
`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` porte le fil « périphérique » (§3.8). Aucun ne redéfinit ces types.

Conventions communes que ces designs suivent sans les redéfinir : temps en entiers de
nanosecondes ; alignement des données partagées par `CacheAligned` ; aucune donnée de
frame hors d'une arène de tâche ou d'un `FrameBuffer` ; aucune `HashMap` de la bibliothèque standard
dans le moteur (`FastMap`) ; une étiquette mémoire par module au moins.

### 3.10 Un moteur qui aide l'auteur (décidé : DEC-108)

Lecture de « on doit être intelligent » (DEC-101) par l'agent qui conduit le chantier,
**confirmée par le mainteneur** (DEC-108, question 2 du §13) : le moteur conseille dans les
deux sens, retirer un module qui ne sert pas et ajouter celui qui manque. Les conseils se
lisent par `project.module.suggest` et dans la fenêtre des modules de l'éditeur (DEC-110) :

- **Un module pris qui ne sert à rien.** `project.module.suggest` croise ce que chaque
  module déclare fournir (`provides` : types de composants, sortes d'assets, familles de
  réglages) avec le contenu du projet : `t3dd_project` lit chaque fichier de scène et en passe
  les **octets** à `t3dd_scene::scan_types(file: &[u8]) -> Result<TypesUsed, SceneError>`
  (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` `35b7bf8` : une entrée-sortie reste chez celui qui l'ordonne), qui ne lit que
  les en-têtes de blocs, sans décoder les valeurs ; l'outil `t3dd` lie cette fonction par `t3dd_project` et, si une
  session tourne, avec ses compteurs (systèmes qui n'ont jamais travaillé). Il répond par
  une liste : module, raison, gain attendu (taille mesurée en P7). Il signale aussi une
  dépendance de module ajoutée à la main sans liste régénérée (§3.6).
- **Un module qui manque.** L'**annuaire des modules** (§3.6) est dans tout exécutable et
  dans les outils. Quand une scène nomme un type qu'aucun module présent ne fournit, le
  chargement le garde tel quel (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), émet `scene.module_missing` avec le nom du
  module qui le fournit, et `project.module.suggest` le liste.
- **Un module pris par défaut qui manque au projet** (§3.2) : par exemple un module arrivé
  après la création du projet, comme la lumière indirecte en P10. `project.module.suggest`
  le liste à part, à titre d'information, sans le compter comme un manque.

