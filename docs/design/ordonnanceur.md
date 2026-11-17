# Design — L'ordonnanceur : topologie, classes de threads, workers, graphe de frame

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Date** | 2026-11-17 (seconde passe : DEC-105, contestations de l'agent qui conduit le chantier, accord avec `ecs.md`, `frame.md`, `reglages.md` ; les choix marqués `[à mesurer : …]` attendent le banc préparatoire `prep-ordonnanceur` ou le banc annoncé `bench/ordonnanceur`) |
| **Specs d'entrée** | `docs/specs/core-taches-threads.md` (dont 6.9, topologie et classes de macOS, relue sur la machine) ; à connaître : `core-boucle-de-frame.md` (graphe d'une frame, pipelining), `core-memoire-conteneurs.md` (arènes de tâche) |
| **Crates concernées** | `t3dd_topology` (couche 0), `t3dd_tasks` (couche 1) |
| **Designs dont celui-ci dépend** | `docs/design/core.md` et `docs/design/commandes.md` (BROUILLON, seconde passe) ; écrits en même temps et lus en entier sur les points qui touchent ce design : `ecs.md` (§3.5, §3.8, §3.9, §13, commit `c10b979`), `frame.md` (§3.5 à §3.7, §13), `reglages.md` (§3.6, §13) ; ce que ce design attend de chacun et ce qu'il leur répond : §13 |

Sources de ce design, lues le 2026-11-17 : la spec ci-dessus ; `docs/plan/P1-coeur.md` en
entier ; les décisions DEC-083, DEC-086, DEC-091 à DEC-105 ; les designs ci-dessus ; le
source des bibliothèques candidates aux versions citées en §10 (registre de Cargo) ; le
source de la bibliothèque standard de la toolchain 1.99.1 (commit `58cf8f9c35`) pour le
sommeil des threads, l'attente active et `available_parallelism` ; la documentation d'Apple,
de Linux, de Windows et les autres sources citées en §8 et §10. Cinq projets d'essai compilés
hors du dépôt (toolchain 1.99.1, édition 2024, `unsafe_code = "forbid"`) étayent les choix :
un graphe de frame sur des workers à nous (§3.8), la classe d'un thread posée et relue
(§3.4), la règle des nombres de workers jouée sur 22 topologies injectées (§3.3), le prêt
d'une entrée possédée et son retour (§3.7, forme rejetée), et la forme retenue pour le monde
pendant une étape — entrée déplacée, nœuds exclusifs, pas réarmés (§3.7). Rien ici ne vient
du source d'Unreal : les constats sur Unreal sont ceux de la spec.

## 1. Objectifs et non-objectifs

Ce design donne au moteur **un seul ordonnanceur** pour tout le travail CPU, qui **ne
suppose jamais la machine sur laquelle il tourne** (DEC-105) :

- **la topologie** : ce que le processus a le droit d'utiliser (cœurs permis, quotas,
  masques), rangé par niveaux de cœurs avec leur capacité relative quand le système la
  donne, et ses changements en marche ; lisible par commande, remplaçable par une topologie
  donnée pour les tests (`t3dd_topology`) ;
- **les classes de threads** : chaque rôle demande au système une classe de qualité de
  service, jamais une priorité POSIX, et le moteur **relit** ce que le système a pris ;
- **les workers**, en deux familles dont les nombres sont **une règle, pas un nombre** : une
  fonction pure de la topologie (§3.3), rejouée à chaque changement du matériel disponible,
  sans redémarrer (§3.15) ; leurs files à capacité fixe quel que soit le nombre de
  participants (§3.7), le vol de travail, le sommeil sans interrogation périodique ;
- **le graphe d'une étape** : nœuds parallèles et **nœuds exclusifs** (barrières qui
  reçoivent le monde en `&mut`), compilé une fois, exécuté sans allocation, réarmé pas après
  pas sans repasser par le conducteur (§3.7) ;
- **les autres formes de travail**, dans le même ordonnanceur et avec des priorités
  comparables : tâches à charge fixe, voies ordonnées, jalons, minuteurs et tâches de
  service, travaux de fond découpés en pas (que les workers de frame prennent aussi entre
  deux étapes : un écran de chargement a toute la machine), threads attachés et dédiés.

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Quels systèmes composent une étape, leurs accès aux composants, la détection de changement, le stockage du monde | `ecs.md` ; ce design reçoit des nœuds, leurs ensembles d'accès et leur plan de travail (§3.7) |
| L'ordre des phases d'un pas, le pas fixe, la profondeur du pipelining, le rythme | `frame.md` ; ce design exécute les étapes qu'on lui soumet et dit quand elles finissent |
| Entrées-sorties asynchrones (fichiers, Metal IO) | P4, `io-et-streaming.md` ; en P1, une tâche bloquante est déclarée et ne tourne que sur la famille de service (§3.13) |
| Le thread audio temps réel (politique de contrainte de temps, groupe de travail du système) | P6b, `audio.md` ; sa place dans la règle des workers est prévue dès maintenant (§3.19) |
| La boucle d'événements du thread principal, le thread de soumission au GPU | P2, `presentation.md` et `gpu.md` : ils s'attachent à l'ordonnanceur et déclarent s'ils occupent un cœur (§3.11, §3.19) |
| Le mode jeu de macOS (clé du paquet de l'application) | P7, `application-native.md` (§8, état de l'art) |
| Le panneau de l'éditeur qui montre les workers | P3c au plus tôt ; il n'appellera que les commandes du §9 |

**En quoi ce système fait mieux qu'Unreal.** L'ordonnanceur ne touche pas à l'image :
C-11 est sans objet. Il touche directement au temps de frame CPU (C-10, banc `cmp-1` à
partir de P3). Unreal fixe le nombre de workers d'un jeu par une formule figée, plafonnée à
quatre sous macOS, sans distinguer les cœurs (TSK-F7, TSK-F6), et lit ses réglages de
threads au démarrage seulement (TSK-F18). Ici, le nombre de workers est une règle sur ce
que le processus a le droit d'utiliser, rejouée en marche. **Exemple de ce que la règle
donne** (§3.3, table complète) : sur la machine de référence (8 cœurs performance, 4
efficacité), 8 workers de frame et 4 de service ; sur un PC de 16 cœurs d'un seul niveau,
15 et 1, et les 15 prennent aussi le travail de fond entre deux étapes ; dans un conteneur
limité à 2,5 processeurs, 2 et 1.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Aucune allocation par tâche** : une tâche du graphe est une référence de 64 bits, les files ont une capacité fixe qui ne dépend pas du nombre de workers, les tâches à charge fixe viennent d'une réserve allouée au démarrage | `TSK-F1`, `TSK-F2`, `TSK-F19` | C-2 (test bloquant, sonde par tâche) ; `bench/ordonnanceur`, « allocations ». Les essais le montrent déjà : 0 allocation sur 1 000 frames de trois systèmes à 256 lots, de 1 à 8 participants ; 0 sur 300 lots de quatre pas avec nœuds exclusifs et réarmement (§3.7, §3.8) |
| **Le nombre de workers suit ce que le processus a le droit d'utiliser**, sans plafond, sur toute forme de machine (un cœur, deux niveaux, trois niveaux, cent vingt-huit cœurs, conteneur limité), et suit ses changements en marche ; chaque classe est **relue** auprès du système | `TSK-F6`, `TSK-F7`, `TSK-F18` ; `CL-15` (demande de priorité sans effet, en silence) | test de la règle sur 22 topologies injectées (§3.3, essai) ; C-4 (≥ 80 % d'efficacité à 8 workers sur la machine de référence) ; suite de tests jouée à 1, 2, 3, 64 et 256 participants forcés (§12) ; test « classe relue » |
| **Un seul monde de files, la priorité avant la localité** : toutes les files rangent les mêmes bandes de priorité ; un participant prend toujours la bande la plus haute qui a du travail | `TSK-F3`, `TSK-F8` | test « urgence d'abord » ; `bench/ordonnanceur`, « inversion » : retard d'une tâche urgente borné par le budget de lot, et chaque dépassement nommé (§3.20) |
| **Chercher du travail ne coûte rien quand il n'y en a pas, et un worker qui n'a rien à faire dort** ; attente active bornée en temps, étalonnée au démarrage sur le coût d'un réveil de la machine où l'on tourne ; aucun réveil périodique | `TSK-F8`, `TSK-F11`, `TSK-F16` | `bench/ordonnanceur`, « recherche vide » et « repos » : 0 réveil par seconde sans minuteur ; C-5 (une étape où rien n'a changé finit chez le conducteur sans réveiller un worker) |
| **4 Kio de files par worker** au lieu d'environ 1,25 Mio, quel que soit le nombre de workers | `TSK-F17` | `task.worker.list` |

## 2. Exigences reprises des specs

### `core-taches-threads.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` un seul ordonnanceur, aucune seconde file aux priorités non comparables | §3.6 : quatre bandes de priorité communes à toutes les files ; les threads attachés (thread principal, conducteur de frame) ont une boîte de réception rangée par les mêmes bandes (§3.11) ; aucun thread n'a de boucle de files à lui |
| `EX-2` dépendances sans bloquer un worker : prérequis, imbrication, séquenceur, jalon manuel | prérequis : arêtes du graphe et départ d'une exécution après une autre (§3.7) ; imbrication : une tâche ajoute des enfants comptés dans son nœud, qui ne finit qu'après eux (§3.7) ; séquenceur : voie à une place (§3.14) ; jalon : nœud que l'on termine de l'extérieur (§3.7) |
| `EX-3` attendre fait du travail utile ; toute attente bloquante visible ; nombre de workers maîtrisé | attente coopérative : celui qui attend exécute des tâches (§3.10) ; aucune attente dans une tâche ; aucune compensation par threads de réserve ; les attentes bloquantes (threads extérieurs, tâches déclarées bloquantes) sont comptées et lisibles (`task.status`) |
| `EX-4` zéro allocation par tâche sur le chemin chaud | §3.5, §6 ; C-2 et sonde par tâche (§12) |
| `EX-5` nombre de workers suivant le matériel, sans plafond ; classes de cœurs distinguées | §3.3 : une fonction pure des **unités que le processus a le droit d'utiliser** (cœurs permis, quota, masque) : la famille de frame a tous les cœurs rapides libres et au moins la moitié des unités, la famille de service le reste, au moins un ; jouée sur 22 topologies injectées (un cœur, trois niveaux, 128 cœurs, conteneur) ; rejouée quand le matériel disponible change (§3.15) ; §3.4 : les deux familles demandent des classes différentes |
| `EX-6` classes par rôle et par plateforme ; un thread critique n'est pas relégué sans décision explicite | §3.4 : table rôle → classe, chaque classe est un réglage ; jamais de priorité POSIX. Limite écrite : sans épinglage, le système peut placer un thread critique sur un cœur efficacité sous forte charge ; le moteur demande, vérifie que la demande est prise, mesure le placement (`prep-ordonnanceur` A) ; il ne peut pas l'interdire |
| `EX-7` boucle parallèle : l'appelant participe, granularité adaptative, pas d'allocation par worker, interruption du travail de fond | un thread attaché de rôle `Participant` exécute des tâches de l'exécution qu'il attend (§3.10) ; le conducteur de `frame.md`, lui, ne participe pas : il dort jusqu'à la fin de l'étape, choix de `frame.md` ; lots calculés à chaque exécution depuis le plan du nœud (§3.7) ; aucune donnée par worker allouée ; un travail de fond découpé en pas cède sa place quand une bande plus haute attend (§3.13) |
| `EX-8` traçage et statistiques sans coût quand personne n'écoute | zones de profilage compilées seulement dans un build instrumenté ; durée par nœud coupée par défaut dans un jeu livré ; compteurs de base sur des lignes privées, sans opération atomique de lecture-modification-écriture, mesurés et coupables (§3.17) |
| `EX-9` attente d'une tâche par son propre thread = erreur identifiable | `task.wait_inside_task` et `task.wait_on_worker` (§3.10), rendus tout de suite, jamais une attente |
| `EX-10` tout réglage lisible et modifiable par commande | §9, réglages `tasks.*`, par `setting.get` et `setting.set` (`reglages.md`) |
| `EX-11` test de passage à l'échelle, machine hétérogène comprise | `bench/ecs-scaling` (C-4) et `bench/ordonnanceur` à 1, 2, 4, 8 workers de frame, puis avec les workers de service, sur la machine de référence ; suite de tests à 1, 2, 3, 64 et 256 participants forcés et règle jouée sur des topologies injectées (§12, §3.21) |
| `EX-12` aucun plafond propre à une plateforme sans mesure ; valeur et règle lisibles | aucun plafond ; `task.topology.get` rend la règle, ses paramètres et les nombres qu'elle donne ; `task.topology.plan` dit ce qu'elle donnerait sur une autre machine (§9) |
| `EX-13` priorité effectivement appliquée et vérifiable | §3.4 : classe relue par `NSThread::currentThread().qualityOfService()` après la demande (essai : relecture exacte pour les cinq classes) ; écart → état `refused` du thread, événement `task.thread.class_refused`, journal ; jamais en silence |
| `EX-14` dormir jusqu'à un signal, sans interrogation ; défaut déclaré = valeur effective | §3.9 ; les réglages sont lus et appliqués au démarrage, puis à chaque changement (§9) ; aucun minuteur n'existe sans tâche à faire |
| `EX-15` recherche de vol non biaisée, coût indépendant du nombre de workers quand rien n'est à voler | §3.6 : un masque « file peut-être non vide » par bande, départ tiré au hasard parmi ses bits |
| `EX-16` séquenceur à ordre documenté et stable, prérequis compris | §3.14 : ordre de dépôt, toujours ; un élément dont le prérequis n'est pas fini bloque la voie au lieu d'être doublé |
| `EX-17` structure sans verrou bornée, comportement défini à l'épuisement | §3.6, §3.5 : aucune structure à nœuds ; tout est de capacité fixe ; file locale pleine → file globale ; file globale pleine → la tâche s'exécute tout de suite chez celui qui la pose ; réserve de tâches pleine → erreur `task.pool_full` ; chaque cas compté |

| Question | Réponse |
|----------|---------|
| `Q-1` threads « spéciaux » sans chemin séparé, tâche liée au thread qui possède la donnée | Un thread qui possède une donnée s'**attache** à l'ordonnanceur (§3.11) : il reçoit une boîte de réception rangée par les mêmes bandes, et un nœud du graphe peut porter « ce thread-là » comme affinité. Il vide sa boîte dans sa propre boucle (`pump`) et, si son rôle le permet, vole du travail quand il n'a rien. Il n'y a pas de seconde file de priorités : la boîte est une file de plus dans le même ordre de prise |
| `Q-2` éviter l'allocation par tâche ; durée de vie des poignées | Trois formes de tâches (§3.5) : nœud de graphe (référence `u64`, rien d'alloué), tâche à charge fixe (emplacement d'une réserve fixe, 32 octets de charge), tâche en boîte (fermeture allouée : hors de la frame seulement, C-2 le refuse dedans). Une poignée d'exécution (`RunTicket`) est générationnelle : elle survit sans danger à la réutilisation de son emplacement |
| `Q-3` ce qui remplace la sur-souscription ; plafond d'attente bloquante | L'attente coopérative (un thread attaché de rôle `Participant` exécute des tâches en attendant ; le conducteur de `frame.md` n'attend pas : la fin lui arrive par son port) et l'interdiction d'attendre dans une tâche (on déclare une dépendance à la place). Aucune compensation par threads. Attente bloquante : seulement hors des workers de frame, comptée ; les tâches bloquantes de la famille de service sont plafonnées (`tasks.service.max_blocking`) |
| `Q-4` répartir les cœurs performance et efficacité entre familles ; comment le dire au système | La règle de §3.3 range les unités rapides dans la famille de frame (classe `Critical`, interactive pour l'utilisateur) et donne le reste au service (classe `Economy`, utilitaire, sur une machine à plusieurs niveaux ; `Standard` sur un seul) ; là où le système ne donne pas la capacité des niveaux, la famille de frame a au moins la moitié des unités et la classe oriente le placement. On l'exprime par la classe seule, la seule voie documentée (spec 6.9) ; l'étiquette d'affinité n'est pas utilisée (§10). Ce que le système en fait réellement : `[à mesurer : banc préparatoire prep-ordonnanceur, partie A]` |
| `Q-5` réveil le moins coûteux depuis le thread qui lance, sans laisser un cœur inactif | Réveiller un seul worker, et seulement si personne ne cherche déjà ; celui qui trouve du travail réveille le suivant (§3.9). Le conducteur peut **réveiller d'avance** les workers juste avant le début d'une frame, quand `frame.md` sait quand elle commence. Politique « en chaîne » ou « d'un coup » : `[à mesurer : prep-ordonnanceur, partie B]` |
| `Q-6` héritage ou élévation de priorité | Aucun mécanisme : l'inversion est évitée par construction. Aucune tâche n'attend une autre (les dépendances sont des arêtes) ; aucun verrou ; un nœud de frame ne peut pas dépendre d'un travail de fond (refusé à la compilation du graphe) ; une tâche urgente est prise au prochain lot fini par n'importe quel participant : son retard est borné par le budget de lot, et chaque dépassement est nommé (§3.20 ; `bench/ordonnanceur`, partie « inversion »). C'est aussi ce que demande Apple : ne pas faire dépendre un travail de haute classe d'un travail de basse classe (§8) |
| `Q-7` un pool séparé pour l'I/O et le travail bloquant ? | Non en P1 : la famille de service exécute les tâches déclarées bloquantes, plafonnées par `tasks.service.max_blocking` ; elles sont refusées dans les bandes de frame. Les entrées-sorties sans thread bloqué viennent avec P4 |
| `Q-8` lier tâches et graphe de systèmes sans recréer des tâches individuelles | Le graphe est compilé une fois quand ses nœuds changent (§3.7) : tableaux plats des prédécesseurs et des suivants, compteurs remis à leur valeur par chaque nœud quand il finit ; chaque frame ne fait que poser les racines |
| `Q-9` primitives pour les données de jeu | Aucun verrou. `WorkerLocal<T>` (une valeur par participant, réduite par un nœud suivant ; réductions entières exactes seulement), `BlockOutput<T>` (une case par bloc, lue dans l'ordre des blocs : §3.18), le tampon de frame et l'arène de tâche de `core.md`, les emprunts vérifiés à l'exécution de l'ECS (§3.8), des compteurs atomiques alignés (`CacheAligned`) |
| `Q-10` taille de file locale ; borne mémoire par worker | 256 emplacements de 8 octets par bande servie (2 bandes par famille) : 4 Kio par participant, **quel que soit le nombre de participants** : un nœud est posé comme une plage coupée en deux à la demande, qui n'occupe que ⌈log₂ k⌉ emplacements (§3.7) ; la file globale et la réserve de tâches suivent le nombre maximal de participants (`auto`) |
| `Q-11` attente avant sommeil en temps ? coupée sur les cœurs efficacité ? | En temps, oui : la rotation est bornée par une durée lue à l'horloge monotone, réglée par famille ; défaut `auto` : étalonné au démarrage sur le coût d'un réveil **de la machine où l'on tourne** pour la frame (§3.9) ; **aucune** rotation pour le service sur une machine à cœurs lents |
| `Q-12` attribution des rôles aux niveaux de cœurs | Par niveau seulement (clés documentées `hw.perflevel*`) ; le moteur ne s'appuie sur **aucun** numéro de cœur, ni sur la numérotation du firmware : sans épinglage, un thread peut changer de cœur à tout instant, donc un numéro ne dirait rien d'utile (§3.3) |
| `Q-13` un séquenceur distinct, ou une propriété des tâches ordinaires ? | Une voie (§3.14) : une file ordonnée et un nombre maximal de tâches simultanées ; séquenceur = voie à une place, limiteur = voie à n places. Ses éléments sont des tâches à charge fixe ordinaires : aucune planification complète par maillon (`TSK-F20`) |
| `Q-14` une classe ou une priorité POSIX par rôle ; vérifier au démarrage | La classe, toujours, posée par le thread sur lui-même dès sa création, avant toute autre chose ; aucun code du moteur ne pose une priorité POSIX (l'outil qui le ferait, la politique à tourniquet, est un réglage de classe à part, refusé par défaut : §3.4). Vérification : relecture immédiate (§3.4) |

### Ce que le brief de P1 et les deux premiers designs demandent en plus

| Demande | Réponse |
|---------|---------|
| Contrat de l'arène de tâche, `core.md` §6.1 | **Honoré au niveau (a)**, tel que l'essai A de `core.md` le prouve : la boucle de chaque participant possède son `WorkerArena` et prête un `TaskScratch<'t>` à chaque tâche, une lecture atomique du numéro d'étape par tâche (§3.16). **Niveau (b) non offert** : ce design n'a pas de portée (§3.8) ; ce qui passe d'une tâche à une autre va dans un `FrameBuffer`, un `BlockOutput` ou un `WorkerLocal`, selon le contrat de §3.18 |
| Démarrage des modules d'un même rang en parallèle, `core.md` §3.7 | tâches en boîte de la famille de frame, avant la première frame ; la façade attend leur fin de façon coopérative (§3.10) |
| Tâches de service hors du graphe (journal, pression mémoire, vidage des caches), `core.md` §3.5, §6.4 | bande `Service`, minuteurs et dépôt au point de service (§3.12) |
| Sonde d'allocation par tâche du mode diagnostic de C-2, `core.md` §12 | option de compilation `allocation-probe` de `t3dd_tasks` : la boucle enveloppe chaque tâche de frame dans une portée de comptage par thread et garde le nom de la tâche fautive (§3.17) |
| Thread dédié du point d'entrée, sa classe, sa pile ; travaux de fond annulables ; ce qui réveille quoi, `commandes.md` §5 et §13 | `spawn_dedicated` (§3.11, classe `Economy`, pile réglable) ; `JobRunner` implémente `BackgroundRunner` (§3.13) ; réveils : §3.9 et §5 |
| Un module éteint n'a aucun système ordonnancé et ne coûte rien (DEC-101) | ses nœuds sortent du graphe recompilé à la frontière ; ses minuteurs sont retirés à son étape `stop` (§3.7, §3.12) |
| Exceptions de l'instrumentation (DEC-093), « Reçu de P0 » | prises comme un fait : dans un build instrumenté, le client du profileur garde ses threads hors de l'ordonnanceur, et ses verrous (marque de frame, zones GPU) restent admis ; chaque participant nomme son thread pour le profileur et ouvre une zone par tâche ; aucun chiffre publié ne vient d'un build instrumenté (§3.17) |

## 3. Architecture

### 3.1 Deux crates

```text
couche 0  t3dd_topology   topologie par niveau de cœurs, état d'énergie, classes de threads (poser, relire)
                          (t3dd_base ; gdt-cpus ; sous macOS : sysctl, objc2, objc2-foundation)
couche 1  t3dd_tasks      participants, files fixes, vol, sommeil, graphe de frame, tâches à charge fixe,
                          voies, minuteurs et service, travaux de fond, threads attachés et dédiés,
                          compteurs, commandes task.*
                          (t3dd_base, t3dd_alloc, t3dd_collections, t3dd_journal, t3dd_topology,
                           t3dd_profiling ; t3dd_command [à accorder avec commandes.md])
```

`t3dd_topology` reste en couche 0 parce que `t3dd_alloc` et `t3dd_journal` n'en ont pas
besoin, mais que tout ce qui crée un thread en a besoin. Elle ne crée aucun thread.
`t3dd_tasks` ne connaît ni l'ECS, ni la frame : elle exécute des nœuds que d'autres lui
décrivent (§3.7). Aucune des deux n'a de script de build (DEC-094) ; aucune ne contient
`unsafe`.

### 3.2 Module au choix ou socle (DEC-101)

**Les deux crates sont du socle** (`core.md` §3.2 les y range) : aucun projet ne tourne
sans exécuter ses systèmes, et le thread qui conduit la frame est attaché à
l'ordonnanceur (ou créé par lui en P2). Ce qu'elles coûtent quand rien ne tourne : des workers endormis dans une
attente du système (zéro CPU, zéro réveil), 4 Kio de files et une arène par participant,
la réserve des tâches à charge fixe (§6). Ce qu'un **module éteint** y laisse : rien — ses
nœuds ne sont plus dans le graphe, ses minuteurs sont retirés, ses voies sont fermées par
son étape `stop` (`core.md` §3.7) ; test « module éteint » (§12).

### 3.3 La topologie, et la règle des nombres de workers

**Le principe (DEC-105).** Le moteur ne suppose rien de la machine. Il lit ce que le
**processus a le droit d'utiliser**, pas ce que la machine possède ; il en tire les nombres
de workers par une **fonction pure** ; il rejoue cette fonction quand ce qu'il a le droit
d'utiliser change (§3.15). Un chiffre de la machine de référence ne paraît ici que comme
exemple de ce que la règle donne.

**Ce qui est lu.** `CpuTopology` est une valeur lue hors de toute frame par
`read_topology()`, ou **donnée** par un test ou un réglage de développement (§3.21).

| Ce qui est lu | macOS (mesurable ici) | Linux (conçu, non mesuré) | Windows (conçu, non mesuré) |
|---------------|-----------------------|---------------------------|-----------------------------|
| niveaux de cœurs, du plus rapide au plus lent | `hw.nperflevels`, `hw.perflevelN.name` (par `gdt-cpus` et `sysctl`) ; une machine virtuelle ou un Mac à processeur Intel n'en a qu'un | `gdt-cpus` : capacité de chaque cœur (`cpu_capacity`, 0 à 1 024) | `gdt-cpus` : classe d'efficacité de chaque cœur |
| **capacité relative** d'un niveau | **non donnée** : seuls l'ordre et le nom des niveaux le sont | donnée (capacité moyenne du niveau ÷ celle du niveau 0) | non donnée (un rang seulement) |
| **cœurs permis** au processus, par niveau | les cœurs disponibles de chaque niveau dans le mode d'énergie courant (`hw.perflevelN.logicalcpu`) : macOS n'a ni masque de processus ni quota de processeur | le masque d'affinité du processus (`gdt-cpus` `current_affinity`) croisé avec les cœurs de chaque niveau ; le quota du groupe de contrôle, que `std::thread::available_parallelism` lit (cgroup v1 et v2 : documentation de la bibliothèque standard au commit `58cf8f9c35`) | le masque d'affinité du processus et ses ensembles de processeurs (`gdt-cpus`) ; un objet de travail qui limite le processeur : non lu, risque (§13) |
| maximum de cœurs, à vie du processus | `hw.perflevelN.logicalcpu_max` | cœurs en ligne possibles | processeurs actifs de tous les groupes |
| fils matériels par cœur | 1 (pas de multithreading simultané sur Apple Silicon) | `gdt-cpus` | `gdt-cpus` |
| caches par niveau, ligne de cache, page | clés par niveau, **jamais** les clés non qualifiées (spec 6.9) ; ligne et page lues une fois par `t3dd_alloc` | `gdt-cpus` | `gdt-cpus` |
| mode basse consommation, état thermique | `NSProcessInfo` par `objc2-foundation`, interface sûre | non lu en P1 | non lu en P1 |

Relevé sur la machine de référence le 2026-11-17 (exemple) : 2 niveaux ; « Performance »,
8 cœurs, 4 par L2 de 16 Mio ; « Efficiency », 4 cœurs, L2 de 4 Mio ; ligne de 128 octets ;
page de 16 384 octets.

**La règle** (`plan_workers`, fonction pure de `t3dd_topology` ; tous ses paramètres sont
des réglages, §9) :

1. `N` = unités permises : les cœurs permis (ou leurs fils matériels si
   `tasks.count_hardware_threads`), bornés par le quota de processeur arrondi au-dessus.
2. Niveaux **rapides** : le niveau 0, plus tout niveau dont la capacité relative est connue
   et au moins `tasks.fast_level_min_capacity` (0,6). Là où le système ne donne que des
   noms (macOS), seul le niveau 0 est rapide : la règle ne range jamais d'office un niveau
   inconnu dans le travail de fond, elle laisse la classe de qualité de service orienter le
   placement (§3.4). `F` = unités permises des niveaux rapides.
3. `occ` = threads attachés ou dédiés qui **déclarent occuper un cœur** pendant la frame
   (thread de soumission au GPU, thread audio : §3.19) ; `A = max(1, N − occ)`.
4. Si `A = 1` : un worker de frame et un worker de service (un thread de plus que d'unités :
   le worker de service dort tant qu'il n'a pas de travail de fond, le conducteur aussi).
5. Sinon : plancher de service `S₀ = max(1, ⌈A × tasks.service_min_share⌉)` (1/16) ;
   famille de frame `f = clamp(max(F − occ, ⌈A × tasks.frame_min_share⌉), 1, A − S₀)`
   (part minimale : 1/2) ; famille de service `s = A − f`.
6. Tâches bloquantes permises : `max(1, ⌊s / 2⌋)`.

Le conducteur de `frame.md` n'est compté nulle part : il ne calcule pas, il décide et dort.
Un thread attaché qui **participe** (rôle `Participant`) n'est pas un cœur de plus : il
prend la place d'un worker de frame pendant qu'il attend.

**Ce que la règle donne** — calculé par l'essai `rule-essai` (la fonction ci-dessus en Rust
sûr, jouée sur des topologies injectées, sans matériel) ; chaque ligne dit si elle est
mesurée sur une vraie machine :

| Machine (unités permises) | Frame | Service | Bloquantes | Statut |
|---------------------------|:---:|:---:|:---:|--------|
| 1 cœur | 1 | 1 | 1 | simulé par test ; deux threads pour un cœur, voir plus bas |
| 2 cœurs, un niveau | 1 | 1 | 1 | simulé |
| 4 cœurs, un niveau | 3 | 1 | 1 | simulé |
| 2 rapides + 8 lents (noms seulement) | 5 | 5 | 2 | simulé |
| 4 + 4 | 4 | 4 | 2 | simulé |
| 6 + 6 | 6 | 6 | 3 | simulé |
| 4 + 6 | 5 | 5 | 2 | simulé |
| **8 + 4 (machine de référence)** | **8** | **4** | **2** | **mesurable ici** (classes relues ; placement : `prep-ordonnanceur` A) |
| 8 + 4, un thread de soumission au GPU déclaré occupant | 7 | 4 | 2 | simulé |
| 1 + 3 + 4, capacités 1 / 0,85 / 0,4 (Linux) | 4 | 4 | 2 | simulé |
| 1 + 3 + 4, noms seulement | 4 | 4 | 2 | simulé |
| 8 cœurs / 16 fils, cœurs comptés (défaut) | 7 | 1 | 1 | simulé |
| 8 cœurs / 16 fils, fils comptés | 15 | 1 | 1 | simulé |
| 16 cœurs / 32 fils, cœurs comptés | 15 | 1 | 1 | simulé |
| 16 cœurs / 32 fils, fils comptés | 30 | 2 | 1 | simulé |
| 8 rapides (2 fils) + 16 lents (capacité 0,45), cœurs comptés | 12 | 12 | 6 | simulé |
| même machine, fils comptés | 16 | 16 | 8 | simulé |
| 64 cœurs | 60 | 4 | 2 | simulé |
| 128 cœurs | 120 | 8 | 4 | simulé |
| hôte de 16 cœurs, conteneur limité à 2,5 processeurs | 2 | 1 | 1 | simulé ; la lecture du quota est conçue, non mesurée |
| hôte de 12 cœurs, masque d'affinité de 4 cœurs rapides | 3 | 1 | 1 | simulé ; lecture du masque conçue, non mesurée |
| machine virtuelle, 2 processeurs virtuels, un niveau | 1 | 1 | 1 | simulé |

Ce que la table montre : sur toute forme de machine, la famille de frame a au moins la
moitié des unités permises et tous les cœurs rapides qui ne sont pas occupés ; le travail de
fond a toujours au moins un worker ; aucun cœur permis n'est sans emploi (sur un seul
niveau, le worker de service aide aussi la frame : §3.6 ; entre deux étapes, les workers de
frame prennent le travail de fond : §3.13).

**Plus de threads que de cœurs** : seulement quand `A = 1` (un thread de plus). Le worker de
service, de classe plus basse, et le conducteur dorment tant qu'ils n'ont rien ; quand tout
travaille, le système partage le cœur, et un nœud ne peut jamais attendre une tâche de
service (§3.7), donc rien ne se bloque. Le test « un cœur » le vérifie (§12).

**Cœurs ou fils matériels** (`tasks.count_hardware_threads`, défaut : cœurs). Deux fils d'un
même cœur partagent ses unités de calcul : pour des systèmes de calcul serré, le second fil
rapporte peu et allonge la queue des lots ; le défaut « cœurs » est le choix prudent, le banc
annoncé (« fils matériels », conçu, mesurable seulement sur une machine qui en a) le
confirme ou le renverse. Sur la machine de référence, sans objet.

**Windows au-delà de 64 processeurs logiques** : les processeurs sont rangés en groupes de
64 ; avant Windows 11 et Windows Server 2022, un processus est confiné à un groupe par
défaut, et `available_parallelism` peut sous-compter ou sur-compter (documentation de la
bibliothèque standard, même commit). Le moteur lit tous les groupes par `gdt-cpus` et
répartit ses workers par les ensembles de processeurs (affinité souple, que `gdt-cpus`
offre) ; c'est conçu, non mesuré, et écrit en risque (§13).

**Aucun numéro de cœur.** macOS n'expose aucun épinglage (spec 6.9) : ni le vol par groupe
de cache, ni un placement par cœur n'ont de sens sous macOS. Sous Linux et Windows, où l'on
peut épingler, le vol par groupe de cache est conçu (§3.6), non mesuré.

### 3.4 Les classes de threads, posées et relues

Le moteur nomme ses classes par ce qu'elles demandent ; chaque plateforme les traduit.

| `ThreadClass` | Ce qu'elle demande | macOS (mesurable) | Windows (spécifié) | Linux (spécifié) |
|---------------|--------------------|-------------------|--------------------|------------------|
| `Critical` | latence et débit maximaux : le chemin de la frame | interactive pour l'utilisateur, décalage 0 | qualité de service haute | gentillesse négative si permise, sinon 0 ; borne basse d'utilisation (`uclamp`) |
| `Prompt` | l'utilisateur attend le résultat | initiée par l'utilisateur | haute | 0 |
| `Standard` | sans intention particulière | défaut | (heuristique du système) | 0 |
| `Economy` | débit avec économie d'énergie : service, point d'entrée, travaux de fond | utilitaire | « Eco » (`ThreadPowerThrottling`) | gentillesse positive ; borne haute d'utilisation |
| `Idle` | travail que personne n'attend | arrière-plan | « Eco » | gentillesse maximale |
| `FixedRealtime` | priorité fixe, sans décroissance (politique à tourniquet) | tourniquet POSIX 47 : **sort le thread des classes pour de bon** (spec 6.9) | priorité « temps critique » | `SCHED_RR` si permis |

**Rôles et défauts** (chaque défaut est un réglage, §9) :

| Rôle | Classe par défaut | Pourquoi |
|------|-------------------|----------|
| conducteur de frame (attaché, `frame.md`) | `Critical` | il décide et lance chaque étape ; un retard chez lui retarde toute la frame |
| worker de frame | `Critical` | travail de frame ; classe que la documentation d'Apple réserve au travail que l'utilisateur voit (§8) ; `FixedRealtime` seulement si `prep-ordonnanceur` A le trouve meilleur, et après la question 2 au mainteneur |
| thread principal (attaché) | `Critical` (le système le lui donne déjà : relu « interactive » dans l'essai) | boucle d'événements (P2) |
| worker de service | `auto` : `Economy` sur une machine qui a des niveaux plus lents ; `Standard` sur une machine d'un seul niveau, où ses workers aident la frame (§3.6) | la documentation d'Apple : utilitaire = équilibre entre réactivité, vitesse et énergie ; des observations tierces disent que le système l'oriente vers les cœurs efficacité `[à mesurer : prep-ordonnanceur, partie A]` ; sur un seul niveau, il n'y a pas de cœurs lents vers lesquels l'orienter, et une classe basse le ralentirait quand il aide la frame |
| thread dédié du point d'entrée (`commandes.md`) | `Economy` | demandé par `commandes.md` §5 : il ne doit pas prendre un cœur performance au repos |
| travail de fond très long et sans attente de l'utilisateur | reste sur les workers de service (`Economy`) ; `Idle` n'est **pas** employé par défaut | l'exposé technique d'Apple prévient qu'un thread en arrière-plan peut ne pas tourner du tout pendant longtemps (§8) |

**Poser.** Chaque thread créé par l'ordonnanceur pose sa classe **sur lui-même, en
premier**, avant tout autre code (le système ne permet de la poser que sur le thread
courant, ou dans les attributs de création, que la bibliothèque standard ne donne pas) :
`gdt_cpus::set_thread_priority` (interface sûre ; traduction lue dans son source : §10).
Aucun code du moteur n'appelle une interface de priorité POSIX : seule la classe
`FixedRealtime`, réglage à part, y conduit, et le design le dit au mainteneur avant de la
proposer.

**Relire (EX-13).** Juste après, le thread relit sa classe par
`NSThread::currentThread().qualityOfService()` (`objc2-foundation`, interface sûre).
Essai du 2026-11-17 : pour chacune des cinq classes posées par `gdt-cpus`, la relecture
rend exactement la classe posée ; la priorité relue par l'interface POSIX
(`pthread_getschedparam`) vaut 31 dans tous les cas, elle ne sert donc pas à vérifier ;
`NSThread::setQualityOfService` sur un thread déjà lancé reste sans effet (relu
« défaut »), il ne sert donc pas à poser. Une relecture qui diffère de la demande met le
thread dans l'état `refused` (`task.thread.list`), émet `task.thread.class_refused` et
écrit au journal ; le moteur continue avec ce que le système a pris. Le décalage relatif
dans une classe ne se relit pas (la relecture ne le porte pas) : il est rendu tel que
demandé, marqué « non relu ».

**Changer la classe d'un rôle en marche.** Un réglage de classe prend effet sans
redémarrer : chaque thread du rôle repose sa classe sur lui-même à son prochain passage
au repos, et la relit (`TSK-F18` dépassé).

### 3.5 Trois formes de tâches

| Forme | Ce qu'elle est | Allocation | Où elle sert |
|-------|----------------|------------|--------------|
| **nœud de graphe** | un lot d'un nœud d'un graphe compilé : `TaskRef` de 64 bits (emplacement du graphe, nœud, lot) | aucune | les systèmes d'une étape de frame (§3.7) |
| **tâche à charge fixe** | une `TaskKind` statique (nom, fonction) et une charge de 4 × `u64` (handles, indices, petits nombres), dans un emplacement d'une réserve fixe allouée au démarrage | aucune en régime établi ; réserve pleine → `task.pool_full` | enfants d'un nœud, éléments d'une voie, tâches de service, minuteurs |
| **tâche en boîte** | une fermeture `Box<dyn FnOnce(&TaskContext) + Send>` | une par tâche | démarrage des modules, travaux de fond des commandes, outils ; **jamais dans une frame** : C-2 le refuse |

Une tâche à charge fixe ne porte **aucune référence** : ce qu'elle doit lire, elle
l'atteint par un handle ou un indice (un `FrameBuffer`, un `WorkerLocal`, une donnée de
l'ECS). C'est ce qui la rend `'static` et donc exécutable par n'importe quel worker sans
`unsafe`.

**Format d'une `TaskRef`** (constante de structure, §9) : 2 bits de forme, 10 bits
d'emplacement (graphe, ou bloc de la réserve), 20 bits de nœud ou d'emplacement, 32 bits
de plage de blocs (16 de début, 16 de fin : §3.7). Une `TaskRef` tient dans un `AtomicU64` : c'est ce qui permet des files sans
verrou écrites en Rust sûr (§3.6).

### 3.6 Bandes de priorité, files, ordre de prise, vol

**Quatre bandes**, les mêmes pour toutes les files du moteur :

| Bande | Contenu | Servie par |
|-------|---------|------------|
| `Urgent` | ce qui est sur le chemin de la latence d'entrée à l'image (étapes que `frame.md` marque urgentes) | famille de frame, threads attachés qui y participent |
| `Frame` | les autres nœuds des graphes de frame | famille de frame, threads attachés qui y participent |
| `Service` | tâches de service (journal, pression, vidage des caches, minuteurs) | famille de service |
| `Deferred` | travaux de fond (commandes, outils, chargement) | famille de service ; famille de frame entre deux étapes, pour les travaux écrits en pas (§3.13) |

**Qui aide qui** (des règles, réglables) :

- La famille de service **vole** dans les bandes de frame (`tasks.service_helps_frame`,
  défaut `auto`) quand ses cœurs sont rapides au sens de §3.3 (machine d'un seul niveau, ou
  niveaux de capacité connue proche du plus rapide) : un lot pris par elle ne ralentit pas
  la fin de l'étape, et aucun cœur ne reste sans emploi. Sur une machine à cœurs lents, non
  par défaut : un lot pris par un cœur lent peut allonger la fin de l'étape (des
  observations tierces donnent à un cœur efficacité environ un tiers d'un cœur performance)
  `[à mesurer : bench/ordonnanceur, « aide », sur la machine de référence ; conçu ailleurs]`.
- La famille de frame prend les **pas de travail de fond** quand aucune étape ne tourne
  (`tasks.frame_helps_background`, défaut `between_runs`, §3.13) : un écran de chargement a
  toute la machine.

**Les files.**

| File | Forme | Capacité | Pleine |
|------|-------|----------|--------|
| file locale d'un participant, une par bande servie | file de vol à capacité fixe, à nous, en Rust sûr : emplacements `AtomicU64`, sommet et base alignés sur 128 octets ; algorithme de Chase et Lev dans sa forme pour modèles mémoire faibles (Lê, Pop, Cohen, Zappa Nardelli, PPoPP 2013, §8) ; le propriétaire pose et reprend à la base (dernier entré, premier sorti), les voleurs prennent au sommet | `tasks.local_queue_slots` (256 : 2 Kio par bande) | la tâche part à la file globale de sa bande |
| file globale, une par bande | `BoundedQueue<u64>` de `core.md` (`crossbeam-queue` `ArrayQueue`) | `tasks.global_queue_slots` (1 024) | la tâche s'exécute tout de suite chez celui qui la pose (jamais d'attente, jamais de perte), compté `overflow_inline` |
| emplacement de suite d'un participant | une `TaskRef`, non volable : la première tâche rendue prête par la fin d'un nœud (idée reprise de l'emplacement « tâche suivante » de Tokio, §8) | 1 | — |
| boîte de réception d'un thread attaché, une par bande servie | `BoundedQueue<u64>` | `tasks.attached_inbox_slots` (256) | la tâche s'exécute tout de suite chez celui qui la pose s'il est le thread visé ; sinon erreur comptée `task.inbox_full` et journal |

Une file qui grandit est refusée : celle de `crossbeam-deque` 0.8.8 double son tampon
quand il est plein et le réduit de moitié quand il tombe au quart, et sa file globale
alloue un bloc tous les 63 éléments (lu dans son source) ; un graphe dont la taille varie
d'une frame à l'autre y allouerait en régime établi `[à confirmer : prep-ordonnanceur,
partie C]`.

**L'ordre de prise d'un participant : la priorité avant la localité.** Pour chaque bande
qu'il sert, de la plus haute à la plus basse : son emplacement de suite si la tâche qu'il
porte est de cette bande, sa file locale, sa boîte de réception (thread attaché), la file
globale, puis le vol. Il s'arrête à la première tâche trouvée. Une bande vide se reconnaît
**sans parcourir les files** : chaque bande a un masque « file peut-être non vide », un
mot de 64 bits par tranche de 64 participants ; le propriétaire pose son bit quand il
pose dans une file vide et l'enlève quand il la trouve vide ; seul le propriétaire
l'enlève, donc un bit ne peut jamais manquer pour une file qui a du travail. Une
recherche dans une bande sans travail coûte une lecture par mot du masque, plus une
lecture de la longueur de la file globale : indépendante du nombre de workers (EX-15,
`TSK-F8`).

**Le vol.** Le voleur tire un point de départ au hasard (générateur par participant) et
essaie les bits posés à partir de là ; une prise ratée par conflit se retente une fois,
puis il passe. Au plus la moitié des participants d'une famille cherchent en même temps
(`tasks.max_searching_ratio`) : les autres s'endorment au lieu de se disputer les mêmes
files (règle de Tokio, §8). Vol par groupe de cache : conçu pour Linux et Windows (le
participant épinglé connaît son groupe et y vole d'abord), sans objet sous macOS (§3.3).

### 3.7 Le graphe d'une étape

**Ce qu'on lui donne.** Un `GraphSpec` : des nœuds dans un ordre de déclaration, chacun avec
un nom statique, le module qui le possède, sa bande, son affinité éventuelle (un thread
attaché), son **ensemble d'accès** (`AccessKey` lus et écrits : les clés du monde, attribuées
par `ecs.md` §3.4) et des contraintes d'ordre, et sa **sorte** :

| Sorte de nœud | Ce qu'il reçoit | Combien de tâches | Exemples |
|---------------|-----------------|-------------------|----------|
| **parallèle** (`FrameTask`) | `TaskContext` et une plage de blocs ; il atteint le stockage par la possession partagée qu'il tient depuis sa construction (§3.8) | autant que de lots (ci-dessous) | les systèmes de `ecs.md`, l'application des changements différés « un nœud par magasin », la publication |
| **exclusif** (`ExclusiveTask`) | `&mut` sur l'**entrée** de l'exécution (le monde de la piste et ce qui va avec : §3.8), par un emprunt contrôlé qui n'attend jamais | une | la frontière de commandes et l'horloge, le plan d'application des changements différés, la table des entités et le journal, le bilan du pas, la création en lot, les systèmes déclarés `exclusive` par `ecs.md` |
| **jalon** | rien ; il finit quand quelqu'un appelle `signal_milestone` | aucune | une fin de chargement attendue par une étape |

Qui construit le `GraphSpec` (accord de ce passage avec `ecs.md` §3.9 et `frame.md` §3.7) :
`frame.md` fixe les phases d'un pas et leurs barrières ; `ecs.md` fournit les nœuds de
systèmes, leurs accès et `conflicts` ; ce design compile, installe à la frontière et
exécute.

**Compilation** (hors de la frame ; elle alloue) :

1. arêtes : deux nœuds parallèles sont ordonnés s'ils sont en conflit (`conflicts` de
   `ecs.md`) ; le premier déclaré passe avant ; plus les contraintes d'ordre ; **un nœud
   exclusif est une barrière** : il passe après tous les nœuds déclarés avant lui et avant
   tous ceux déclarés après lui ; deux nœuds exclusifs ne sont jamais concurrents
   (`task.graph_exclusive_unordered` sinon) ; un cycle est refusé (`task.graph_cycle`) ; un
   nœud de bande de frame qui dépend d'un nœud de bande de service ou de fond est refusé
   (`task.graph_band_inversion`) ;
2. réduction transitive des arêtes ;
3. tableaux plats : prédécesseurs, suivants, compteurs atomiques par nœud ;
4. **rang** de chaque nœud : sa place dans l'ordre topologique où les égalités se départagent
   par l'ordre de déclaration. Le rang est stable tant que le `GraphSpec` ne change pas ; il
   change, avec le numéro de version du graphe, quand le graphe est recompilé. `ecs.md` s'en
   sert comme version d'un système et comme clé d'ordre de ses changements différés
   (`NodeRank`, donné par `TaskContext`).

Le même `GraphSpec` donne toujours le même graphe.

**Exécution** (zéro allocation) :

1. le soumetteur remet le compteur de nœuds restants et évalue lui-même les **plans** des
   racines : un nœud dont le plan est nul finit sur place, et ses suivants sont évalués de
   même ; dès qu'un nœud a du travail, ses tâches partent aux workers (une étape où rien
   n'a changé finit donc chez le conducteur, sans réveiller personne : C-5) ;
2. un nœud parallèle dont le plan rend `k` blocs devient **une seule tâche de plage**
   `[0, k)` ; celui qui la prend en garde la moitié basse et repose la moitié haute, jusqu'à
   arriver à la taille d'un lot (ci-dessous), qu'il traite ; un voleur prend toujours
   la moitié la plus ancienne, donc la plus grosse. Une plage de `k` blocs n'occupe jamais
   plus de ⌈log₂ k⌉ emplacements d'une file, **quel que soit le nombre de participants** :
   les files restent de taille fixe (A2, ci-dessous) ;
3. un lot fini décrémente le compteur de lots de son nœud ; le dernier finit le nœud : il
   remet ses compteurs à leur valeur de départ, **décompte le nœud** de l'exécution, **puis**
   libère ses suivants (dans cet ordre : l'essai `r1-essai` a montré qu'en libérant d'abord
   les suivants, le nœud final pouvait finir et réarmer le graphe avant ce décompte, et le
   pas suivant finissait un nœud trop tôt) ;
4. le nœud final (le bilan du pas) décide : **réarmer** le même graphe pour le pas suivant
   (`ExclusiveOutcome::RepeatStep` : remettre le compteur de nœuds, reposer les racines, sans
   allocation, sans passer par le conducteur) ou **finir** : l'entrée et le bilan partent
   dans le port de fin du soumetteur.

**Les lots et la taille des files, à toute échelle (A2).** Le nombre de lots d'un nœud est
`max(1, min(k, participants × tasks.batches_per_participant))`, chaque lot faisant au moins
`tasks.min_blocks_per_batch` blocs ; il ne remplit plus de file, puisque la plage se coupe
à la demande. Avec 64 participants, un nœud de 4 096 blocs à 4 lots par participant donne
256 lots de 16 blocs : la file de celui qui le prend contient au plus 8 moitiés en attente
(log₂ 256), pas 256 lots. Avec 256 participants : 1 024 lots, au plus 10 moitiés. Les 256
emplacements d'une file locale suffisent donc à toute échelle ; la file globale ne reçoit
que les dépôts des threads qui ne sont pas des participants et les débordements, et sa
taille suit le nombre maximal de participants (`auto` : 16 par participant, au moins
1 024) ; la réserve de tâches à charge fixe aussi (`auto` : 64 par participant, au moins
4 096). La suite de tests tourne à 64 et 256 participants forcés (§12).

**Plages de blocs et ordre stable (`ecs.md`).** La plage d'un lot est faite de **blocs**
contigus (l'unité de stockage de `ecs.md`) ; le découpage en lots dépend du nombre de
participants, les blocs non : tout ce qui doit être identique d'une exécution à l'autre
(changements différés, réductions) se range par **rang de bloc**, jamais par lot ni par
worker (§3.18). Qu'une même plage revienne au même worker d'une frame à l'autre n'est **pas**
promis : sans épinglage, un worker n'est attaché à aucun cœur, donc ni à un cache ; c'est
proposé comme réglage mesuré (`tasks.range_affinity`, défaut `off`, §13) ; le rapprochement
par groupe de quatre cœurs est sans objet sous macOS.

**Ordre mélangé, pour les tests (`ecs.md`, attente 7).** Le réglage de développement
`tasks.test.shuffle_seed` mélange, à graine donnée, l'ordre des nœuds prêts en même temps et
l'ordre de prise des lots : une dépendance non déclarée change alors le résultat. Coupé, il
ne coûte qu'une comparaison par nœud prêt ; absent d'un jeu livré.

**Plusieurs exécutions en même temps.** Chaque graphe a son emplacement et ses compteurs ;
deux graphes différents peuvent tourner ensemble (simulation N+1 et préparation du rendu
N, D3). Un même graphe ne tourne qu'une fois à la fois (`task.graph_busy`). Une exécution
peut être armée pour partir à la fin d'une autre (`run_graph_after`).

**Changer le graphe à chaud.** Compilé hors de la frame, installé à la frontière par le
conducteur ; chaque participant garde sa référence au graphe d'un emplacement et la
renouvelle quand le numéro de version change (une lecture par tâche, sur une ligne écrite
seulement à l'installation). La **table des graphes grandit** par blocs de 16 emplacements,
alloués pendant la compilation (hors de la frame), jusqu'à `tasks.max_graphs` (1 024) :
un éditeur avec plusieurs mondes et plusieurs étapes par monde n'est pas limité à un nombre
fixé au démarrage ; au-delà de la borne, `task.too_many_graphs`. Un module éteint n'a plus
aucun nœud (DEC-101).

### 3.8 Le monde pendant une étape : une seule forme pour les trois designs

**Le trou que la seconde passe ferme.** Un lot de simulation (`frame.md` §3.6) joue n pas ;
chaque pas a des sections qui exigent l'accès exclusif au monde (frontière de commandes,
horloge, plan d'application, table des entités, bilan), écrites « un thread, `&mut World` »
par `ecs.md` ; les systèmes, eux, tournent en parallèle sur les workers. La première passe
ne donnait aux tâches qu'un accès partagé à l'entrée, sans dire comment une section
exclusive obtient `&mut`.

**La forme commune** (direction R1 de l'agent qui conduit le chantier, essayée et retenue) :

| Question | Réponse |
|----------|---------|
| Qui possède le monde entre deux lots ? | le **conducteur** (`frame.md`) : la valeur `World` de `ecs.md`, qui tient la possession partagée de `WorldCells` |
| Comment part-il ? | **déplacé** dans l'emplacement de l'exécution : `run_graph_owned(slot, band, input, port)`, où `input` est une `Box` (le monde, la file de commandes datées, l'emplacement de frame) ; déplacer une boîte copie un pointeur, rien n'est alloué. Le conducteur ne peut plus y toucher : c'est le compilateur qui le dit (essai : E0382) |
| Comment les systèmes parallèles atteignent-ils le stockage ? | **pas par l'entrée** : chaque nœud parallèle tient la possession partagée de `WorldCells`, prise **une fois, à sa construction**, hors de toute frame (forme B de `ecs.md` §3.9) ; il emprunte ses blocs par des emprunts contrôlés qui n'attendent jamais. **Aucune opération atomique par tâche sur l'entrée** |
| Comment une section exclusive obtient-elle `&mut World` ? | c'est un **nœud exclusif** : sa tâche emprunte l'entrée en exclusif (une prise et un rendu atomiques) ; l'emprunt est libre par construction, puisque le nœud est une barrière et que les nœuds parallèles ne touchent pas l'entrée |
| Et s'il la trouve prise ? | c'est un défaut de construction du graphe (deux nœuds exclusifs concurrents, ou un lecteur partagé de l'entrée oublié) : la tâche ne fait rien, l'exécution finit en `RunOutcome::Failed { node }` avec le nom du nœud, et **l'entrée revient quand même** au conducteur. Jamais d'attente, jamais de blocage (essai : faute nommée, monde rendu) ; la compilation refuse déjà le cas des deux nœuds exclusifs non ordonnés |
| Comment revient-il ? | à la fin de l'exécution, aucune tâche n'est en vol et personne ne tient l'entrée : le dernier nœud la dépose **aussitôt** dans le port de fin (`CompletionPort` de `frame.md`), avec le bilan (`RunReport`) |
| Comment le conducteur retrouve-t-il l'accès exclusif au stockage, à la frontière ? | `World` en `&mut` : ses méthodes prennent chaque magasin en exclusif (une opération atomique par magasin, sans attente : rien ne tourne) ; si un nœud tournait encore, la prise échouerait (`EcsError::Busy` de `ecs.md`) : un défaut d'ordonnancement nommé, jamais une course |
| Combien de pas par lot ? | le nœud de bilan réarme le graphe (§3.7) : n pas sans repasser par le conducteur |

**Un pas, dans cette forme** (proposition faite à `frame.md` et `ecs.md`, `[à accorder]`) :
barrière « frontière et horloge » → systèmes (parallèles) → barrière « plan
d'application » → un nœud par magasin (parallèles) → barrière « entités et journal » →
publication (parallèle) → barrière « bilan », qui réarme ou rend.

**L'essai `r1-essai`** (2026-11-17, Rust sûr, workers persistants, tâches `'static`) : le
monde est déplacé dans l'emplacement de l'exécution et rendu par un port ; quatre nœuds
exclusifs obtiennent `&mut World` ; les nœuds parallèles passent par un `Arc<WorldCells>`
pris à leur construction ; le nœud de bilan réarme quatre pas par lot.
- Résultat : **1 400 pas, aucun défaut, 0 allocation** sur 300 lots après échauffement, à
  1 et à 8 participants ; à la fin de chaque lot, le conducteur reprend l'accès exclusif à
  chaque bloc du premier coup.
- Graphe mal construit exprès (deux nœuds exclusifs concurrents) : la faute est rendue avec
  le nom du nœud, le monde revient, rien ne se bloque. Quand les deux nœuds ne se recouvrent
  pas dans le temps, l'exécution ne le voit pas : c'est pourquoi la compilation du graphe
  est la vraie garde, l'emprunt contrôlé n'étant que le filet.
- Temps (indicatifs, machine chargée, charge moyenne 13 à 25) : un pas de trois systèmes
  sur 64 blocs de 1 024 éléments, quatre barrières, de l'ordre de 25 µs à un participant ;
  ce n'est pas une mesure.

**Coût d'un nœud exclusif** : une prise et un rendu atomiques de l'emprunt de l'entrée ; et
surtout la **barrière** elle-même : les participants qui n'ont plus rien attendent la fin de
la section exclusive (ils s'endorment après leur rotation), puis sont réveillés quand les
nœuds suivants arrivent. Budget proposé, sur la machine de référence : surcoût d'une
barrière (fin du dernier lot avant elle → premier lot après elle, section exclusive vide)
≤ 5 µs au p50 et ≤ 30 µs au p99 `[à mesurer : bench/ordonnanceur, « barrière »]`. Un pas a
quatre barrières : c'est la raison de garder les sections exclusives courtes, et d'en
fusionner deux quand rien de parallèle ne les sépare.

**`TaskContext::input()` en partagé** : **retiré**. Les rares lecteurs de l'entrée hors du
stockage (la file de commandes datées, l'emplacement de frame) sont des nœuds exclusifs,
ou tiennent eux-mêmes, depuis leur construction, ce qu'ils lisent (une possession partagée
des cellules de l'emplacement de frame, `[à accorder avec frame.md]`). Ainsi aucune tâche
parallèle ne touche l'entrée, et le retour de l'entrée n'attend personne.

**La forme rejetée, et pourquoi (B2).** La première passe prêtait l'entrée aux participants :
chacun prenait un emprunt partagé à sa première tâche de l'exécution, le rendait avant de
dormir ou à la fin, et le dernier à rendre déposait l'entrée. L'essai `lend-essai` l'a joué
avec deux politiques, sur deux exécutions concurrentes (A : 30 lots courts ; B : un lot de
30 ms pris par un participant qui tenait déjà l'emprunt de A) :

| Politique | Retard du retour de A après son dernier lot (20 essais) |
|-----------|----------------------------------------------------------|
| garder l'emprunt jusqu'au repos | p50 29 778 µs, max 29 791 µs : **la durée du lot de B** |
| le rendre dès que la tâche suivante est d'une autre exécution, et toujours avant de dormir | p50 0,0 µs, max 0,1 µs |

La seconde politique tient, mais elle coûte deux opérations atomiques sur une ligne partagée
à chaque changement d'exécution, un protocole de « dernier qui dépose » à prouver, et elle
n'offre toujours pas `&mut`. La forme commune n'a rien de tout cela.

**« Pas de `Rc` ni d'`Arc` dans les données de jeu » (`07-conventions-rust.md`), tel que ce
design l'applique.** La règle vise le graphe d'objets de jeu tenus par des pointeurs
comptés (D1). Ici, il y a **une** possession partagée par monde (`Arc<WorldCells>`), créée
avec le monde et tenue par l'infrastructure (la valeur `World` et les nœuds de systèmes
compilés), et une par graphe compilé (tenue par les participants) : aucune entité, aucun
composant, aucune donnée de jeu ne tient un `Arc` ; leurs comptes ne bougent qu'à la
création d'un monde, à la compilation et à l'installation d'un graphe, jamais dans une
frame (test : compte inchangé pendant 1 000 frames). C'est la même lecture que `ecs.md`
§3.9 ; la conformité en juge.

**Ce que Rust sûr refuse, et ce que cela décide** (essais de la première passe, toujours
valables) : remettre à des workers persistants un nœud qui emprunte une donnée locale est
refusé (E0597) ; une portée à nous, qui le permettrait, ne s'écrit qu'avec `unsafe`, que
DEC-083 n'admet pas puisque cette forme existe ; `rayon-core`, qui offre une portée, est
écarté pour ses verrous et ses allocations (§10). Le contrat de l'arène de `core.md` §6.1
reste honoré au niveau (a) (§3.16) ; le niveau (b) n'est pas offert. Le premier essai
(`sched-essai`) reste la preuve des files et du sommeil : **0 allocation sur 1 000 frames**
de trois systèmes à 256 lots, de 1 à 8 participants, arènes réservées à leur taille.

### 3.9 Sommeil, réveil, rotation : un worker qui n'a rien à faire ne coûte rien

**Primitive.** `std::thread::park` et `Thread::unpark` : sous macOS, un sémaphore de
libdispatch derrière un état atomique ; `unpark` d'un thread qui ne dort pas coûte un
échange atomique, et un seul appel au système s'il dort (lu dans le source de la
bibliothèque standard au commit `58cf8f9c35` de la toolchain 1.99.1). Ni verrou ni
allocation. `crossbeam-utils` `Parker` est écartée : elle prend un verrou et une variable
de condition (lu dans son source, 0.8.23). `[à mesurer : prep-ordonnanceur, partie B]`

**S'endormir, en deux temps, sans perdre un réveil.**

1. **Rotation bornée en temps** : tant que la durée `tasks.spin_before_sleep_us` de sa
   famille n'est pas écoulée (horloge monotone lue toutes les 64 itérations), le
   participant relit les masques des bandes qu'il sert et la longueur des files globales,
   avec `std::hint::spin_loop` entre deux lectures (sur aarch64, une barrière
   d'instructions `isb sy`, lu dans le source de `core`). C'est la règle classique qui
   borne le gâchis : on ne tourne pas plus longtemps que ce que coûterait de s'endormir et
   d'être réveillé. Or ce coût dépend de la machine (DEC-105) : le défaut est donc `auto`,
   **étalonné au démarrage**. Pendant que les modules se déclarent (hors de toute frame),
   deux workers de frame fraîchement créés se réveillent l'un l'autre 200 fois
   (`park`/`unpark`, aller et retour, environ 2 à 10 ms en tout d'après les ordres de
   grandeur attendus) ; la rotation vaut la médiane d'un réveil, plafonnée à 50 µs.
   Si la dispersion est trop forte (p90 au-delà de 4 fois la médiane : machine chargée,
   virtualisée), l'étalonnage est jeté et le repli vaut 20 µs ; l'étalonnage se refait
   quand la topologie change, et sa valeur se lit (`task.topology.get`). Pesé contre un
   nombre par plateforme : un nombre ne suit ni la fréquence des cœurs, ni une machine
   virtuelle, ni le mode d'énergie, et il faudrait une machine de chaque sorte pour le
   fixer ; l'étalonnage coûte quelques millisecondes au démarrage, hors frame. Retenu :
   l'étalonnage, avec un repli. Famille de service : **0** sur une machine à cœurs lents
   (on s'y endort tout de suite), la valeur étalonnée sur un seul niveau. `[à mesurer :
   prep-ordonnanceur, partie B, dit si la médiane étalonnée tombe près de la médiane mesurée
   par le banc]`. Apple déconseille l'attente active et le fait de céder le cœur (§8) :
   la rotation est courte, réglable jusqu'à 0, et le moteur n'appelle jamais une cession
   du processeur.
2. **Annoncer** : le participant pose son bit dans le masque des dormeurs de sa famille
   (opération séquentiellement cohérente), **revérifie** les masques et les files, et
   seulement alors appelle `park`. Celui qui pose une tâche fait l'inverse : il pose, puis
   lit le masque des dormeurs (barrière séquentiellement cohérente entre les deux). L'un
   des deux voit forcément l'autre : aucun réveil ne se perd. Un `unpark` arrivé avant le
   `park` laisse un jeton : le `park` rend tout de suite.

**Réveiller juste ce qu'il faut** (Q-5) : après avoir posé du travail, un participant ne
réveille quelqu'un **que si personne de la famille ne cherche déjà** ; il prend alors un
bit du masque des dormeurs (une comparaison-échange) et réveille ce thread. Celui qui
trouve du travail en cherchant, s'il était le dernier à chercher, réveille le suivant :
la montée en charge suit le travail. Politique `chain` (celle-ci) ou `burst` (réveiller
d'un coup autant de dormeurs que de tâches posées, jusqu'à `tasks.wake_burst_max`) :
`[à mesurer : prep-ordonnanceur, partie B]`, repli `chain`.

**Réveil d'avance.** Le conducteur peut appeler `prewake(n)` un peu avant le début d'une frame
(`frame.md` connaît l'échéance) : n workers sortent du sommeil et tournent pendant leur
rotation, prêts quand les racines arrivent. Sans appel, rien ne change.
`[à accorder avec frame.md]`

**Le gardien du temps.** Les minuteurs de service (§3.12) n'ont pas de thread à eux : le
dernier worker de service qui s'endort, s'il reste un minuteur armé, dort avec une
échéance (`park_timeout`) jusqu'au plus proche ; armer un minuteur plus proche le réveille
pour qu'il recalcule. **Sans minuteur armé, tous les workers dorment sans échéance : zéro
réveil par seconde.**

### 3.10 Attendre

| Qui attend | Comment | Coût |
|------------|---------|------|
| un thread attaché de rôle **`Participant`** (la façade au démarrage, un test, un outil) attend une exécution | **coopératif** : il exécute des tâches de son graphe (et des bandes qu'il sert) ; plus rien à faire et l'exécution pas finie : rotation de sa famille, puis `park` ; le dernier nœud fini l'`unpark` | aucune attente si son graphe a du travail ; un réveil par étape au plus |
| le **conducteur** de `frame.md` | il n'attend pas : la fin de l'étape arrive par son port de fin avec l'entrée possédée (§3.8) ; il dort dans son propre réveil | aucun |
| un thread attaché qui ne participe pas (thread principal) | il demande `is_done(ticket)` à chaque tour de sa boucle, ou attend avec `wait`, qui vide sa boîte de réception pendant l'attente | — |
| un thread extérieur (point d'entrée, outil) | `wait` bloquant, compté (`blocking_waits`) | un `park` |
| une **tâche** | **refusé** : `task.wait_inside_task`, rendu tout de suite (EX-9) ; on déclare une dépendance, un enfant ou un jalon à la place | — |
| un **worker** hors d'une tâche | sans objet : un worker n'appelle jamais `wait` (`task.wait_on_worker`) | — |

Aucune sur-souscription, aucun thread de réserve (`TSK-F5`, CL-2, CL-3) : rien dans le
moteur n'immobilise un worker de frame. Une tâche déclarée **bloquante** (une écriture
de fichier dans un travail de fond, en P1) n'est acceptée que dans les bandes `Service`
et `Deferred` ; au plus `tasks.service.max_blocking` tâches bloquantes tournent en même
temps, les autres attendent leur tour dans une voie (§3.14) ; chaque attente bloquante est
comptée par thread.

### 3.11 Threads attachés, threads dédiés

**Thread attaché** (`attach_current_thread(role, occupancy)`, l'occupation d'un cœur étant déclarée : §3.19) : un thread que l'ordonnanceur n'a pas
créé mais qui possède une donnée ou une boucle — le thread principal (fenêtre et
événements en P2), le conducteur de frame (`frame.md`), plus tard le thread de soumission au
GPU. Il reçoit sa classe (posée et relue), son inscription au journal et au profileur ;
s'il exécute des tâches (rôles `Main` et `Participant`), un indice de participant, une
arène et une boîte de réception par bande servie. Ce qu'un `Conductor` soumet part dans
la file globale de la bande (il n'a pas de file locale). Un nœud
du graphe peut porter son affinité : ses lots vont dans sa boîte et le réveillent par son
`unpark`, ou par le rappel de réveil que son rôle fournit (le thread principal d'une
application macOS dort dans la boucle d'événements du système : P2 fournira le rappel qui
y poste un événement). Son rôle (`AttachedRole`) dit s'il exécute des tâches :

| Rôle | Exécute des tâches ? | Exemple |
|------|----------------------|---------|
| `Conductor` | **non** : il soumet des exécutions, reçoit leur fin par son port, dort le reste du temps ; il n'a ni arène ni file locale | le conducteur de `frame.md` (`frame.md` §3.5 : « il n'est pas un worker ») |
| `Main` | seulement les tâches liées à lui (sa boîte), à chaque tour de sa boucle (`pump`) ; il ne vole pas, pour rester réactif | le thread principal (P2) |
| `Participant` | oui : il vole du travail des bandes de frame pendant qu'il attend une exécution | la façade au démarrage des modules, un test, un outil |

**Thread dédié** (`spawn_dedicated`) : un thread que l'ordonnanceur crée pour un code qui
doit bloquer dans le système (attente d'une socket : le point d'entrée de `commandes.md`).
Il porte un nom (`t3dd-link-accept`…), une classe (`Economy` par défaut), une taille de
pile (réglage par rôle), son inscription au journal et au profileur. Il ne prend aucune
tâche des files. Il est listé par `task.thread.list`, borné par
`tasks.max_dedicated_threads`, et s'arrête par son jeton d'arrêt quand le module qui l'a
créé s'arrête. C'est la seule façon de créer un thread dans le moteur
(`07-conventions-rust.md`, « pas de thread hors de l'ordonnanceur »).

### 3.12 Tâches de service et minuteurs

- **Au point de service** de chaque frontière de frame (`frame.md` le place) : le conducteur
  dépose, dans la bande `Service`, les tâches que `core.md` y range (vidage du journal,
  étape `trim` déclenchée, relecture de la pression quand son intervalle est échu) ;
  elles tournent sur la famille de service pendant que la frame suivante commence.
- **Minuteurs** : table fixe (`tasks.max_timers`), chacun avec une `TaskKind`, une charge,
  une période ou une échéance. Exemples : le vidage du journal quand aucune frame ne
  tourne (`journal.idle_drain_interval_ms`, `core.md`), la lecture de la pression
  (`memory.pressure.poll_interval_ms`). Un minuteur appartient à un module ; l'étape `stop`
  du module le retire. Armé ou non, il ne coûte rien sur les workers de frame.

### 3.13 Travaux de fond : toute la machine quand aucune étape ne tourne

`JobRunner` implémente le `BackgroundRunner` de `commandes.md` : `spawn(JobTask)` dépose une
tâche en boîte dans la bande `Deferred` (la boîte est allouée par l'appel de la commande,
hors de la frame). Le travail reçoit un `TaskContext` qui donne `is_cancelled()`,
`publish_progress(ratio, étape)` et `should_yield()`.

**Le problème (B1).** Avec la première passe, le travail de fond n'avait que les workers de
service : un seul sur un PC de 16 cœurs d'un seul niveau ; quatre cœurs lents sur la machine
de référence pendant qu'un écran de chargement laisse dormir les huit rapides. Le temps de
chargement est un critère face à Unreal (C-S2, P4).

**La règle.** Un travail de fond est écrit **en pas** : chaque appel fait un morceau et rend
`JobStep::Continue` ou `JobStep::Done`. Les workers de frame prennent ces pas **quand aucune
exécution de graphe de bande `Urgent` ou `Frame` n'est en cours** (`tasks.frame_helps_background`,
défaut `between_runs`) ; dès qu'une exécution est soumise, ils finissent le pas en cours et
passent aux nœuds. Un pas qui travaille plus de `tasks.background_step_budget_us` sans
rendre la main est compté et nommé (`task.step_overran`, §3.20) : le budget est un contrat
vérifié, pas une préemption.

**La borne écrite.** Le retard qu'un pas de fond peut infliger au début d'une étape est au
plus **le budget d'un pas** (plus le réveil, si le worker dormait) : le défaut est `auto` =
un seizième de la période d'image visée par `frame.md` (1,04 ms à 60 images par seconde,
0,52 ms à 120), borné à [100 µs, 2 ms] `[à accorder avec frame.md : la période visée est la
sienne]`. Un travail qui ne sait pas se couper (bloquant, ou en un seul appel) ne tourne
jamais sur un worker de frame : il reste à la famille de service.

**L'écran de chargement.** Aucune étape de simulation ne tourne, ou des étapes vides (plan
nul) qui finissent chez le conducteur : tous les workers, de frame et de service, prennent
les pas de chargement ; sur la machine de référence, douze cœurs chargent au lieu de quatre ;
sur le PC de 16 cœurs, seize au lieu d'un. Pendant le jeu, les mêmes workers prennent des pas
entre deux étapes, quand le rythme d'image leur laisse du temps.

**La mesure qui tranche** (`bench/ordonnanceur`, partie « fond », banc annoncé : il faut le
code du moteur) : une charge de chargement découpée en pas (lecture en mémoire et décodage
simulés, 500 ms de travail sur un cœur) avec `tasks.frame_helps_background` à `never` et à
`between_runs` ; on relève le temps total, et pendant un rythme de 60 images par seconde le
retard du début de chaque étape (p50, p99, max). Seuils : temps de chargement divisé au
moins par 2 sur la machine de référence ; retard du début d'étape ≤ budget du pas + 20 µs au
p99. Si le retard dépasse, le défaut passe à `loading_only` (seulement quand aucune piste ne
simule) ; si le gain manque, à `never`. Sur une machine d'un seul niveau, conçu, non mesuré
(DEC-105, point 4).

Une tâche bloquante y reste permise sur la famille de service seule (§3.10), dans la limite
des tâches bloquantes permises (règle de §3.3).

### 3.14 Voies : séquenceur et limiteur, un seul mécanisme

Une **voie** (`LaneSpec { name, max_concurrent, capacity, band }`) est une file ordonnée de
tâches à charge fixe et un nombre maximal de tâches de la voie qui tournent ensemble.
`max_concurrent = 1` : un **séquenceur** (INV-5 : jamais deux à la fois) ; `n` : un
**limiteur**.

- Déposer : l'élément entre dans la file de la voie (`BoundedQueue<u64>`, capacité fixe ;
  pleine → `task.lane_full`) ; si la voie a une place libre (compteur atomique), une
  tâche de vidage est posée dans la bande de la voie.
- Vider : la tâche de vidage exécute les éléments **dans l'ordre de dépôt**, l'un après
  l'autre, puis rend sa place en revérifiant la file (aucun élément n'est oublié).
- **Prérequis** : un élément peut porter un `RunTicket` à attendre. Si l'élément de tête
  n'a pas son prérequis, la voie **s'arrête** (elle ne double jamais un élément) et repart
  quand le prérequis finit. L'ordre est donc toujours l'ordre de dépôt, prérequis compris
  (EX-16 ; `CL-12` dépassé), au prix d'un blocage en tête documenté.
- Aucune allocation par élément (`TSK-F20` et la file du limiteur de la spec dépassés).

### 3.15 Suivre le matériel en marche (DEC-105, point 3)

**Par défaut, en mode `auto`, les deux familles suivent la topologie** : quand ce que le
processus a le droit d'utiliser change, la règle de §3.3 est rejouée et les familles
grandissent ou rétrécissent, sans redémarrer. Ce n'est pas une option conditionnée par une
mesure ; la mesure (`prep-ordonnanceur` E) ne décide que de la façon d'apprendre le
changement et de sa cadence.

**Comment le moteur l'apprend, sans interrogation périodique (D16).**
- macOS prévient d'un changement de mode d'énergie et d'état thermique par deux
  notifications (`NSProcessInfoPowerStateDidChangeNotification`,
  `NSProcessInfoThermalStateDidChangeNotification`). Recherche du 2026-11-17 (DEC-083) :
  `objc2-foundation` 0.3.2 offre les deux noms, mais les deux façons de s'y abonner
  (`addObserverForName_object_queue_usingBlock`, `addObserver_selector_name_object`) sont
  des fonctions `unsafe` (lu dans son source) ; aucune bibliothèque à interface sûre
  trouvée (registre de Cargo, recherche sur le web : seules des liaisons de bas niveau). Le
  moteur ne s'y abonne donc pas en P1, et ne demande pas de crate-frontière pour cela (§10).
- À la place, la **relecture se fait au point de service de la frontière**, pendant que des
  étapes tournent, au plus une fois par `tasks.topology.reread_interval_ms` (défaut `auto` :
  2 000 ms, ou 0 si une relecture coûte plus de 50 µs, `[à mesurer : prep-ordonnanceur,
  partie E]`) : aucun réveil de plus, puisque le point de service passe de toute façon ;
  quand aucune étape ne tourne, rien n'est relu, et la relecture se fait à la reprise. Sous
  Linux (quota et masque, par `available_parallelism` et `gdt-cpus`) et Windows (masque),
  même chemin ; conçu, non mesuré.
- Commande : `task.topology.get {reread: true}`.

**Ce qui se passe quand les nombres changent** (sans redémarrer, `TSK-F18` dépassé) :

| Changement | Ce qui se passe | Délai avant effet |
|------------|-----------------|-------------------|
| des workers arrivent | une tâche de service crée les threads (création hors de la frame) ; ils posent leur classe, la relisent, et volent | une frontière, plus la création d'un thread |
| des workers partent | chacun est marqué « sur le départ » : il finit **la tâche en cours** (jamais interrompue), ne prend plus rien, rend ses emprunts, laisse voler ce qui reste dans ses files (au plus ⌈log₂ k⌉ moitiés de plage par nœud en cours) et sort à son prochain repos | la fin de sa tâche en cours (bornée par le budget de lot, §3.20) |
| un worker de frame devient de service (ou l'inverse) | il repose sa classe sur lui-même à son prochain repos, et la relit | son prochain repos |

Ce qui en dérive suit seul : le nombre de lots d'un nœud se calcule à chaque exécution sur
le nombre de participants **du moment** ; les tâches bloquantes permises et le budget de pas
de fond se recalculent avec la règle. Les files et les emplacements de participants sont
réservés au démarrage pour le **maximum** (`tasks.max_participants`, défaut `auto` : le
maximum d'unités à vie du processus, `cores_max` de chaque niveau, plus
`tasks.attached_participants_max`), jamais pour les cœurs disponibles à l'instant : sinon
rien ne pourrait grandir à la sortie du mode basse consommation.

**Les faits pour les réglages.** La topologie et l'état d'énergie sont aussi des **faits**
dont `reglages.md` tire des défauts (`from_fact`) et des profils : à chaque changement, la
façade met à jour ces faits à la frontière et émet `task.topology.changed`
`[à accorder avec reglages.md : des faits qui changent en marche]`.

### 3.16 Le contrat de l'arène de tâche (`core.md` §6.1), honoré

| Niveau | Ce que fait ce design | Coût |
|--------|-----------------------|------|
| (a) une arène de tâche | chaque participant (worker, ou thread attaché qui participe) possède son `WorkerArena` dans sa boucle ; à chaque tâche, il lit le numéro d'étape (`stage_epoch`, une lecture atomique) ; s'il a changé, il appelle `end_stage` (accès exclusif, aucune tâche en cours) ; puis il prête `TaskScratch<'t>` à la tâche par `TaskContext::scratch()`. C'est la forme A de l'essai de `core.md`, refaite dans l'essai de §3.8 | une lecture atomique par tâche ; aucun verrou ; aucune opération atomique par allocation |
| (b) partage entre les tâches d'une étape | **non offert** : pas de portée (§3.8) | — |
| demande de vidage (`trim_requested_epoch`) | lue une fois par étape, à la remise à zéro | une lecture par étape |

Un thread dédié n'a pas d'arène : il n'exécute pas de tâche.

### 3.17 Compteurs, durées, profilage, sonde

- **Compteurs de base** (toujours compilés) par participant, sur sa propre ligne de 128
  octets, écrits par lui seul avec des écritures relâchées simples (lecture puis
  écriture, aucune opération de lecture-modification-écriture) : tâches exécutées par
  bande, vols réussis et ratés, recherches vides, sommeils, réveils reçus, temps de
  rotation, débordements, attentes bloquantes. Coût visé : moins de 1 ns par tâche
  `[à mesurer : banc annoncé]` ; coupables (`tasks.counters`).
- **Durée par nœud** (deux lectures d'horloge par lot) : `tasks.node_timing`, allumée en
  développement, coupée dans un jeu livré ; elle sert l'attribution du coût par système
  (EX-9 de `core-boucle-de-frame.md`) et `task.graph.get`.
- **Profileur** (build instrumenté seulement, DEC-093) : chaque participant nomme son
  thread (`t3dd_profiling`), chaque tâche ouvre une zone au nom de son nœud ou de sa
  `TaskKind`. Coût nul sans la feature (`t3dd_profiling`, P0). Les threads du client du
  profileur restent hors de l'ordonnanceur et ses verrous restent admis, dans ce seul
  build ; aucun chiffre publié n'en vient.
- **Sonde d'allocation par tâche** (`core.md` §12) : feature `allocation-probe` de
  `t3dd_tasks`, compilée seulement dans le binaire de test de C-2. La boucle exécute
  chaque tâche de frame dans une portée de comptage par thread (`allocation-counter`,
  `core.md` §10) et note, dans une table fixe, le nom de chaque tâche qui a alloué et
  combien. Sans la feature, rien n'est compilé.

### 3.18 Mêmes résultats à 1, 2 ou 8 workers : le contrat de `WorkerLocal` et des sorties rangées

Ce qu'un participant accumule dépend de qui a volé quoi, et le découpage en lots dépend du
nombre de participants. `frame.md` promet un rejeu exact, `ecs.md` le même monde à 1 et à 8
workers : d'où trois règles, écrites dans la documentation de chaque type.

| Ce qu'on veut produire | Par quoi | Ce qui est stable |
|------------------------|----------|-------------------|
| une réduction **exactement** commutative et associative : somme, minimum, maximum d'**entiers** ; ou, et, ou exclusif de bits ; compte ; minimum d'un couple (valeur, rang de bloc) pour départager les égalités | `WorkerLocal<T>` : une cellule par participant, réduite par un nœud suivant (exclusif, ou un nœud de réduction) | le résultat, quel que soit le nombre de participants et l'ordre (l'arithmétique entière est exacte) |
| tout le reste : somme de **flottants**, liste ordonnée, premier trouvé, tampon de sortie | **sortie rangée par bloc** (`BlockOutput<T>`) : une case par bloc du plan (le plan rend `k` blocs, la sortie a `k` cases), écrite par le lot qui traite ce bloc ; le nœud suivant parcourt les cases **dans l'ordre des blocs** | le résultat : les blocs ne dépendent pas du nombre de participants ; seul le regroupement des blocs en lots en dépend, et il ne change pas l'ordre de lecture |
| ce qui ne doit pas dépendre de l'exécution du tout (changements différés) | la clé d'ordre de `ecs.md` : rang du nœud, rang du bloc, rang dans la tâche | l'ordre d'application |

Ce que `WorkerLocal<T>` n'a **pas** le droit de porter : un flottant qu'on additionne, une
liste dont l'ordre compte, quoi que ce soit dont le nœud suivant lirait l'ordre des cellules.
Le type ne peut pas l'interdire au compilateur ; il le documente, le relecteur le vérifie,
et le test suivant l'attrape :

**Test « mêmes résultats »** (§12) : un graphe de trois systèmes qui produisent une
réduction entière par `WorkerLocal`, une somme de flottants par `BlockOutput` et des
changements différés ; joué à 1, 2, 3, 8, 64 et 256 participants forcés, et avec
`tasks.test.shuffle_seed` sur dix graines : l'empreinte du résultat est identique au bit
près dans tous les cas. Une réduction de flottants faite par erreur dans un `WorkerLocal`
fait échouer le test d'au moins une graine (exemple fautif gardé dans les tests).

Coût : `BlockOutput<T>` est tenu par le nœud depuis sa construction, comme les cellules du
monde : une cellule par case, à capacité gardée (redimensionnée sans allocation, sous sa
capacité, par la barrière qui précède le nœud) ; chaque lot n'écrit que les cases de ses
blocs (deux opérations atomiques par case, sur la ligne de la case, que seul ce lot touche).

### 3.19 Les threads qui occupent un cœur sans exécuter de tâches

En P2, le thread de soumission au GPU, et en P6b le thread audio, travailleront pendant la
frame sans prendre de tâches. Avec autant de workers `Critical` que de cœurs rapides, l'un
d'eux serait délogé, et la frame attendrait son lot. Dès maintenant, tout thread attaché ou
dédié déclare, à sa création, **s'il occupe un cœur pendant la frame** (`CoreOccupancy::
DuringFrame` ou `Sleeping`, champ de `DedicatedSpec` et de `attach_current_thread`), et la
règle de §3.3 le retire des unités disponibles pour la famille de frame (`occ`). Exemple de
la table : 8 + 4 avec un thread de soumission occupant → 7 workers de frame. Le thread qui se
déclare `Sleeping` (le point d'entrée de `commandes.md`, le conducteur de `frame.md`) n'est
pas compté. La déclaration est lisible par `task.thread.list` ; une déclaration fausse se
voit sur le banc de l'étape concernée (temps de frame avec et sans le thread), pas par une
lecture en marche (lire le temps de processeur d'un thread demande un appel au système
qu'aucune dépendance retenue n'offre aujourd'hui). P2 et P6b n'ont donc pas à amender ce
design : ils déclarent.

### 3.20 Le budget d'un lot : rendre la borne observable

« Le retard d'une tâche urgente est borné par la durée d'un lot » ne vaut que si la durée
d'un lot est connue. Rien ne la borne d'office : c'est le système qui la fait. Ce design la
rend **observable et pilotable** :

- `tasks.batch_budget_us` (défaut `auto` : un seizième de la période d'image visée, comme
  le pas de fond, borné à [100 µs, 2 ms]) : la durée qu'un lot ne devrait pas dépasser ;
- le découpage s'en sert : le plan d'un nœud peut donner un coût estimé par bloc ; le nombre
  de blocs par lot est alors réduit pour tenir le budget ; sans estimation, il reste celui
  de §3.7 ;
- chaque lot qui dépasse le budget est compté par nœud (`task.graph.get` : dépassements,
  durée la plus longue), et émet `task.batch_overran` avec le nom du nœud, la durée et le
  budget, au plus une fois par nœud et par `tasks.overflow_report_interval_ms` ;
- la mesure se fait avec les deux lectures d'horloge de `tasks.node_timing` : quand ce
  réglage est coupé (jeu livré), les dépassements ne sont pas vus, et `task.status` le dit.

La borne d'une tâche urgente devient : **au plus le budget de lot, et chaque fois qu'elle ne
tient pas, le nœud fautif est nommé**. Même règle pour les pas de fond (§3.13 :
`task.step_overran`).

### 3.21 Une topologie donnée, pour les tests et les autres machines

`read_topology` est remplaçable par une topologie **donnée** :

- en test : `CpuTopology::from_description(&TopologyDescription)` construit une topologie
  depuis une description (niveaux, cœurs, fils, capacités, quota, masque), sans lire le
  système ; `plan_workers` est une fonction pure, testée sur la table de §3.3 (essai
  `rule-essai`) ;
- en développement : le réglage `tasks.topology.override` (un fichier de description, ou
  vide) remplace la lecture au démarrage, et `task.topology.get` dit d'où vient la
  topologie (`read`, `override`). Il permet de jouer sur la machine de référence ce que la
  règle donnerait sur une autre forme de machine : 64 ou 256 participants forcés, un cœur,
  trois niveaux. Il ne change que des nombres lus au démarrage : il ne coûte rien à
  l'exécution, et il reste dans un jeu livré, mais seul l'auteur peut le poser (droit
  « auteur » de `reglages.md`, `[à accorder avec reglages.md]`) ;
- les nombres de workers se forcent aussi directement (`tasks.frame_workers = 64`), pour la
  suite de tests jouée à 1, 2, 3, 64 et 256 participants (exactitude, pas vitesse : sur une
  machine de 12 cœurs, 256 participants s'y partagent le temps).

## 4. API publique

Esquisses. Les seuls génériques publics sont des conteneurs (`WorkerLocal<T>`,
`BlockOutput<T>` : la justification de `core.md` §4 vaut ici) et les petites méthodes qui
délèguent. Les frontières entre crates passent par des objets-traits (`FrameTask`,
`ExclusiveTask`, `RunInput`, `CompletionPort`) et des types concrets.

```rust
// t3dd_topology
pub struct CpuTopology { /* levels, permitted units, quota, line_bytes, page_bytes, source */ }
pub enum TopologySource { Read, Override, Description }
pub struct CoreLevel { pub rank: u8, pub label: LevelLabel, pub capacity: Option<f32>,
                       pub cores_permitted: u16, pub cores_max: u16, pub threads_per_core: u8,
                       pub cores_per_l2: u16, pub l1d_bytes: u32, pub l2_bytes: u64 }
pub fn read_topology(line_bytes: u32, page_bytes: u32) -> Result<CpuTopology, TopologyError>; // never in a frame
impl CpuTopology { pub fn from_description(d: &TopologyDescription) -> Result<Self, TopologyError>; }
pub struct WorkerRules { /* tasks.count_hardware_threads, fast_level_min_capacity, frame_min_share, service_min_share */ }
pub struct WorkerPlan { pub frame: u32, pub service: u32, pub blocking: u32, pub oversubscribed: bool }
pub fn plan_workers(topology: &CpuTopology, occupying: u32, rules: &WorkerRules) -> WorkerPlan; // pure
pub struct EnergyState { pub low_power: Option<bool>, pub thermal: Option<ThermalLevel> }
pub fn read_energy_state() -> EnergyState;
pub enum ThreadClass { Critical, Prompt, Standard, Economy, Idle, FixedRealtime }
pub struct ClassReport { pub requested: ThreadClass, pub read_back: ReadBack, pub mechanism: ClassMechanism }
pub enum ReadBack { Exact(ThreadClass), Differs(ThreadClass), NotReadable }
pub fn apply_class_to_current_thread(class: ThreadClass) -> Result<ClassReport, TopologyError>;
pub fn current_thread_class() -> ReadBack;

// t3dd_tasks
pub enum Band { Urgent, Frame, Service, Deferred }
pub enum Family { Frame, Service }
pub enum CoreOccupancy { DuringFrame, Sleeping }                            // §3.19
pub struct SchedulerConfig { /* resolved tasks.* settings, built by the façade (reglages.md) */ }
pub struct Scheduler; // owns the participants; created by the façade (core.md)
impl Scheduler {
    pub fn start(config: &SchedulerConfig, topology: &CpuTopology) -> Result<Scheduler, TaskError>;
    pub fn apply(&self, config: &SchedulerConfig, topology: &CpuTopology) -> Result<ApplyReport, TaskError>; // §3.15, at the boundary
    pub fn compile_graph(&self, spec: GraphSpec) -> Result<CompiledGraph, GraphError>;      // allocates: never in a frame
    pub fn install_graph(&self, slot: GraphSlot, graph: CompiledGraph) -> Result<(), TaskError>; // at the boundary
    pub fn attach_current_thread(&self, role: AttachedRole, occupancy: CoreOccupancy) -> Result<AttachedThread, TaskError>;
    pub fn spawn_dedicated(&self, spec: DedicatedSpec,
                           body: Box<dyn FnOnce(&DedicatedContext) + Send>) -> Result<DedicatedThread, TaskError>;
    pub fn spawn_fixed(&self, kind: &'static TaskKind, payload: TaskPayload, band: Band) -> Result<(), TaskError>;
    pub fn spawn_boxed(&self, band: Band, traits: TaskTraits,
                       body: Box<dyn FnOnce(&TaskContext<'_>) + Send>) -> Result<TaskHandle, TaskError>; // off-frame only
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError>;
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError>;
    pub fn signal_milestone(&self, milestone: MilestoneRef);
    pub fn job_runner(&self) -> JobRunner;                                   // implements commandes.md's BackgroundRunner
    pub fn status(&self) -> SchedulerStatus;                                 // read by task.* commands, never in a frame
    pub fn stop(self) -> StopReport;
}
pub struct AttachedThread; // !Send: belongs to the thread that attached
impl AttachedThread {
    /// frame.md's lot: the input (world, dated commands, frame slot) is moved in, without allocation,
    /// and comes back through `port` with the report, whatever happens (even on a fault).
    pub fn run_graph_owned(&mut self, slot: GraphSlot, band: Band, args: RunArgs,
                           input: Box<dyn RunInput>, port: &'static dyn CompletionPort) -> Result<RunTicket, TaskError>;
    pub fn run_graph(&mut self, slot: GraphSlot, band: Band, args: RunArgs) -> Result<RunTicket, TaskError>;
    pub fn run_graph_after(&mut self, slot: GraphSlot, band: Band, after: RunTicket) -> Result<RunTicket, TaskError>;
    pub fn wait(&mut self, ticket: RunTicket) -> Result<WaitReport, TaskError>; // cooperative for a Participant
    pub fn is_done(&self, ticket: RunTicket) -> bool;
    pub fn pump(&mut self, budget: NanoDuration) -> PumpReport;             // tasks bound to this thread
    pub fn prewake(&self, family: Family, count: u32);
}
pub struct RunArgs(pub [u64; 4]);                                           // small, copied: frame index, step, track
pub trait FrameTask: Send + Sync + 'static {                                // holds what it reaches since it was built
    fn plan(&self, input: &PlanInput) -> WorkPlan;                          // blocks this run; 0 = nothing to do
    fn run(&self, ctx: &TaskContext<'_>, blocks: core::ops::Range<u32>) -> Result<(), TaskFault>;
}
pub enum ExclusiveOutcome { Continue, RepeatStep, Finish }
pub trait ExclusiveTask: Send + Sync + 'static {
    fn run(&self, ctx: &TaskContext<'_>, input: &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>;
}
pub struct GraphSpec { pub nodes: Vec<NodeSpec> }
pub struct NodeSpec { pub name: &'static str, pub module: ModuleName, pub band: Band, pub affinity: Option<AttachedId>,
                      pub access: AccessSet, pub order: Vec<OrderConstraint>, pub kind: NodeKind }
pub enum NodeKind { Parallel(Box<dyn FrameTask>), Exclusive(Box<dyn ExclusiveTask>), Milestone }
pub struct AccessSet { /* reads, writes: BitSet of AccessKey (the world's keys, ecs.md §3.4) */ }
pub struct NodeRank(pub u32);                                               // stable while the spec is unchanged
pub struct TaskContext<'t> { /* participant, band, args, node rank, graph version, scratch, cancel flag */ }
impl<'t> TaskContext<'t> {
    pub fn scratch(&self) -> &TaskScratch<'t>;                              // core.md §6.1, level (a)
    pub fn participant(&self) -> ParticipantIndex;
    pub fn node_rank(&self) -> NodeRank;
    pub fn args(&self) -> RunArgs;
    pub fn spawn_child(&self, kind: &'static TaskKind, payload: TaskPayload) -> Result<(), TaskError>; // counted in the node
    pub fn is_cancelled(&self) -> bool;
    pub fn should_yield(&self) -> bool;
    pub fn publish_progress(&self, ratio: f32, step: &'static str);
}
pub struct TaskKind { pub name: &'static str, pub run: fn(&TaskContext<'_>, TaskPayload) }
pub struct TaskPayload(pub [u64; 4]);
pub struct WorkerLocal<T> { /* one CacheAligned cell per participant: exact integer reductions only (§3.18) */ }
impl<T: Send> WorkerLocal<T> {
    pub fn new(scheduler: &Scheduler, make: impl FnMut() -> T) -> Self;
    pub fn with_mut<R>(&self, ctx: &TaskContext<'_>, f: impl FnOnce(&mut T) -> R) -> R; // own cell: never contended
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T>;              // reduction, exclusive
}
pub struct BlockOutput<T> { /* one cell per block of the plan, read back in block order (§3.18) */ }
pub struct RunTicket { /* slot + generation */ }
pub enum AttachedRole { Conductor, Main, Participant(&'static str) }
pub trait RunInput: Send + 'static { fn as_any_mut(&mut self) -> &mut dyn core::any::Any; }
pub trait CompletionPort: Send + Sync { fn finish(&self, input: Box<dyn RunInput>, report: &RunReport, outcome: RunOutcome); }
pub struct RunReport { /* fixed size, reused: nodes run and skipped, steps, batches, overruns, per-node times if enabled */ }
pub enum RunOutcome { Done, Failed { node: &'static str, code: ErrorCode } }
pub struct DedicatedSpec { pub name: &'static str, pub class: ThreadClass, pub stack_bytes: usize, pub occupancy: CoreOccupancy }
pub enum JobStep { Done, Continue }
```

Codes d'erreur (domaine `task`, liste fermée, `commandes.md` §3.5.3) : `task.pool_full`,
`task.inbox_full`, `task.lane_full`, `task.graph_busy`, `task.graph_cycle`,
`task.graph_band_inversion`, `task.graph_exclusive_unordered`, `task.unknown_graph`,
`task.too_many_graphs`, `task.wait_inside_task`, `task.wait_on_worker`,
`task.access_conflict`, `task.input_busy`, `task.blocking_in_frame_band`,
`task.class_refused`, `task.thread_spawn_failed`, `task.too_many_threads`,
`task.timer_table_full`, `task.topology_invalid`, `task.stopping`.

## 5. Modèle d'exécution

**Les threads du moteur**, par la règle de §3.3 (P1, exemple sans fenêtre). Entre
parenthèses : ce que la règle donne sur la machine de référence, puis sur un PC de 16 cœurs
d'un seul niveau, à titre d'exemple.

| Thread | Combien | Classe | Ce qu'il fait | Au repos |
|--------|:---:|--------|---------------|----------|
| conducteur de frame (attaché, rôle `Conductor`, `CoreOccupancy::Sleeping` ; en P1 le thread principal de l'exemple, `frame.md` §3.5) | 1 | `Critical` | soumet les lots, évalue les plans des racines, reçoit l'entrée par son port, passe le point de service ; n'exécute aucune tâche | dort dans son propre réveil (`frame.md`) |
| workers de frame | `f` de la règle (8 ; 15) | `Critical` | bandes `Urgent` et `Frame` ; pas de fond entre deux étapes (§3.13) | `park` sans échéance |
| workers de service | `s` de la règle (4 ; 1) | `Economy` sur une machine à plusieurs niveaux, `Standard` sur un seul (§3.4) | bandes `Service` et `Deferred`, minuteurs ; aident la frame quand leurs cœurs sont rapides (§3.6) | `park` ; avec échéance pour le gardien du temps seulement si un minuteur est armé |
| point d'entrée `link` (dédiés, `Sleeping`) | selon la forme retenue par `commandes.md` | `Economy` | sockets | attente du système |
| client du profileur | ses threads | — | build instrumenté seulement (DEC-093) | — |

En P2, le thread principal (boucle d'événements) s'attache en rôle `Main` ; le thread de
soumission au GPU se déclare `DuringFrame` et la règle retire un worker de frame (§3.19) ;
si le conducteur passe sur un thread à lui, ce thread est créé par `spawn_dedicated` puis
s'attache en rôle `Conductor` `[à accorder avec frame.md]`.

**Place dans le pipelining (D3).** La simulation N+1 et la préparation du rendu N sont
deux graphes qui peuvent tourner **en même temps** sur les mêmes workers, chacun dans sa
bande et avec sa propre entrée ; un lot de n pas réarme son graphe sans repasser par le
conducteur (§3.7) ; `run_graph_after` enchaîne deux étapes sans attente. Le GPU N−1 n'est
pas du travail CPU. Les barrières d'un pas sont les nœuds exclusifs que `frame.md` déclare ;
l'ordonnanceur n'en ajoute aucune.

**Ce que coûte chaque opération.** Les budgets valent **sur la machine de référence** ; ils
sont confirmés par le banc annoncé `bench/ordonnanceur` après l'implémentation. Sur une
autre machine, le seuil n'est pas un nombre de nanosecondes : c'est la **barre relative** de
`prep-ordonnanceur` D, mesurée sur la même machine (notre ordonnanceur au moins aussi rapide
que la meilleure bibliothèque de tâches, au p50 et au p99, avec zéro allocation), et le zéro
réveil au repos, qui ne dépend d'aucune machine (DEC-105, point 4).

| Opération | Ce qu'elle fait | Budget proposé (machine de référence) |
|-----------|-----------------|----------------|
| lot pris dans l'emplacement de suite | aucune file ; une lecture atomique (numéro d'étape) ; à la fin, une décrémentation | ≤ 10 ns hors travail |
| poser puis reprendre dans sa file locale | poser : deux lectures, une écriture d'emplacement, une barrière de publication, une écriture ; reprendre : une écriture, une barrière, une lecture (une comparaison-échange seulement pour le dernier élément) | ≤ 15 ns la paire |
| couper une plage | un calcul et une pose de la moitié haute | ≤ 15 ns |
| fin d'un nœud | deux écritures (compteurs remis) ; une décrémentation pour le graphe ; une par suivant | ≤ 10 ns + 3 ns par suivant |
| nœud sans travail (plan = 0) | l'appel du plan, la fin du nœud ; ni file, ni réveil | ≤ 20 ns ; 1 000 systèmes immobiles ≤ 20 µs par frame chez le conducteur, sans réveiller un worker |
| nœud exclusif | prise et rendu de l'emprunt de l'entrée (deux opérations atomiques) ; la barrière : les participants sans travail s'endorment, puis sont réveillés par les nœuds suivants | surcoût d'une barrière ≤ 5 µs au p50, ≤ 30 µs au p99 `[à mesurer : bench/ordonnanceur, « barrière »]` |
| réarmer le pas suivant | remettre un compteur, poser les racines | ≤ 1 µs, sans allocation |
| vol réussi | lectures du masque, barrière, lecture d'emplacement, une comparaison-échange | ≤ 100 ns |
| recherche dans une bande sans travail | une lecture par mot de masque + une lecture de longueur | ≤ 10 ns par bande, quel que soit le nombre de workers |
| réveil d'un worker (côté réveilleur) | barrière, lecture du compteur de chercheurs, lecture et comparaison-échange du masque, `unpark` (un appel au système si le thread dort) | ≤ 5 µs au p99 `[à mesurer : prep-ordonnanceur B]` |
| réveil jusqu'à ce que le worker tourne | sémaphore du système | ≤ 50 µs au p99 `[à mesurer : prep-ordonnanceur B]` |
| attente d'un thread `Participant` | coopérative ; au plus une rotation et un `park` par exécution | aucune si du travail reste |
| fin d'un lot pour le conducteur | l'entrée revient aussitôt par son port (un dépôt dans une file sans verrou), puis son réveil | un `unpark` par lot |
| emprunt d'un bloc (`ecs.md`, forme B) | deux opérations atomiques sur la ligne du bloc | < 1 % du temps d'un système `[à mesurer : prep-ecs Q-ECS10, puis bench/ordonnanceur]` |
| participant au repos | rotation bornée, puis `park` | 0 CPU, 0 réveil par seconde sans minuteur |

## 6. Mémoire

| Donnée | Taille | Allocation | Durée |
|--------|--------|------------|-------|
| files locales | 256 × 8 octets par bande servie, 2 bandes : **4 Kio par participant**, plus deux lignes de 128 octets (sommet, base) par file | démarrage, pour `tasks.max_participants` | processus |
| files globales | 4 bandes × `tasks.global_queue_slots` (`auto` : 16 par participant possible, au moins 1 024) × 16 octets : 64 Kio sur une machine de 12 cœurs, 256 Kio à 256 participants | démarrage | processus |
| boîtes de réception | 256 × 16 octets par bande servie et par thread attaché | à l'attache | jusqu'au détachement |
| masques (bandes, dormeurs, chercheurs) | un mot par tranche de 64 participants, chacun sur sa ligne | démarrage | processus |
| compteurs par participant | 2 lignes de 128 octets | démarrage | processus |
| réserve de tâches à charge fixe | `tasks.fixed_task_slots` (`auto` : 64 par participant possible, au moins 4 096) × 64 octets : 256 Kio sur une machine de 12 cœurs, 1 Mio à 256 participants | démarrage | processus |
| table des graphes | blocs de 16 emplacements, ajoutés à la compilation | compilation, hors frame | processus |
| `BlockOutput<T>` | une cellule par bloc du plan, capacité gardée | construction du nœud ; croissance à la barrière qui le précède, hors régime établi | vie du nœud |
| graphe compilé | par nœud ~48 octets + 4 octets par arête + compteurs alignés par groupe | compilation, hors frame | jusqu'au remplacement |
| arène par participant | `memory.arena.initial_bytes` de `core.md` (1 Mio proposé) | démarrage | processus |
| pile d'un thread | réglage par rôle (§9) | création du thread, hors frame | vie du thread |

**Budget par frame en régime établi : 0 allocation** dans tout l'ordonnanceur (graphe,
files, réveils, voies, minuteurs, tâches à charge fixe). Les seules allocations sont à la
compilation d'un graphe, à la création d'un thread, à l'ouverture d'une voie, et dans une
tâche en boîte (hors de la frame). **Quand rien ne change** : un graphe dont aucun nœud n'a
de travail ne pose aucune tâche et ne réveille personne ; sans minuteur armé, aucun thread
ne se réveille.

Faux partage : chaque sommet, base, masque, compteur et état de participant est un
`CacheAligned` de `core.md` (128 octets sur la machine de référence) ; les emplacements des
files sont lus par les voleurs, écrits par le propriétaire : leur partage est celui de
l'algorithme, borné à la ligne de l'emplacement volé.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucune donnée de jeu dans l'ordonnanceur ; une tâche est un indice, jamais un pointeur compté ; les tâches atteignent l'ECS par emprunts vérifiés. Possessions partagées (`Arc`) : une par monde (`WorldCells`, tenue par la valeur `World` et par les nœuds de systèmes), une par graphe compilé et une pour l'état de l'ordonnanceur ; ce sont de l'infrastructure, pas des données de jeu (lecture écrite en §3.8, la même que `ecs.md` §3.9) ; leurs comptes ne bougent qu'à la création d'un monde, à la compilation et à l'installation d'un graphe. | revue : aucun `Rc`/`Arc` dans une `TaskPayload` ni dans `TaskContext` ; test : le compte de références du graphe ne bouge pas pendant 1 000 frames |
| D2 | oui | Tout le design : workers à vol de travail, graphe par frame dont le parallélisme vient des accès déclarés, priorité commune, aucun thread nommé avec ses files. | C-4 (`bench/ecs-scaling`) ; `bench/ordonnanceur` ; test « urgence d'abord » |
| D3 | oui | Deux graphes (simulation N+1, préparation N) tournent ensemble ; `run_graph_after` enchaîne sans attente ; aucune synchronisation ajoutée. | test : deux exécutions concurrentes, aucune n'attend l'autre hors de ses arêtes ; revue de `frame.md` |
| D4 | oui | Tâches sans allocation, files fixes à toute échelle (plages coupées à la demande), réserve fixe ; entrée déplacée sans allocation ; pas réarmés sans allocation ; arènes de tâche. | **C-2, test bloquant** ; sonde par tâche (§3.17) ; essais : 0 sur 1 000 frames, 0 sur 300 lots de quatre pas |
| D5 | non | Sans objet : aucune réflexion ; les noms des nœuds sont des chaînes statiques. | — |
| D6 | non | Sans objet : aucun pipeline GPU. | — |
| D7 | non | Sans objet : aucun rendu. | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | non | Sans objet : aucune logique interprétée ; une `TaskKind` est une fonction compilée. | — |
| D10 | non | Sans objet pour l'itération ; le poids des deux dépendances nouvelles sur le build se mesure (D14). | — |
| D11 | non | Sans objet : pas d'éditeur en P1. | — |
| D12 | non | Sans objet : ni position ni réseau ; les systèmes de réplication seront des nœuds ordinaires. | — |
| D13 | oui | Aucune I/O sur un worker de frame : une tâche déclarée bloquante est refusée dans les bandes `Urgent` et `Frame` (`task.blocking_in_frame_band`) et ne tourne que sur la famille de service, plafonnée. | test : poser une tâche bloquante en bande `Frame` rend l'erreur ; revue |
| D14 | oui | Deux petites crates, la topologie en couche 0 sans dépendance du moteur hors `t3dd_base` ; aucune API générique entre crates hors `WorkerLocal<T>` ; frontière par objet-trait (`FrameTask`). Le poids de `gdt-cpus` et `objc2-foundation` se mesure. | `prep-ordonnanceur` F ; mesure « socle » de `core.md` |
| D15 | oui | Aucune attente bloquante dans une frame ; inversion de priorité bornée par le budget de lot, chaque dépassement nommé (§3.20) ; pas de fond bornés de même (§3.13) ; réveil d'avance ; rotation étalonnée sur le coût d'un réveil de la machine ; aucune création de thread ni compilation de graphe dans une frame. | `bench/ordonnanceur` : retard d'une tâche urgente, temps de démarrage d'une étape après repos ; C-6 en P2 |
| D16 | oui | Un worker sans travail dort sans échéance ; un nœud sans travail ne pose rien ; aucun minuteur sans tâche ; un module éteint n'a aucun nœud. | test « repos » : 0 réveil en 10 s sans minuteur ; C-5 ; test « module éteint » |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `TSK-F1` une allocation par tâche | trois formes de tâches, dont deux sans allocation (§3.5) | C-2, sonde par tâche |
| `TSK-F2` dépendances par pointeurs, listes sous verrou, références comptées | tableaux plats compilés, compteurs atomiques, aucun verrou (§3.7) | revue ; `bench/ordonnanceur` |
| `TSK-F3` threads nommés hors ordonnanceur | threads attachés dans le même ordre de prise (§3.11) | test « urgence d'abord » avec un nœud lié à un thread attaché |
| `TSK-F4` attente sans pompage depuis un thread nommé | l'attente d'un thread attaché vide sa boîte de réception (§3.10) | test : une tâche liée au thread qui attend s'exécute pendant l'attente |
| `TSK-F5` compensation par threads supplémentaires | aucune ; attente coopérative ; attente dans une tâche interdite (§3.10) | test : nombre de threads constant sous charge ; `task.status` |
| `TSK-F6` aucune topologie hétérogène | niveaux lus, deux familles, classes posées et relues (§3.3, §3.4) | `task.topology.get`, test « classe relue » |
| `TSK-F7` plafond de 4 workers sous macOS | aucun plafond ; une règle sur les unités permises, sur toute forme de machine (exemple : 8 et 4 sur la machine de référence), rejouée en marche (§3.3, §3.15) | test de la règle sur topologies injectées ; `task.topology.get` ; C-4 |
| `TSK-F8` vol linéaire et biaisé, localité avant priorité | masques par bande, départ au hasard, priorité d'abord (§3.6) | `bench/ordonnanceur`, « recherche vide » et « inversion » |
| `TSK-F9` pool à section critique unique | aucune section critique ; files sans verrou | revue |
| `TSK-F10` priorité de thread changée par tâche | jamais ; un travail de fond cède sa place par `should_yield` (§3.13) | revue : aucun appel de classe hors démarrage et repos |
| `TSK-F11` rotation fixe en cycles | rotation bornée en temps, étalonnée au démarrage sur la machine, 0 pour le service sur cœurs lents (§3.9) | `prep-ordonnanceur` B ; test d'étalonnage |
| `TSK-F12` contexte capturé et traçage dès la création | rien capturé ; zones seulement dans le build instrumenté ; durée par nœud coupable (§3.17) | test : sans feature ni réglage, aucune lecture d'horloge par tâche |
| `TSK-F13` aucun héritage de priorité | inversion évitée par construction (Q-6) | `bench/ordonnanceur`, « inversion » |
| `TSK-F14` deux interfaces de lancement aux sémantiques voisines | une interface : trois formes de tâches aux règles écrites (§3.5) | revue |
| `TSK-F15` événement sur condition et mutex | `park`/`unpark` sur sémaphore, sans verrou (§3.9) | `prep-ordonnanceur` B |
| `TSK-F16` sondage déclaré ≠ effectif | aucun sondage ; tout réglage appliqué au démarrage et à chaque changement (§9) | test de couverture de `reglages.md` : valeur déclarée = valeur effective |
| `TSK-F17` files de 1,25 Mo par worker | 4 Kio (§6) | `task.worker.list` |
| `TSK-F18` redémarrage complet pour changer la configuration | workers ajoutés et retirés en marche, y compris quand le matériel disponible change ; classe reposée au repos (§3.4, §3.15) | test : changer `tasks.frame_workers` pendant 100 frames, aucune frame perdue |
| `TSK-F19` pool de liens jamais rendu, plafonné, fatal | aucune structure à nœuds ; épuisement défini (§3.6) | tests d'épuisement de chaque file |
| `TSK-F20` séquenceur à planification complète par maillon | voie : une tâche de vidage exécute les éléments à la suite (§3.14) | `bench/ordonnanceur`, « voie » |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de référence |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement, pas de faux partage | MUST | oui (pour l'ordonnanceur) | tout état écrit par un thread et lu par d'autres sur sa ligne de 128 octets (§6) ; le SoA des données : `ecs.md` | mesurable |
| `T-CPU-2` SIMD sur les boucles chaudes | MUST | non ici | aucune boucle de calcul dans l'ordonnanceur ; les lots qu'il découpe sont faits pour les boucles SIMD de `t3dd_math` | sans objet |
| `T-CPU-3` mimalloc, arènas, pools | MUST | oui (usage) | arène par participant prêtée à chaque tâche (§3.16) ; réserve fixe de tâches | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | **oui** | niveaux lus, deux familles, classes par rôle posées et relues ; affinité stricte impossible sous macOS : remplacée par la classe (§3.3, §3.4) | mesurable pour la topologie et la relecture ; **adaptée** pour le placement `[à mesurer : prep-ordonnanceur A]` |
| `T-CPU-5` files sans verrou, aucun mutex sur le chemin d'une frame | MUST | **oui** | files fixes en Rust sûr, file globale bornée, réveil sans verrou (§3.6, §3.9) | mesurable |
| `T-CPU-6` pas fixe et interpolation | MUST | non ici | `frame.md` ; l'ordonnanceur exécute les étapes qu'on lui soumet | — |
| `T-CPU-7` grandes pages | SHOULD | non | sans objet ici (`core.md` §6.3) | spécifiée seulement |
| `T-CPU-8` changements d'état différés | SHOULD | non ici | `ecs.md` ; l'ordonnanceur garantit qu'aucun nœud ne tourne pendant leur application (frontière de `frame.md`) | mesurable |
| `T-LAT-6` aucune allocation système, I/O ni compilation dans une frame | MUST | oui | §6 ; tâches bloquantes hors des bandes de frame (D13) ; compilation de graphe hors frame | mesurable |
| `T-PIL-1` registre de commandes unique | MUST | oui (ses commandes) | §9 | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui | aucun besoin de fenêtre ; l'exemple `p1-simulation` est sans fenêtre | mesurable |
| `T-PIL-3` test de parité | MUST | oui (ses commandes) | ses commandes entrent dans le test de `commandes.md` | mesurable |
| `T-REG-1` registre de réglages unique | MUST | oui (ses réglages) | §9 ; mécanisme : `reglages.md` | mesurable |
| `T-REG-3` test de couverture des réglages | MUST | oui (ses réglages) | ses réglages entrent dans le test de `reglages.md` | mesurable |

Aucune technique MUST du chantier n'est en écart du fait de ce design ; T-CPU-2, T-CPU-6
et T-CPU-8 sont portées par leurs designs.

### État de l'art

Recherches du 2026-11-17.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| File de vol fixe, emplacement « tâche suivante » non volable, au plus la moitié des workers qui cherchent, réveil seulement si personne ne cherche | Tokio, « Making the Tokio scheduler 10x faster », 2019-10-13, https://tokio.rs/blog/2019-10-scheduler | moins de réveils et de disputes ; localité des chaînes | **oui** (§3.6, §3.9) | `bench/ordonnanceur` |
| File de Chase et Lev prouvée pour les modèles mémoire faibles (ARM), forme C11 à opérations atomiques | Lê, Pop, Cohen, Zappa Nardelli, « Correct and Efficient Work-Stealing for Weak Memory Models », PPoPP 2013, https://fzn.fr/readings/ppopp13.pdf | une file de vol sans verrou **en Rust sûr** (emplacements `AtomicU64`), sans allocation | **oui** (§3.6) | essai compilé (§3.8) ; `prep-ordonnanceur` C donne la barre ; tests sous vérificateur de modèle (§12) |
| Ordonnancement par battement : créer du parallélisme seulement à intervalle, découpage à la demande | Acar, Charguéraud, Guatto, Rainey, Sieczkowski, « Heartbeat Scheduling », PLDI 2018, https://www.chargueraud.org/research/2018/heartbeat/heartbeat.pdf ; mis en œuvre par `chili` 0.2 (2024) et `forte` 1.0 bêta (2025, lus dans leur source) | moins de tâches pour le même équilibrage | **en partie** : la plage d'un nœud se coupe en deux à la demande (§3.7), ce qui borne aussi l'occupation des files à toute échelle ; le battement lui-même (créer du parallélisme à intervalle de temps) s'ajoute plus tard si `bench/ordonnanceur` montre moins de 80 % d'efficacité à 8 workers. `chili` lui-même est écarté (§10) | `bench/ordonnanceur`, partie « équilibrage » |
| Guide d'Apple : classes de qualité de service plutôt que priorités POSIX ; vol de travail avec au moins trois fois plus de tâches que de cœurs ; pas d'attente active, pas de cession du cœur | « Tuning your code's performance for Apple silicon », https://developer.apple.com/documentation/apple-silicon/tuning-your-code-s-performance-for-apple-silicon (lu le 2026-11-17) | placement orienté, cœurs efficacité utilisés, moins d'énergie gâchée | **oui** : classes par rôle (§3.4), `tasks.batches_per_participant` = 4 (§9), rotation courte et réglable, jamais de cession (§3.9) | `prep-ordonnanceur` A et B |
| Exposé technique d'Apple pour les jeux : un pool à la taille du nombre de cœurs lu par `hw.perflevel*`, vol de travail, réveiller juste ce qu'il faut, éviter attente active et cession, la politique à tourniquet pour des workers de frame si besoin (elle sort le thread des classes pour de bon), lignes de cache de 128 octets | « Tune CPU job scheduling for Apple silicon games », Apple Tech Talks 110147 (2021), https://developer.apple.com/videos/play/tech-talks/110147 | même chose ; la politique à tourniquet est une option | **oui**, sauf le tourniquet : `[à mesurer : prep-ordonnanceur A]`, puis question 2 | `prep-ordonnanceur` A |
| Ne pas faire dépendre un travail de haute classe d'un travail de basse classe (l'outil de vérification des threads d'Xcode le signale) | « Scheduling CPU work efficiently », https://developer.apple.com/documentation/xcode/scheduling-cpu-work-efficiently (lu le 2026-11-17) | pas d'inversion de priorité | **oui** : refusé à la compilation du graphe (§3.7) | test `task.graph_band_inversion` |
| Placement observé : arrière-plan seulement sur les cœurs efficacité, classes hautes de préférence sur les cœurs performance, débordement sur les cœurs efficacité quand tout est pris | Eclectic Light, « Tune for Performance: Core types », 2024-12-17, https://eclecticlight.co/2024/12/17/tune-for-performance-core-types/ ; commentaire de `gdt-cpus` 0.2606.1 (« utilitaire et en dessous vers les cœurs efficacité, mesuré ») | hypothèse de départ du choix des classes | **hypothèse**, pas un fait : `[à mesurer : prep-ordonnanceur A]` | `prep-ordonnanceur` A |
| Mode jeu de macOS (clé de l'application) | WWDC25, session 209, https://developer.apple.com/videos/play/wwdc2025/209/ | plus de ressources au jeu | **plus tard (P7)** : c'est une clé du paquet de l'application ; son effet sur les cœurs n'est établi que par des observations tierces | rapport de P7 |
| Linux : bornes d'utilisation par tâche (`uclamp`) pour orienter vers les gros ou les petits cœurs | https://docs.kernel.org/scheduler/sched-util-clamp.html (lu le 2026-11-17) | traduction de `Critical` et `Economy` sous Linux | **conçu**, spécifié seulement | — |
| Windows : niveaux de qualité de service, « Eco » par `SetThreadInformation` (`ThreadPowerThrottling`) | https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service (mise à jour 2025) | traduction de `Economy` et `Idle` sous Windows | **conçu**, spécifié seulement | — |
| Fibres (piles commutées à la main) pour attendre dans une tâche | pratique connue des moteurs | attendre sans bloquer | **non** : commuter une pile demande `unsafe` ou de l'assembleur, et casse l'arène et le journal liés au thread ; l'interdiction d'attendre dans une tâche rend les fibres inutiles (§11) | — |

### Notions tirées de Trillion3D

Sans objet : `docs/regles/11-trillion3d.md` n'attache aucune étude à ce design, et
l'ordonnanceur natif n'a pas d'équivalent dans le moteur web à l'export (ci-dessous).

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| Graphe de frame | réduite | les systèmes de la logique de jeu compilée en WebAssembly (DEC-041) s'exécutent dans l'ordre du graphe compilé, à la façon que `export-web.md` choisira (un seul fil, ou les workers du navigateur) ; l'ordre de déclaration garantit les mêmes résultats |
| Topologie, classes de threads | perdue | le navigateur décide ; l'export ne porte rien de `t3dd_topology` |
| Travaux de fond, minuteurs | réduite | portés par ce que l'export choisit côté page ; signalé dans le rapport d'export |

## 9. Surface de commande

Noms selon la grammaire de `commandes.md` §9.3 (domaine du socle `task`). **Qui déclare** :
`t3dd_tasks`, par le mécanisme de `commandes.md` (dépendance `t3dd_tasks` → `t3dd_command`,
proposée en §13). Toutes rendent l'enveloppe `t3dd.result.v1`.

| Commande ou requête | Classe | Arguments | Résultat | Effet | Événements émis |
|---------------------|:---:|-----------|----------|-------|-----------------|
| `task.status` | `observe` | — | familles, participants actifs et endormis, tâches par bande, débordements, dépassements de budget, attentes bloquantes, réserve de tâches occupée ; si `tasks.node_timing` est coupé, le dit | aucun ; lecture sans verrou | — |
| `task.topology.get` | `observe` | `reread` (booléen) | niveaux, capacités quand connues, unités permises et maximum par niveau, quota, masque, caches, ligne, page, état d'énergie, **source** (`read`, `override`) ; **la règle des nombres de workers, ses paramètres et les nombres qu'elle donne** (EX-12) | relit le système si `reread` | `task.topology.changed` si une valeur a changé |
| `task.topology.plan` | `observe` | une description de topologie (`TopologyDescription`), `occupying` | ce que la règle donnerait sur cette machine (frame, service, bloquantes) : pour qu'un auteur ou un agent voie à l'avance le comportement sur une autre machine | aucun (fonction pure) | — |
| `task.worker.list` | `observe` | `family` (option) | par participant : rôle, famille, classe demandée et relue, compteurs (§3.17), mémoire de ses files, état (actif, endormi, sur le départ) | aucun | — |
| `task.thread.list` | `observe` | — | tous les threads créés ou attachés par l'ordonnanceur : nom, rôle, classe demandée, classe relue, état (`ok`, `refused`), pile, occupation déclarée (§3.19) | aucun | — |
| `task.graph.list` | `observe` | — | emplacements de graphes : nom, version, nombre de nœuds, exécution en cours | aucun | — |
| `task.graph.get` | `observe` | `slot` | nœuds (nom, module, sorte, bande, rang, accès, plan de la dernière exécution, durée et dépassements de budget si `tasks.node_timing`), arêtes, racines, barrières | aucun | — |
| `task.lane.list` | `observe` | — | voies : nom, places, éléments en attente, tête bloquée par un prérequis | aucun | — |
| `task.timer.list` | `observe` | — | minuteurs armés : module, tâche, prochaine échéance | aucun | — |
| `task.counter.clear` | `control` | `dry_run` | compteurs remis à zéro | remet les compteurs de base à zéro | — |
| `task.probe.status` | `observe` | — | sonde d'allocation compilée ou non ; tâches fautives et nombre d'allocations (build de test) | aucun | — |
| — sujets | — | `event.subscribe` | — | — | `task.thread.class_refused`, `task.topology.changed`, `task.workers.changed` (nombres appliqués, avec leur cause), `task.overflowed`, `task.batch_overran` et `task.step_overran` (nom du nœud ou du travail, durée, budget ; au plus un par nom et par `tasks.overflow_report_interval_ms`), `task.access_conflict` (deux noms), `task.run.failed` (nœud, code), `task.graph.installed` |

Les réglages `tasks.*` se lisent et s'écrivent par `setting.get` et `setting.set`
(`reglages.md`). Les travaux de fond se pilotent par `job.*` (`commandes.md`), les systèmes
par les commandes de `ecs.md`, les modules par `module.*` (`core.md`).

**Ce qui ne peut pas être exposé** : soumettre une tâche quelconque, l'attendre ou
l'annuler — une tâche est du code compilé, pas une donnée ; ce qui en tient lieu est
exposé ailleurs (`job.*`, `system.*`, `module.*`).

### Réglages

Règle de DEC-105 : **le défaut d'un réglage qui dépend du matériel est une règle (`auto`)**,
jamais un nombre tiré de la machine de référence ; les fractions et bornes ci-dessous sont
des paramètres de règles, valables sur toute machine. La portée « moteur » est le défaut,
pas une source (`reglages.md` §13) : chaque réglage en nomme au moins une autre.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `tasks.frame_workers` | entier ou `auto` | `auto` : `f` de la règle de §3.3, tiré des faits de la topologie (`from_fact`) | 1 à `tasks.max_participants` − 1 | workers | moteur, projet, plateforme, utilisateur, session | immédiat (§3.15) | — |
| `tasks.service_workers` | entier ou `auto` | `auto` : `s` de la règle | 1 à `tasks.max_participants` − 1 | workers | moteur, projet, plateforme, session | immédiat | — |
| `tasks.frame_min_share` | réel | 0,5 : la famille de frame a au moins la moitié des unités permises, quelle que soit la forme de la machine (§3.3) ; à mesurer : `bench/ordonnanceur` sur la machine de référence, conçu ailleurs | 0,1 à 1 | — | moteur, projet, plateforme | immédiat | — |
| `tasks.service_min_share` | réel | 1/16 : un worker de fond par 16 unités au moins (4 sur 64 cœurs) | 0 à 0,5 | — | moteur, projet, plateforme | immédiat | — |
| `tasks.fast_level_min_capacity` | réel | 0,6 : un niveau d'au moins 60 % de la capacité du plus rapide compte comme rapide, là où le système donne la capacité | 0 à 1 | — | moteur, plateforme | immédiat | — |
| `tasks.count_hardware_threads` | booléen | faux : un worker par cœur, pas par fil matériel (§3.3) ; à mesurer, conçu : partie « fils matériels » du banc annoncé, sur une machine qui en a | — | — | moteur, projet, plateforme | immédiat | — |
| `tasks.max_participants` | entier ou `auto` | `auto` : maximum d'unités à vie du processus (`cores_max` de chaque niveau) + `tasks.attached_participants_max` (§3.15) | 2 à 4 096 | participants | moteur, plateforme | démarrage | — |
| `tasks.attached_participants_max` | entier | 4 : threads attachés qui peuvent participer en même temps (façade, tests, outils) | 0 à 64 | threads | moteur, projet | démarrage | — |
| `tasks.frame_class` | choix : `critical`, `prompt`, `fixed_realtime` | `critical` : documentation d'Apple (§8) ; `fixed_realtime` seulement selon `prep-ordonnanceur` A et la question 2 | — | — | moteur, projet, plateforme | immédiat (au repos de chaque thread) | — |
| `tasks.conductor_class` | choix | `critical` | — | — | moteur, projet | immédiat | — |
| `tasks.service_class` | choix : `auto`, `prompt`, `standard`, `economy`, `idle` | `auto` : `economy` si la machine a des niveaux plus lents, `standard` si elle n'en a qu'un (le service y aide la frame : §3.6) ; à mesurer : `prep-ordonnanceur` A | — | — | moteur, projet, plateforme | immédiat | — |
| `tasks.dedicated_class.<rôle>` | choix | `economy` pour `link` (`commandes.md`) | — | — | moteur, projet | création du thread | — |
| `tasks.spin_before_sleep_us.frame` | entier ou `auto` | `auto` : **étalonné au démarrage** sur la machine où l'on tourne (§3.9) ; repli 20 si l'étalonnage est trop dispersé ou coupé | 0 à 1 000 | µs | moteur, plateforme | immédiat | — |
| `tasks.spin_before_sleep_us.service` | entier ou `auto` | `auto` : 0 sur une machine à plusieurs niveaux (cœurs lents : on s'endort tout de suite), la valeur étalonnée de la frame sur un seul niveau | 0 à 1 000 | µs | moteur, plateforme | immédiat | — |
| `tasks.wake_policy` | choix : `chain`, `burst` | `chain` : réveiller ce que le travail justifie (§8) ; à mesurer : `prep-ordonnanceur` B | — | — | moteur, plateforme | immédiat | — |
| `tasks.wake_burst_max` | entier ou `auto` | `auto` : la moitié des workers de la famille | 1 à 4 096 | workers | moteur, plateforme | immédiat | — |
| `tasks.max_searching_ratio` | réel | 0,5 : Tokio (§8), à mesurer | 0,1 à 1 | — | moteur, plateforme | immédiat | — |
| `tasks.batches_per_participant` | entier | 4 : au moins trois tâches par cœur (Apple, §8), à mesurer : `bench/ordonnanceur` | 1 à 64 | lots | moteur, projet | immédiat | — |
| `tasks.min_blocks_per_batch` | entier | 1, chaque nœud peut demander plus dans son plan | 1 à 65 535 | blocs | moteur, projet | immédiat | — |
| `tasks.batch_budget_us` | entier ou `auto` | `auto` : un seizième de la période d'image visée par `frame.md`, borné à [100, 2 000] (§3.20) | 10 à 100 000 | µs | moteur, projet, plateforme | immédiat | — |
| `tasks.background_step_budget_us` | entier ou `auto` | `auto` : même règle (§3.13) | 10 à 100 000 | µs | moteur, projet, plateforme | immédiat | — |
| `tasks.service_helps_frame` | choix : `auto`, `never`, `steal` | `auto` : `steal` quand les cœurs du service sont rapides au sens de §3.3, `never` sinon ; à mesurer sur deux niveaux : `bench/ordonnanceur`, « aide » | — | — | moteur, projet, plateforme | immédiat | — |
| `tasks.frame_helps_background` | choix : `never`, `loading_only`, `between_runs` | `between_runs` : les workers de frame prennent les pas de fond quand aucune étape ne tourne (§3.13) ; à mesurer : `bench/ordonnanceur`, « fond » | — | — | moteur, projet, plateforme | immédiat | — |
| `tasks.range_affinity` | choix : `off`, `seeded` | `off` : sans épinglage, un worker n'est lié à aucun cache (§3.7) ; `seeded` à mesurer sur Linux et Windows | — | — | moteur, plateforme | immédiat | — |
| `tasks.local_queue_slots` | entier, puissance de deux | 256 : une plage n'occupe que ⌈log₂ k⌉ emplacements, quel que soit le nombre de participants (§3.7) | 64 à 65 536 | emplacements | moteur, projet | démarrage | — |
| `tasks.global_queue_slots` | entier ou `auto` | `auto` : 16 × `tasks.max_participants`, au moins 1 024 | 64 à 2²⁰ | emplacements | moteur, projet | démarrage | — |
| `tasks.attached_inbox_slots` | entier | 256 | 16 à 65 536 | emplacements | moteur, projet | à l'attache | — |
| `tasks.fixed_task_slots` | entier ou `auto` | `auto` : 64 × `tasks.max_participants`, au moins 4 096 | 64 à 2²² | tâches | moteur, projet | démarrage | — |
| `tasks.max_graphs` | entier | 1 024 : la table grandit par blocs de 16 à la compilation (§3.7) ; ce n'est qu'une borne | 16 à 1 024 | graphes | moteur, projet | immédiat | — |
| `tasks.max_timers` | entier | 32 | 1 à 1 024 | minuteurs | moteur, projet | démarrage | — |
| `tasks.max_dedicated_threads` | entier | 16 | 0 à 256 | threads | moteur, projet | immédiat | — |
| `tasks.service.max_blocking` | entier ou `auto` | `auto` : max(1, ⌊workers de service ÷ 2⌋) | 1 à 4 096 | tâches | moteur, projet | immédiat | — |
| `tasks.stack_bytes.frame` | entier | 2 Mio, à mesurer : plus profonde pile observée sur `p1-simulation`, × 4 | 64 Kio à 64 Mio | octets | moteur, projet | création du thread | — |
| `tasks.stack_bytes.service` | entier | 1 Mio, même règle | 64 Kio à 64 Mio | octets | moteur, projet | création du thread | — |
| `tasks.stack_bytes.dedicated.<rôle>` | entier | 256 Kio pour `link` (`commandes.md` : pile réglée petite) | 64 Kio à 64 Mio | octets | moteur, projet | création du thread | — |
| `tasks.counters` | booléen | vrai, à mesurer : coût < 1 ns par tâche | — | — | moteur, projet | immédiat | — |
| `tasks.node_timing` | booléen | vrai en développement, faux dans un jeu livré | — | — | moteur, projet, session | immédiat | — |
| `tasks.overflow_report_interval_ms` | entier | 1 000 | 0 à 60 000 | ms | moteur, session | immédiat | — |
| `tasks.topology.reread_interval_ms` | entier ou `auto` | `auto` : 2 000 au point de service, aucun réveil de plus ; 0 si une relecture coûte plus de 50 µs (`prep-ordonnanceur` E) | 0 ; 500 à 600 000 | ms | moteur, plateforme | immédiat | — |
| `tasks.topology.override` | chemin ou vide | vide : la topologie est lue (§3.21) ; réservé à l'auteur | — | — | projet, session | démarrage | — |
| `tasks.test.shuffle_seed` | entier ou vide | vide : ordre normal ; donné : ordre des nœuds prêts et des lots mélangé à cette graine (§3.7) ; développement et tests seulement | 64 bits | — | session | immédiat | — |

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| format d'une `TaskRef` | 64 bits : 2 de forme, 10 d'emplacement, 20 de nœud, 32 de plage (16 bits de début, 16 de fin, en blocs) | invariant de structure : une tâche doit tenir dans un `AtomicU64` pour des files sans verrou en Rust sûr ; d'où au plus 65 535 blocs par nœud et par exécution, et 1 024 graphes |
| nombre de bandes | 4 | invariant de structure de l'ordre de prise et des masques |
| charge d'une tâche à charge fixe | 4 × `u64` | invariant de structure de la réserve |
| alignement des états partagés | celui de `CacheAligned` (`core.md`) | constante de compilation par cible ; la ligne réelle est lue et vérifiée au démarrage par `core.md` |
| période de lecture de l'horloge pendant la rotation | toutes les 64 itérations | invariant d'implémentation : la durée de la rotation, elle, est réglable |
| taille d'un bloc de la table des graphes | 16 emplacements | invariant d'implémentation de la croissance ; la borne, elle, est réglable |

### Dans l'éditeur

Sans objet : P1 précède le premier éditeur (P3b, DEC-063). Le panneau des tâches viendra au
plus tôt avec P3c ; il n'appellera que les commandes ci-dessus, et la vue chronologique
reste celle du profileur.

## 10. Stack et dépendances

### Le choix qui commande le reste : notre boucle de workers, ou une bibliothèque de tâches

Lu dans les sources le 2026-11-17 : `rayon-core` 1.13.0 (`sleep/`, `latch.rs`,
`registry.rs`, `scope/`, `job.rs`), `chili` 0.2.1, `forte` 1.0.0-beta.2, `bevy_tasks`
0.20.1, `crossbeam-deque` 0.8.8, `crossbeam-queue` 0.3.14, `crossbeam-utils` 0.8.23 ; et
l'essai compilé de §3.8. Critères de DEC-102, dans l'ordre : **capable**, **rapide**,
**réversible**.

| Besoin du moteur (et le chantier où il arrive) | notre boucle (bibliothèque standard + files à nous + `crossbeam-queue`) | `rayon-core` 1.13 | `chili` 0.2 | `forte` 1.0 bêta | `bevy_tasks` 0.20 | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|------|------|------|------|------|------|
| la boucle possède l'arène et la prête à chaque tâche, contrat (a) de `core.md` (P1) | offert (essai) | absent : arène locale au thread en remplacement (forme C de `core.md`) | absent | absent | absent | — |
| aucun verrou sur le chemin d'une frame, réveil compris (P1) | offert : `park`/`unpark` | **absent** : endormir et réveiller un worker prend un verrou et une variable de condition ; un thread extérieur qui entre dans le pool attend sur un verrou | **absent** : verrou global pour partager le travail, thread de battement | non établi (bêta) | absent | impossible sans réécrire leur cœur |
| aucune allocation par tâche (P1, C-2) | offert (essai : 0) | partiel : `join` n'alloue pas ; `scope.spawn` alloue une boîte par tâche | `join` seul | non établi | **absent** : une tâche asynchrone allouée par lancement | — |
| bandes de priorité comparables entre toutes les files (P1, EX-1) | offert | absent (deux ordres seulement) | absent | absent | absent | des pools séparés : contraire à EX-1 |
| deux familles avec classes par rôle, relues (P1, EX-5, EX-13) | offert | partiel : `spawn_handler` crée les threads, un seul pool | absent | absent | partiel | un pool par famille, sans vol entre eux |
| graphe compilé dont les tâches sont des indices (P1, Q-8) | offert | absent (s'écrit dessus avec `join`) | absent | absent | absent | s'écrit chez nous dans les deux cas |
| rotation bornée en temps, aucune cession du cœur (P1, Apple) | offert | **absent** : 32 cessions du processeur avant de dormir | battement périodique | rotation en temps | — | — |
| threads attachés avec boîte de réception (P2 : thread principal, soumission GPU) | offert | absent | absent | absent | partiel | — |
| tâches bloquantes plafonnées, travaux de fond annulables (P1, P4) | offert | absent | absent | absent | partiel | — |
| emprunter `&mut` le monde pour une étape (portée) | **absent** : remplacé par les emprunts vérifiés à l'exécution (§3.8) | offert | offert | offert | offert | une portée à nous demanderait `unsafe` : refusé (DEC-083) |
| maturité | à écrire (noyau de quelques centaines de lignes, essai fait) | 662 millions de téléchargements | 1,4 million | 3 300, bêta | partie de Bevy | — |

**Capable** : seule notre boucle couvre tous les besoins hors la portée ; la portée a un
remplaçant sûr, mesurable. Une candidate qui n'en couvre pas un ne gagne pas sur sa
seule vitesse (DEC-102). **Rapide** : `prep-ordonnanceur` D mesure `rayon-core` et `chili`
sur quatre charges ; leurs chiffres deviennent la **barre** que le banc annoncé
`bench/ordonnanceur` impose à notre boucle, dans le même harnais (au moins aussi bien que
la meilleure, au p50 et au p99, avec zéro allocation). Si la barre n'est pas tenue après
l'implémentation, un amendement rouvre le choix. **Réversible** : aucune autre crate ne
voit les files, les workers ni le sommeil ; les autres designs ne voient que `Scheduler`,
`AttachedThread`, `FrameTask`, `TaskContext`, `TaskKind`, `WorkerLocal` et les tickets.
Passer à une bibliothèque ne toucherait que l'intérieur de `t3dd_tasks`, avec deux
limites écrites : l'arène deviendrait locale au thread (forme C de `core.md`), et les
bandes se feraient par plusieurs pools.

### Les autres choix

| Choix | Candidates (lues le 2026-11-17) | Retenue, et pourquoi | Ce que changer toucherait |
|-------|----------------------------------|----------------------|---------------------------|
| poser la classe d'un thread | `gdt-cpus` 0.2606.1 (cinq classes et le tourniquet, interface sûre, topologie sur trois systèmes) ; `qos-threads` 0.1.3 (deux classes seulement : initiée et utilitaire) ; `thread-priority` 3.1.1 (priorités POSIX seulement : sortirait le thread des classes) ; `dispatch2` 0.3.1 (sa fonction de classe est `unsafe`) ; `objc2-foundation` `NSThread::setQualityOfService` (sans effet sur un thread lancé : essai) | **`gdt-cpus`** : la seule qui pose les cinq classes derrière une interface sûre, et lit aussi la topologie sous Linux et Windows (sinon : lire `/sys` à la main, et sous Windows des appels `unsafe`) | l'intérieur de `apply_class_to_current_thread` et de `read_topology` (`t3dd_topology`) |
| relire la classe (EX-13) | `objc2-foundation` 0.3.2 `NSThread::currentThread().qualityOfService()` (fonction sûre ; essai : relecture exacte) ; `gdt-cpus` (rend ce qui a été demandé, ne relit pas) ; priorité POSIX par `thread-priority` (toujours 31 : ne relit rien) ; aucune autre trouvée | **`objc2-foundation`** ; P2 tirera `objc2` de toute façon pour Metal et la fenêtre | l'intérieur de `current_thread_class` |
| lire les clés de topologie propres à macOS (cœurs disponibles, caches par niveau) | `sysctl` 0.7.1 (déjà retenue par `core.md`) ; `gdt-cpus` | **les deux** : `gdt-cpus` pour la structure, `sysctl` pour `logicalcpu` (disponibles) et les caches par niveau | l'intérieur de `read_topology` |
| état d'énergie | `objc2-foundation` `NSProcessInfo` (`isLowPowerModeEnabled`, `thermalState` : fonctions sûres, essai) | **retenue** | l'intérieur de `read_energy_state` |
| file globale | `crossbeam-queue` `ArrayQueue` (fixe, sans allocation après création ; sous forte dispute, son attente finit par céder le processeur, lu dans `crossbeam-utils` 0.8.23) ; `crossbeam-deque` `Injector` (un bloc alloué tous les 63 éléments) | **`ArrayQueue`**, par le `BoundedQueue` de `core.md` ; la cession sous dispute est mesurée (`prep-ordonnanceur` C3) ; repli si elle coûte trop : une file bornée à nous sur `AtomicU64`, en Rust sûr | l'intérieur de `BoundedQueue` |
| file locale de vol | `crossbeam-deque` `Worker` (grandit et rétrécit en allouant) ; la nôtre, fixe, sur `AtomicU64` | **la nôtre** : zéro allocation garantie, rien de `unsafe` (essai) ; `prep-ordonnanceur` C donne le temps de `crossbeam-deque` comme barre | un module de `t3dd_tasks` |
| sommeil et réveil | `std::thread::park`/`unpark` ; `crossbeam-utils` `Parker` (verrou et condition) ; `parking_lot_core` (verrou de la plateforme sous macOS) | **la bibliothèque standard** : sans verrou (§3.9) | un module de `t3dd_tasks` |
| emprunts vérifiés à l'exécution dans l'ECS | `atomic_refcell` 0.1.14 (essai : refus sans attente) ; `RwLock::try_read`/`try_write` de la bibliothèque standard (sans attente aussi, mais c'est un verrou par son nom et son type) | **`atomic_refcell`**, proposée à `ecs.md` `[à accorder avec ecs.md]` | l'intérieur du stockage de l'ECS |
| vérification des files sans verrou | `loom` (vérificateur de modèle des entrelacements), en dépendance de test seulement | **proposée** pour les tests de la file fixe et du protocole de sommeil (§12) ; licence et version à contrôler au lot L2 | tests seulement |

La licence se contrôle sur toute la chaîne, avec les options retenues (DEC-061). Résolu le
2026-11-17 dans un projet d'essai hors du dépôt, toolchain 1.99.1 ; `cargo deny` 0.21.0
avec le `deny.toml` du dépôt : **bans ok, licenses ok, sources ok**, 38 paquets toutes
cibles (avec `bumpalo`, `crossbeam-queue` et `sysctl` déjà retenues par `core.md`).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `gdt-cpus` | 0.2606.1 | `default-features = false` | MIT OR Apache-2.0 | `bitflags` ; `libc` (Linux, macOS) ; `windows` 0.62.2 et sa famille (Windows) ; `raw-cpuid` (x86-64) : toutes dans la liste blanche | admise |
| `objc2-foundation` (macOS seulement, `cfg`) | 0.3.2 | `default-features = false`, `std`, `NSThread`, `NSObjCRuntime`, `NSProcessInfo` | MIT | `objc2` 0.6.5, `objc2-encode` 4.1.0 (MIT) | admise |
| `objc2` (macOS seulement) | 0.6.5 | `std` | MIT | `objc2-encode` | admise |
| `sysctl` (macOS seulement) | 0.7.1 | défaut | MIT | contrôlée par `core.md` | admise |
| `crossbeam-queue` | 0.3.14 | défaut | MIT OR Apache-2.0 | `crossbeam-utils` | admise (par `core.md`) |
| `atomic_refcell` (pour `ecs.md`) | 0.1.14 | défaut | Apache-2.0 OR MIT | aucune | admise |
| `allocation-counter` (feature `allocation-probe`, tests seulement) | 0.8.1 | aucune | MIT/Apache-2.0 | aucune | admise (par `core.md`) |

Aucun écart à la stack imposée : elle n'impose rien pour l'ordonnanceur.

### Frontières non Rust

**Aucune crate-frontière demandée par ce design.**

Recherche faite le 2026-11-17 (DEC-083), pour chaque appel au système dont l'ordonnanceur
a ou aurait besoin :

| Appel | Pistes cherchées (sources lues, date) | Résultat |
|-------|----------------------------------------|----------|
| poser la classe du thread courant | registre de Cargo : `gdt-cpus` (https://crates.io/crates/gdt-cpus, source 0.2606.1), `qos-threads` (https://crates.io/crates/qos-threads, 0.1.3), `thread-priority` (3.1.1), `dispatch2` (0.3.1), `objc2-foundation` (0.3.2) ; documentation d'Apple (§8) | **`gdt-cpus`, interface sûre** : aucune frontière |
| relire la classe | mêmes pistes, essai compilé | **`objc2-foundation`, fonction sûre** : aucune frontière |
| lire la topologie et l'état d'énergie | `sysctl` 0.7.1, `gdt-cpus`, `objc2-foundation` `NSProcessInfo` | interfaces sûres : aucune frontière |
| poser l'étiquette d'affinité | aucune bibliothèque à interface sûre trouvée (`gdt-cpus` dit, dans son source, que l'épinglage n'est pas pris en charge sous Apple Silicon et ne pose pas l'étiquette) | **non utilisée** : l'en-tête du système la dit expérimentale ; son effet n'est pas établi (spec 6.9) ; aucun besoin en P1 |
| numéro du cœur courant | aucune interface sûre trouvée | **non utilisé** : sans épinglage, un numéro ne dit rien d'utile (§3.3) ; `prep-ordonnanceur` A reconnaît le type de cœur à la vitesse, sans lui |
| décalage relatif libre dans une classe | `gdt-cpus` n'offre que 0 et −4 (interactive) | **non utilisé** en P1 ; à demander si une mesure le justifie |
| politique de contrainte de temps, groupe de travail du système | aucune interface sûre trouvée | **hors de P1** : l'audio (P6b) en aura besoin ; `audio.md` fera le dossier |
| s'abonner aux notifications de mode d'énergie et d'état thermique (macOS) | `objc2-foundation` 0.3.2 (source lue : les deux noms de notification existent, mais `addObserverForName_object_queue_usingBlock` et `addObserver_selector_name_object` sont `unsafe`) ; registre de Cargo et recherche sur le web du 2026-11-17 (liaisons de bas niveau seulement) | **non utilisé** : la relecture au point de service suffit et ne coûte aucun réveil (§3.15) ; une crate-frontière se demanderait seulement si une mesure montrait qu'un changement d'énergie doit être suivi plus vite qu'à la frontière suivante |
| unités permises au processus (masque, quota) | `std::thread::available_parallelism` (bibliothèque standard : masque et quotas cgroup v1 et v2 sous Linux, documentation au commit `58cf8f9c35`) ; `gdt-cpus` `current_affinity` (Linux, Windows) | interfaces sûres : aucune frontière |

Bibliothèques retenues qui contiennent du `unsafe` :

| Bibliothèque | Ce qui la rend digne de confiance |
|--------------|-----------------------------------|
| `gdt-cpus` | **jeune** (créée en mai 2025, environ 100 000 téléchargements) : c'est un risque (§13). Son `unsafe` est petit et lisible : 16 occurrences dans son module macOS (13 pour les classes et priorités, 3 pour la lecture des clés), chacune commentée ; nous n'en appelons que deux fonctions, enfermées dans `t3dd_topology` |
| `objc2`, `objc2-foundation` | projet de référence des liaisons Apple en Rust, base de `winit` et de l'écosystème Metal ; P2 en dépendra de toute façon |
| `crossbeam-queue`, `crossbeam-utils` | projet crossbeam, base de la concurrence de l'écosystème |
| `atomic_refcell` | 16,7 millions de téléchargements, dépôt de Mozilla (https://github.com/mozilla/atomic_refcell) |
| la bibliothèque standard (`park`, `unpark`) | — |

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **`rayon-core` comme ordonnanceur** | la plus éprouvée ; offre la portée qui laisse emprunter le monde | verrou et condition à chaque sommeil et réveil d'un worker ; un thread extérieur (le conducteur) attend sur un verrou ; `scope.spawn` alloue ; aucune bande de priorité ; 32 cessions du processeur avant de dormir ; la boucle n'est pas à nous, donc l'arène (a) devient locale au thread (§10). Gardée comme barre de vitesse (`prep-ordonnanceur` D) |
| **`chili`, `forte`** | ordonnancement par battement, coût par tâche très bas | `chili` : verrou global pour partager le travail, un thread de battement hors de l'ordonnanceur ; `forte` : en bêta, 3 300 téléchargements. Leur idée (découpage à la demande) est gardée pour plus tard (§8) |
| **Un exécuteur asynchrone** (`bevy_tasks`, `async-executor`, `tokio`) | un modèle connu de l'écosystème | une tâche allouée par lancement ; aucun ordre de priorité ; `commandes.md` refuse déjà un exécuteur dans l'hôte |
| **GCD (`dispatch_apply`) par `dispatch2`** | conseillé par Apple, connaît les cœurs | ses threads sont hors de l'ordonnanceur (règle des threads), propre à Apple (rien pour Linux et Windows), aucune bande commune, la boucle n'est pas à nous |
| **Une portée à nous dans une crate-frontière** (effacer la durée de vie d'un emprunt et garantir la jointure, comme le font les bibliothèques de portée) | emprunter le monde sans vérification à l'exécution | `unsafe` pour un gain de quelques opérations atomiques par bloc ; DEC-083 et DEC-086 ne l'admettent qu'en dernier recours, mesure à l'appui : la voie sûre existe et se mesure (§3.8) |
| **`std::thread::scope` à chaque étape** | une portée sans `unsafe` | crée et détruit des threads à chaque étape (dizaines de microsecondes chacun), aucune arène gardée, aucune classe |
| **Les données du monde passées par propriété** (déplacer les colonnes dans les tâches puis les rendre) | sûr, sans emprunt | plusieurs lecteurs d'une même colonne en parallèle exigent un partage, donc un compteur de références ; plus lourd et moins lisible que l'emprunt vérifié |
| **Fibres** | attendre dans une tâche sans bloquer | `unsafe` ou assembleur pour commuter les piles ; l'arène et l'anneau du journal sont liés au thread ; inutile puisque l'attente dans une tâche est interdite (§3.10) |
| **Sur-souscription** (un thread de réserve quand un worker bloque) | tolère le code qui bloque | c'est le défaut `TSK-F5` : plus de threads, commutations, migrations ; ici on n'attend pas dans une tâche |
| **Un thread nommé par rôle avec ses files** | une donnée liée à un thread | deux mondes de files (`TSK-F3`) ; remplacé par le thread attaché dans le même ordre de prise |
| **Priorités POSIX ou tourniquet par défaut** | priorité fixe, sans décroissance | sort le thread des classes pour de bon, et la classe est le seul levier documenté vers les cœurs ; gardé comme réglage, mesuré (`prep-ordonnanceur` A) |
| **Épingler les threads** | placement garanti | rien de documenté ne l'offre sous macOS (spec 6.9) ; conçu pour Linux et Windows seulement |
| **Une file globale unique, sans files locales** | la plus simple | dispute de tous les workers sur la même ligne à chaque tâche |
| **Des files qui grandissent** (`crossbeam-deque`) | jamais pleines | allouent en régime établi ; une file fixe avec débordement vers la file globale, puis exécution sur place, ne perd rien |
| **Recompiler le graphe à chaque frame** | aucune gestion de version | allocations et tri à chaque frame : le défaut `TSK-F2` en pire |
| **Remettre à zéro tous les compteurs du graphe à chaque frame** | simple | un passage sur tous les nœuds par frame ; chaque nœud remet les siens en finissant, sans coût de plus |
| **Liste des dormeurs sous verrou** | simple | un verrou sur le chemin du réveil ; remplacé par un masque atomique |
| **Une rotation en nombre d'itérations** | sans lecture d'horloge | sa durée dépend du cœur et de sa fréquence (`TSK-F11`, CL-16) ; bornée en temps ici |
| **Le vol par groupe de cache sous macOS** | localité des données | rien ne relie un worker à un groupe sans épinglage ; inutile sous macOS, conçu ailleurs |
| **Un thread minuteur dédié** | simple | un thread de plus, qui se réveille ; remplacé par le gardien du temps (§3.9) |
| **Prêter l'entrée possédée aux participants** (première passe : un emprunt partagé par participant et par exécution, le dernier qui rend dépose) | une seule entrée pour tout le graphe | essai `lend-essai` : en gardant l'emprunt jusqu'au repos, le retour d'une étape attend la fin d'un lot d'une autre exécution (29,8 ms dans l'essai) ; en le rendant à chaque changement d'exécution, le retard tombe à moins d'une microseconde mais deux opérations atomiques partagées par changement restent, et il n'offre toujours pas `&mut` ; remplacé par la forme commune de §3.8 |
| **La possession partagée du monde tenue par la boucle des workers** (`ecs.md` §3.9, texte actuel) | une seule copie par worker | la boucle devrait connaître chaque monde et le renouveler à chaque installation ; tenue par le nœud de système depuis sa construction, elle ne coûte rien de plus et la boucle reste ignorante du monde (§13) |
| **Une part fixe des cœurs par niveau** (« niveau 0 → frame, niveaux suivants → service », première passe) | simple sur la machine de référence | sur une machine à 2 cœurs rapides et 8 lents, deux workers pour l'image et six cœurs sans emploi ; sur trois niveaux, les gros cœurs du niveau 1 au fond ; remplacée par la règle sur les unités permises et la capacité (§3.3) |
| **Compter tous les cœurs de la machine** (ou `available_parallelism` seul, partout) | une seule lecture | un conteneur, un masque, une machine virtuelle ou un quota donnent moins de cœurs au processus que la machine n'en a ; et sous Windows au-delà de 64 processeurs, ce nombre peut être faux dans les deux sens (§3.3) |
| **Un plafond de workers de service tiré des puces Apple** (4, première passe) | correspond à la machine de référence | une valeur supposée du matériel (DEC-105) ; remplacé par la règle |
| **Un nombre de rotation par plateforme** | aucune mesure au démarrage | ne suit ni la fréquence, ni la machine virtuelle, ni le mode d'énergie ; remplacé par l'étalonnage au démarrage, avec repli (§3.9) |
| **Poser tous les lots d'un nœud d'un coup** (première passe) | le plus simple | à 64 participants, un nœud remplit une file ; à 256, il déborde à chaque nœud puis s'exécute sur place ; remplacé par la plage coupée à la demande (§3.7) |
| **S'abonner aux notifications d'énergie par une crate-frontière** | apprendre le changement à l'instant | `unsafe` pour gagner au plus une frontière de frame ; la relecture au point de service ne coûte aucun réveil (§3.15) |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-2` | graphe de `p1-simulation` en régime établi ; fenêtre de comptage de `core.md` ; la sonde par tâche nomme la tâche fautive | `bench/alloc-frame` (`core.md`), feature `allocation-probe` | 0 |
| `C-4` | efficacité à 8 workers de frame sur la charge de l'ECS, sur la machine de référence (C-4 est défini sur ses 8 cœurs performance), classes vérifiées par `task.thread.list` | `bench/ecs-scaling` (`ecs.md`) | ≥ 80 % |
| règle des nombres de workers (DEC-105) | `plan_workers` jouée sur la table de §3.3 et sur des topologies tirées au hasard (1 à 512 unités, 1 à 4 niveaux, quotas, masques, threads occupants) : nombres attendus, et toujours au moins un worker par famille, aucune unité permise sans emploi, frame ≥ la moitié des unités au-delà d'une | test (`rule-essai` en est le premier jet) | exact |
| suivre le matériel | topologie donnée qui change en marche (12 → 4 → 12 unités) pendant 1 000 frames : aucune frame perdue, aucune tâche perdue, les nombres suivent à la frontière suivante | test, avec `tasks.topology.override` | exact |
| exactitude à toute échelle | toute la suite de tests de l'ordonnanceur jouée à 1, 2, 3, 64 et 256 participants forcés | test (exactitude, pas vitesse) | tous les tests passent |
| mêmes résultats | test « mêmes résultats » de §3.18 : 1, 2, 3, 8, 64, 256 participants et dix graines de mélange | test | empreinte identique au bit près |
| nœuds exclusifs et réarmement | `&mut` obtenu à chaque barrière ; n pas joués par réarmement ; deux nœuds exclusifs non ordonnés refusés à la compilation ; entrée prise par erreur : faute nommée et entrée rendue ; la règle « décompter avant de libérer » (course trouvée par `r1-essai`) tenue sous 10⁵ lots | tests (`r1-essai` en est le premier jet) | exact ; 0 allocation |
| barrière | surcoût d'une barrière sur la machine de référence | `bench/ordonnanceur`, « barrière » | ≤ 5 µs p50, ≤ 30 µs p99 |
| fond | §3.13 : chargement découpé en pas, avec et sans aide des workers de frame ; retard du début d'étape | `bench/ordonnanceur`, « fond » | chargement au moins 2 fois plus court ; retard ≤ budget du pas + 20 µs au p99 |
| fils matériels | §3.3 : une charge de calcul par blocs, cœurs comptés puis fils comptés | `bench/ordonnanceur`, « fils matériels » ; conçu, mesurable seulement sur une machine qui en a | le défaut `count_hardware_threads` suit le plus rapide au p99 |
| `C-5` (contribution) | `p1-simulation` immobile : nombre de lots posés et de réveils par frame, temps des plans chez le soumetteur | `bench/scene-immobile-cpu` (`frame.md`) | 0 lot posé, 0 réveil ; ≤ 20 ns par nœud sans travail |
| coûts par opération | budgets de §5 : suite, file locale, fin de nœud, nœud vide, vol, recherche vide, réveil, emprunt | **banc annoncé `bench/ordonnanceur`** (code du moteur ; après implémentation) | budgets de §5 ; et au moins aussi bien que la meilleure bibliothèque de `prep-ordonnanceur` D sur ses quatre charges |
| équilibrage | efficacité à 1, 2, 4, 8 participants sur la charge D1 et sur des lots de durées inégales | `bench/ordonnanceur` | ≥ 80 % à 8 ; sinon découpage à la demande (§8) |
| inversion | retard d'une tâche `Urgent` posée pendant que 8 participants exécutent des lots `Frame` ; budget de lot de 200 µs ; un lot fautif qui dure 2 ms | `bench/ordonnanceur` | ≤ budget de lot + 20 µs au p99 ; le lot fautif est nommé par `task.batch_overran` |
| aide des cœurs lents | `bench/ordonnanceur` D2 sur la machine de référence avec `tasks.service_helps_frame` = `never` puis `steal` : p50, p99 et écart-type du temps de frame | `bench/ordonnanceur` | la règle `auto` passe à `steal` sur les machines à plusieurs niveaux si p50 gagne ≥ 5 % sans dégrader p99 ni l'écart-type au-delà du bruit |
| repos | 10 s sans frame ni minuteur, puis avec le seul minuteur du journal | `bench/ordonnanceur` | 0 réveil sans minuteur ; exactement un réveil par période du minuteur |
| emprunts | coût des emprunts vérifiés sur la charge de l'ECS, selon la taille des blocs | `bench/ordonnanceur`, après `prep-ecs` Q-ECS10 | < 1 % du temps des systèmes |
| placement, réveil, files, bibliothèques, topologie, poids | bancs préparatoires (bibliothèques et appels de la plateforme seulement) | **`bench/prep-ordonnanceur`**, parties A à F (demande remise à l'agent qui conduit) | règles de la demande |

**Bancs préparatoires demandés** (`bench/prep-ordonnanceur/`, écrit par un agent de mesures,
sans logique du moteur ni `unsafe`) : A placement par classe, B coût d'un réveil, C files
de référence, D bibliothèques de tâches (barre de vitesse), E topologie et état
d'énergie, F poids des dépendances. Questions du design qui en attendent la réponse :
Q-S1 (classe des workers de frame), Q-S2 (classe et nombre des workers de service), Q-S3
(rotation), Q-S4 (politique de réveil), Q-S5 (files), Q-S6 (barre de vitesse), Q-S7
(cadence de la relecture de la topologie au point de service : le suivi lui-même n'est pas
en question), Q-S8 (poids), Q-S9 (étalonnage de la rotation au démarrage). Ce qui ne se
mesure que sur d'autres machines est écrit « conçu, non mesuré » dans la demande. Chaque question a une règle de repli si la
mesure tombe dans le bruit (DEC-103).

**Tests unitaires et d'intégration prévus** : file fixe (pose, reprise, vol concurrent à 8
voleurs : chaque tâche exécutée exactement une fois, INV-1 ; épuisement ; essais sous
vérificateur de modèle des entrelacements) ; protocole de sommeil (aucun réveil perdu :
10⁶ cycles « poser au moment où l'autre s'endort ») ; graphe (même graphe pour le même
`GraphSpec` ; cycle refusé ; inversion de bande refusée ; nœud vide fini sur place ;
compteurs remis par chaque nœud sur 10⁴ frames ; imbrication : le nœud finit après ses
enfants ; jalon ; `run_graph_after`) ; « urgence d'abord » ; attente dans une tâche
refusée (`task.wait_inside_task`) ; tâche bloquante en bande `Frame` refusée ; voie à une
place : jamais deux à la fois, ordre de dépôt gardé avec prérequis ; minuteurs : aucun
réveil sans minuteur ; « un cœur » : un worker de frame et un de service sur une topologie
d'une unité, un lot de quatre pas et un travail de fond finissent ; étalonnage de la
rotation (valeur dans les bornes, repli quand la dispersion est forte) ; budget de lot et de
pas : dépassement compté et nommé ; « classe relue » sur chaque thread créé ; classe changée en marche ;
workers ajoutés et retirés en marche sans frame perdue ; **module éteint** : aucun nœud du
module dans `task.graph.get`, aucun minuteur à lui, aucun lot de lui posé ; conflit
d'emprunt rendu comme erreur nommée ; nombre de threads du processus égal à celui que
`task.thread.list` annonce (aucun thread hors de l'ordonnanceur, hors build instrumenté).

**Tests de compilation qui doivent échouer** : remettre à l'ordonnanceur un nœud qui
emprunte une donnée locale (E0597) ; le conducteur qui touche le monde après l'avoir
déplacé dans un lot (E0382, essai `r1-essai`).

Exemple : `examples/p1-simulation` (partagé par les designs de P1) ; ce design y apporte
le démarrage de l'ordonnanceur, l'attache du conducteur, l'exécution des graphes d'étape et
`task.*`.

## 13. Écarts, risques, questions ouvertes

**Écarts au brief et aux designs reçus.**

- **Pas de portée** : le brief prévoit qu'« une tâche qui emprunte des données de l'ECS
  repose sur une bibliothèque qui garantit cette portée ». Ce design n'en prend pas (la
  seule qui conviendrait, `rayon-core`, prend des verrous et alloue) ; les nœuds
  parallèles atteignent le stockage par la possession partagée prise à leur construction et
  des emprunts contrôlés sans attente, les sections exclusives par des nœuds exclusifs
  (§3.8). Coût : deux opérations atomiques par bloc et par lot, et une barrière par section
  exclusive, mesurés ; gain : aucune règle du projet enfreinte, les accès non déclarés
  attrapés dans tous les builds.
- **Niveau (b) du contrat des arènes de `core.md` non offert** (conséquence directe) : le
  partage passe par `FrameBuffer`, `BlockOutput` ou `WorkerLocal`.
- **« Un worker par cœur physique » (T-CPU-4)** devient une règle sur les unités permises
  (§3.3) : la famille de frame a tous les cœurs rapides libres et au moins la moitié des
  unités, la famille de service le reste, au moins un. **« Affinité des threads
  critiques »** : impossible sous macOS ; remplacée par la classe, vérifiée par relecture,
  son effet mesuré.
- Le placement réel d'un thread critique n'est **pas garanti** (EX-6) : il est demandé,
  vérifié, mesuré, jamais imposé.

**Risques, et comment ils se lèvent.**

- `gdt-cpus` est jeune : si elle déçoit, le remplaçant est une crate-frontière de quelques
  appels, dossier DEC-083 à faire alors ; rien d'autre ne bouge (tout est dans
  `t3dd_topology`).
- **Ce qui ne se mesure qu'ailleurs** (DEC-105, point 4) : la lecture des quotas et masques
  sous Linux, la capacité des niveaux sous Linux, les groupes de processeurs et les objets
  de travail sous Windows, les fils matériels, les machines à trois niveaux. Tout est
  conçu, joué par le test de la règle sur des topologies injectées, et **non mesuré** ; la
  CI compile les chemins Linux et Windows. **Windows au-delà de 64 processeurs** : la
  bibliothèque standard peut sous-compter ou sur-compter (documentation de
  `available_parallelism`), un objet de travail peut limiter le processeur sans que le
  moteur le lise : risque écrit, à reprendre avec une machine de ce type.
- Le coût des emprunts dépend de la taille des blocs de `ecs.md` (64 Kio proposés) ; si le
  budget de 1 % n'est pas tenu, les emprunts se prennent par groupe de blocs contigus.
- Le surcoût des barrières : quatre par pas dans la forme proposée ; si `bench/ordonnanceur`
  le trouve au-dessus de son budget, `frame.md` fusionne des sections exclusives voisines.
- Placement sous charge : les classes ne sont qu'une intention ; `prep-ordonnanceur` A le
  chiffre ; le découpage en lots (au moins quatre par participant) limite l'effet d'un
  worker lent.
- La file globale `ArrayQueue` cède le processeur sous forte dispute : mesuré (C3), repli
  écrit (§10).
- Une file sans verrou écrite chez nous peut cacher une erreur d'ordre mémoire : elle suit la
  forme prouvée de Lê et al., et ses tests passent sous un vérificateur de modèle. L'essai
  `r1-essai` a déjà trouvé une course d'ordre (décompter un nœud après avoir libéré ses
  suivants, alors que le nœud final réarme le graphe) : la règle « décompter, puis libérer »
  est écrite en §3.7 et a son test (§12).
- Un pas de fond qui ne rend pas la main dans son budget retarde le début d'une étape : il
  est nommé (`task.step_overran`), et le banc « fond » tranche le défaut (§3.13).
- Un thread qui occupe un cœur sans le déclarer (§3.19) fait déloger un worker de frame :
  la déclaration est un champ obligatoire de `DedicatedSpec` et de l'attache, sans défaut.

**Attendu de `core.md`, et ce que ce design lui répond** :

1. `WorkerArena`, `TaskScratch<'t>`, `end_stage`, `trim_requested_epoch` (§6.1, §6.4) : tels
   quels ; niveau (a) honoré, niveau (b) non offert (§3.16).
2. `CacheAligned<T>`, `BoundedQueue<T>` sur `u64` : tels quels.
3. `register_current_thread` du journal : appelée par chaque thread créé ou attaché.
4. La ligne de cache et la page lues une fois par `t3dd_alloc` et passées à
   `read_topology`.
5. `core.md` §3.8, « Lecture d'une clé du système » : aucune crate-frontière demandée ici.
6. `StartContext` donne l'accès à l'ordonnanceur pour les tâches propres du module ;
   `StopContext` ferme ses voies et retire ses minuteurs ; `StartOutput` porte ses nœuds
   (`ecs.md` les assemble en `GraphSpec`).
7. Le démarrage en parallèle des modules d'un même rang passe par `spawn_boxed` et
   l'attente coopérative de la façade (rôle `Participant`).
8. La façade crée le `Scheduler` à partir de `SchedulerConfig` et de `CpuTopology`, avant
   tout module, l'arrête en dernier, et lui transmet à la frontière les changements de
   réglages et de topologie (`Scheduler::apply`, §3.15).
9. DEC-105 touche aussi `core.md` : ce design lui fournit `CpuTopology` (unités permises,
   maximum) pour qu'il tire la taille des arènes par worker d'une règle et pas d'un nombre.

**Attendu de `commandes.md`, et ce que ce design lui répond** :

1. `BackgroundRunner` : **accepté** ; `JobRunner` l'implémente, avec `should_yield` et
   `JobStep::Continue` ; un travail écrit en pas peut aussi tourner sur les workers de frame
   entre deux étapes (§3.13).
2. Threads `t3dd-link-*` : **accepté** ; `spawn_dedicated` avec `class: Economy`, une pile
   réglée, `occupancy: Sleeping`.
3. Réveil de la boucle en pause : c'est la poignée de `frame.md` ; le conducteur ne dort
   jamais dans l'ordonnanceur.
4. `CommandSender` : ses arguments vont dans un `FrameBuffer` par participant
   (`WorkerLocal<FrameBuffer<…>>`, indexé par `TaskContext::participant()`) ; ce n'est pas
   une réduction, l'ordre se reprend par la clé d'ordre des commandes (rang du nœud, rang du
   bloc), donc §3.18 est respecté.
5. **`task.*` déclarées par `t3dd_tasks`** : proposé — `t3dd_tasks` dépend de
   `t3dd_command` et de ses macros, pour déclarer `task.*` et implémenter
   `BackgroundRunner` ; aucun cycle tant que `t3dd_command` ne dépend pas de `t3dd_tasks`,
   ce que son §14 confirme `[à accorder]`. Repli si `commandes.md` refuse : la façade
   déclare `task.*` à partir de `Scheduler::status`, comme pour la couche 0.
6. Les codes d'erreur du domaine `task` (§4) entrent dans la liste fermée.

**Attendu de `ecs.md` (§13, sept points), et ce que ce design lui répond** :

1. Systèmes en nœuds `'static`, rang de plage donné par le graphe, `&WorldCells` prêté par
   le contexte : **accepté sous une forme précisée** — chaque nœud de système tient sa
   possession partagée de `WorldCells` depuis sa construction (c'est la forme B de
   `ecs.md` §3.9, prise au nœud plutôt qu'à la boucle des workers : aucune tâche n'a à la
   copier, et la boucle n'a pas à connaître le monde) ; le contexte donne le rang du nœud
   et la plage de blocs (§3.7, §3.8) `[à accorder : `ecs.md` écrit « tenue par la boucle
   des workers »]`.
2. Graphe d'une phase construit depuis `SystemDecl`, `conflicts` du monde, ordre de
   déclaration à défaut, rangs comme versions : **accepté** (§3.7, `NodeRank`) ; le rang
   change avec la version du graphe, quand le graphe est recompilé.
3. `task.access_conflict` avec les deux noms ; aucun nœud ne tourne pendant l'application
   des changements différés : **accepté** ; l'application est encadrée par les barrières
   « plan d'application » et « entités et journal » (§3.8).
4. Plages stables, même worker pour la même plage, groupes de quatre cœurs :
   **refusé pour macOS** (sans épinglage, un worker n'est lié à aucun cache) ; les blocs,
   eux, sont stables ; `tasks.range_affinity = seeded` proposé et mesuré sous Linux et
   Windows (§3.7).
5. Portée sûre sans allocation : **non offerte en P1** ; la forme A de `ecs.md` reste
   fermée tant qu'aucune bibliothèque mesurée ne l'apporte.
6. Arène de tâche, systèmes `exclusive` hors des étapes parallèles : **accepté** ; un système
   `exclusive` devient un **nœud exclusif** du graphe (§3.7), qui reçoit `&mut World` par
   l'entrée.
7. Mode de test qui mélange l'ordre : **accepté**, `tasks.test.shuffle_seed` (§3.7).
8. `atomic_refcell` : **entrée par le lot L0 de ce design** (les deux crates en dépendent :
   `t3dd_tasks` pour `WorkerLocal`, `BlockOutput` et l'emprunt de l'entrée).
9. `[à accorder]` Le contrat de §3.18 (ce que `WorkerLocal` a le droit de porter) entre
   dans la documentation de `ecs.md` pour les systèmes qui réduisent.

**Attendu de `frame.md` (§13 et §3.5 à §3.7), et ce que ce design lui répond** :

1. **Lot possédé** : **accepté** dans la forme commune de §3.8 — le monde (et la file de
   commandes datées, l'emplacement de frame) part par `run_graph_owned`, revient aussitôt
   par le `CompletionPort` avec le `RunReport`, **même en cas de faute** ; les sections
   exclusives sont des nœuds exclusifs ; n pas se jouent par réarmement, sans repasser par
   le conducteur `[à accorder : la suite des barrières d'un pas, §3.8]`.
2. **Le conducteur n'est pas un worker** : accepté ; rôle `Conductor`, non compté par la règle.
3. **Sa classe** : `Critical`, posée et relue.
4. **Bilan d'une exécution** : `RunReport` ; « quelque chose a changé ? » et la plus proche
   échéance remontent par le nœud de bilan, qui a `&mut` sur l'entrée : plus besoin de
   `WorkerLocal` pour cela.
5. **Panique** : en développement, `RunOutcome::Failed { node, code }`, entrée rendue ; dans
   un build livré, abandon du processus.
6. **Qui possède quoi** : accepté (§3.7).
7. **Point de service** : accepté — à chaque frontière, le conducteur y dépose les tâches de
   service, installe un graphe recompilé, relit la topologie au rythme de §3.15, et
   transmet les changements à l'ordonnanceur.
8. **Bande de chaque étape** : proposé — `Urgent` pour ce qui est sur le chemin de l'entrée
   à l'image (la préparation de l'image en P2 et P3), `Frame` pour la simulation
   `[à accorder]`.
9. **`prewake`** : offert ; le conducteur l'appelle quand il connaît l'échéance du lot
   suivant `[à accorder : le délai, proposé égal à la rotation étalonnée]`.
10. **Plans des racines évalués chez le conducteur** : proposé, coût ≤ 20 ns par nœud
    (§5) ; s'il ne le veut pas, les racines partent à un worker, au prix d'un réveil par
    lot même quand rien n'a changé `[à accorder]`.
11. **La période d'image visée** sert de base aux budgets de lot et de pas de fond (§3.13,
    §3.20) : `frame.md` la donne à l'ordonnanceur à chaque changement `[à accorder]`.
12. **L'emplacement de frame** : lu par la préparation de l'image, il passe dans l'entrée ;
    ses lecteurs parallèles éventuels tiennent leurs cellules depuis leur construction,
    comme les systèmes (§3.8) `[à accorder]`.

**Attendu de `reglages.md` (§13), et ce que ce design lui répond** :

1. Tâches de fond pour lire, analyser, écrire les fichiers : **accepté** (`JobRunner`, en
   pas).
2. **Faits** : cœurs de chaque niveau, leurs caches, et maintenant unités permises, quota,
   état d'énergie : **fournis** par `CpuTopology` (§3.3) ; **ils changent en marche**
   (§3.15) : la façade les met à jour à la frontière `[à accorder : des faits qui changent,
   et ce que deviennent les défauts `from_fact` qui en dépendent]`.
3. Ses réglages déclarés par son mécanisme : **accepté** ; chaque réglage nomme une portée
   autre que « moteur » (§9).
4. **Dépendance** : proposé — `t3dd_tasks` dépend de `t3dd_settings` pour déclarer ses
   réglages par la dérivation (`SettingSetDecl`), et reçoit ses valeurs résolues par
   `SchedulerConfig` que la façade construit ; si `reglages.md` préfère que la couche 1 ne
   dépende pas de lui, la façade déclare l'ensemble `tasks.*` comme pour la couche 0
   `[à accorder]`.
5. Droit « auteur » pour `tasks.topology.override` (§3.21) `[à accorder]`.

**Questions pour le mainteneur** (recommandation en premier ; pour chacune, ce que le choix
change pour l'auteur d'un jeu) :

1. **Les cœurs que le moteur garde pour le travail de fond** (chargement, sauvegardes,
   travaux longs). (a) **recommandé** : sur une machine à cœurs rapides et lents, les cœurs
   lents font le travail de fond et les rapides font l'image ; sur une machine où tous les
   cœurs sont pareils, un seul est réservé au fond (un sur seize au-delà) ; et **quand aucune
   image n'est en calcul — un écran de chargement, par exemple — tous les cœurs chargent** ;
   (b) les cœurs lents aident aussi l'image dès le départ ; (c) toujours une part fixe de
   cœurs réservée au fond. *Pour l'auteur d'un jeu* : avec (a), l'image reste régulière et
   un chargement utilise toute la machine ; (b) peut donner quelques images par seconde de
   plus dans les scènes très chargées, au risque d'images moins régulières ; (c) charge plus
   vite pendant le jeu mais calcule l'image avec moins de cœurs.
2. **(À poser seulement si `prep-ordonnanceur` A le trouve meilleur) Une priorité fixe pour
   les workers de l'image.** (a) **recommandé** : garder la classe « interactive » du système,
   qu'il sait placer et économiser ; (b) passer à la priorité fixe, que le banc aurait
   trouvée plus rapide, en sachant qu'elle retire ces threads du système de classes pour
   toujours. *Pour l'auteur d'un jeu* : (b) peut donner des images un peu plus régulières
   sous forte charge, mais le système ne peut plus ménager la batterie ni la chaleur pour
   ces threads.
3. **Une bibliothèque jeune pour lire la machine et dire au système quels threads sont
   importants** (`gdt-cpus`, un an d'existence). (a) **recommandé** : la prendre, enfermée
   dans une seule crate, remplaçable par quelques lignes à nous si elle déçoit ; elle nous
   donne aussi la lecture des machines Linux et Windows ; (b) écrire tout de suite ces
   lignes nous-mêmes, dans une crate-frontière (du code que le compilateur ne vérifie pas,
   alors qu'une solution vérifiée existe : DEC-083 le déconseille). *Pour l'auteur d'un
   jeu* : rien ne change dans ce qu'il écrit ni dans ce que son jeu fait.
4. **La part de la machine que le jeu prend pour calculer l'image.** (a) **recommandé** : par
   défaut, tous les cœurs rapides qui ne sont pas déjà pris, et au moins la moitié de la
   machine, sur quelque machine que ce soit (sur un ordinateur comme celui du mainteneur :
   8 cœurs pour l'image et 4 pour le fond ; sur un PC de 16 cœurs égaux : 15 et 1) ;
   (b) laisser systématiquement un cœur rapide libre pour le reste de l'ordinateur (l'éditeur
   à côté, un navigateur). *Pour l'auteur d'un jeu* : (a) donne toute la puissance au jeu ;
   (b) garde la machine plus réactive pour ce qui tourne à côté, au prix d'environ un
   huitième de calcul en moins sur un ordinateur comme celui du mainteneur. C'est un réglage
   dans les deux cas, et le joueur peut le changer : la question porte sur le défaut.

**Ce qui n'a pas pu être vérifié.**

- L'effet réel des classes sur le placement, sous charge et à vide ; le coût d'un réveil ;
  la cession du processeur par `ArrayQueue` sous dispute : `prep-ordonnanceur` A, B, C.
- Les temps des essais : machine chargée (charge moyenne 13 à 38), placement non réglé ;
  ce ne sont pas des mesures. Ce qu'ils établissent : la compilation, les refus, les fautes
  nommées, l'absence d'allocation, le retour de l'entrée.
- La règle de §3.3 n'est jouée que sur des topologies injectées : aucune machine à un cœur,
  à trois niveaux, à fils matériels, ni de 64 ou 128 cœurs n'a été essayée ; la lecture des
  quotas et masques (Linux), des capacités (Linux) et des groupes (Windows) est lue dans le
  source de `gdt-cpus` et la documentation de la bibliothèque standard, pas exécutée.
- La relecture de classe après passage à la priorité fixe n'a pas été essayée.
- S'abonner aux notifications de mode d'énergie et d'état thermique de macOS : aucune
  interface sûre trouvée ; la relecture au point de service la remplace (§3.15).
- Le guide d'optimisation CPU d'Apple pour Apple Silicon : accès réservé, non lu.
- L'effet du mode jeu de macOS : seulement des observations tierces (P7).
- `loom` : version et licence non contrôlées (lot L2).
- Le mode basse consommation n'a pas été basculé : son effet sur les cœurs disponibles est
  non établi (`prep-ordonnanceur` E, avec l'accord du mainteneur).

## 14. Découpage en lots

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L0 dépendances | les versions de §10 dans `[workspace.dependencies]` (section « Scheduler »), `atomic_refcell` comprise (`ecs.md` s'en sert aussi) ; les manifestes des deux crates (dépendances déclarées pour tous les lots) | la section « Scheduler » de `[workspace.dependencies]` du `Cargo.toml` racine ; `crates/t3dd_topology/Cargo.toml` ; `crates/t3dd_tasks/Cargo.toml` | design validé ; L0 de `core.md` ; fait par l'agent qui conduit le chantier ou un implémenteur | `tools/check.sh` passe ; `cargo deny` passe |
| L1 topologie | `read_topology` (unités permises, quota, masque, capacités, maximum), `from_description`, `plan_workers`, `read_energy_state`, `ThreadClass`, `apply_class_to_current_thread`, `current_thread_class` ; macOS mesuré, Linux et Windows compilés | `crates/t3dd_topology/src/**` | L0 ; L1 de `core.md` (`t3dd_base`) ; réponses de `prep-ordonnanceur` A et E | test de la règle sur la table de §3.3 et sur topologies tirées au hasard ; « classe relue » ; relevé de la machine identique à §3.3 |
| L2 noyau d'exécution | file fixe, files globales, masques, participants, ordre de prise, vol, sommeil et réveil, étalonnage de la rotation, gardien du temps, tâches à charge fixe et en boîte, threads attachés et dédiés (occupation déclarée), arène de tâche, `WorkerLocal`, compteurs, familles qui suivent la topologie (§3.15), budgets de lot et de pas ; `lib.rs` déclare tous les modules de la crate, et crée vides les fichiers des lots L3 à L5, qui leur appartiennent ensuite | `crates/t3dd_tasks/src/lib.rs`, `src/queue/**`, `src/participant/**`, `src/sleep.rs`, `src/threads.rs`, `src/fixed.rs`, `src/local.rs`, `src/counters.rs` | L0, L1 ; L3, L4, L5 de `core.md` (`t3dd_alloc`, `t3dd_collections`, `t3dd_journal`) ; réponses de `prep-ordonnanceur` B et C | file fixe : chaque tâche exécutée une fois sous 8 voleurs, essais sous vérificateur de modèle ; aucun réveil perdu ; 0 allocation en régime établi |
| L3 graphe | compilation (barrières, rangs), arêtes depuis les accès, réduction, tableaux plats, plages coupées à la demande, nœuds exclusifs, entrée possédée et port de fin, réarmement des pas, plan, imbrication, jalons, `run_graph_after`, table qui grandit, installation à la frontière, attente coopérative, `BlockOutput`, ordre mélangé | `crates/t3dd_tasks/src/graph/**`, `src/wait.rs`, `src/output.rs` | L2 | tests du graphe, des nœuds exclusifs, du réarmement et « mêmes résultats » de §12 ; tests de compilation qui doivent échouer (E0597, E0382) ; suite jouée à 1, 2, 3, 64 et 256 participants |
| L4 voies, minuteurs, travaux de fond | voies (séquenceur, limiteur, prérequis), minuteurs, tâches de service, `JobRunner`, tâches bloquantes plafonnées | `crates/t3dd_tasks/src/lane.rs`, `src/timer.rs`, `src/job.rs` | L2 ; L1 de `commandes.md` (`BackgroundRunner`) | tests de voies, de minuteurs (0 réveil sans minuteur), de travaux annulés |
| L5 commandes, diagnostics, sonde | commandes `task.*`, sujets, codes d'erreur, durée par nœud, zones de profilage, feature `allocation-probe` | `crates/t3dd_tasks/src/commands.rs`, `src/diagnostics.rs`, `src/probe.rs` | L3, L4 ; L1 et L2 de `commandes.md` ; mécanisme de `reglages.md` | commandes présentes dans la parité ; sonde : une allocation volontaire dans une tâche est nommée |
| L6 banc annoncé | `bench/ordonnanceur` : fiche, commande, résultats, dans le harnais de `prep-ordonnanceur` D | `bench/ordonnanceur/**` | L5 ; `bench/prep-ordonnanceur` mesuré ; un agent de mesures | budgets de §5 mesurés et publiés ; barre de D comparée |

L1 part dès L0 ; L2 attend L1 et les crates de mémoire de `core.md` ; L3 et L4 partent en
parallèle après L2 (aucun fichier commun) ; L5 attend L3 et L4 ; L6 attend L5. Le
`Cargo.toml` racine et `Cargo.lock` ne sont touchés que par L0, puis raccordés à chaque
fusion par l'agent qui conduit le chantier (DEC-082). L'intégration dans la façade
(création du `Scheduler`, attache du conducteur) appartient au lot de la façade de `core.md`
(L7) ; l'exécution des étapes appartient aux lots de `frame.md`.

## 15. Amendements

Aucun : le design n'est pas validé.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
