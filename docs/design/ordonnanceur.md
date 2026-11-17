# Design — L'ordonnanceur : topologie, classes de threads, workers, graphe de frame

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Date** | 2026-11-17 (première passe ; les choix marqués `[à mesurer : …]` attendent le banc préparatoire `prep-ordonnanceur` ou le banc annoncé `bench/ordonnanceur`) |
| **Specs d'entrée** | `docs/specs/core-taches-threads.md` (dont 6.9, topologie et classes de macOS, relue sur la machine) ; à connaître : `core-boucle-de-frame.md` (graphe d'une frame, pipelining), `core-memoire-conteneurs.md` (arènes de tâche) |
| **Crates concernées** | `t3dd_topology` (couche 0), `t3dd_tasks` (couche 1) |
| **Designs dont celui-ci dépend** | `docs/design/core.md` (BROUILLON, seconde passe : contrat des arènes de tâche §6.1, tâches de service, point de service, sonde d'allocation par tâche) ; `docs/design/commandes.md` (BROUILLON, seconde passe : thread dédié du point d'entrée, travaux de fond, réveil) ; écrits en même temps : `ecs.md` (pas encore disponible), `frame.md` et `reglages.md` (premiers brouillons, committés le 2026-11-17 pendant la rédaction de celui-ci : leurs attentes envers ce design ont été lues et reçoivent leur réponse en §13) |

Sources de ce design, lues le 2026-11-17 : la spec ci-dessus ; `docs/plan/P1-coeur.md` en
entier ; les décisions DEC-083, DEC-086, DEC-091 à DEC-103 ; `core.md` et `commandes.md` ;
le source des bibliothèques candidates aux versions citées en §10 (registre de Cargo) ; le
source de la bibliothèque standard de la toolchain 1.99.1 (commit `58cf8f9c35`) pour le
sommeil des threads et l'attente active ; la documentation d'Apple et les autres sources
citées en §8 et §10. Deux projets d'essai compilés hors du dépôt (toolchain 1.99.1,
édition 2024, `unsafe_code = "forbid"`) étayent les choix : l'un fait tourner un graphe de
frame complet sur des workers à nous (§3.8), l'autre pose et relit la classe d'un thread
par des bibliothèques à interface sûre (§3.4). Rien ici ne vient du source d'Unreal : les
constats sur Unreal sont ceux de la spec.

## 1. Objectifs et non-objectifs

Ce design donne au moteur **un seul ordonnanceur** pour tout le travail CPU :

- **la topologie** de la machine, lue par niveau de cœurs (performance, efficacité), avec
  les caches de chaque niveau, et lisible par commande (`t3dd_topology`) ;
- **les classes de threads** : chaque rôle de thread demande au système une classe de
  qualité de service, jamais une priorité POSIX, et le moteur **relit** ce que le système
  a pris (`t3dd_topology`) ;
- **les workers**, en deux familles réglées sur les deux niveaux de cœurs : la famille de
  frame sur les cœurs performance, la famille de service sur les cœurs efficacité ; leurs
  files à capacité fixe, le vol de travail, le sommeil sans interrogation périodique
  (`t3dd_tasks`) ;
- **le graphe de frame** : les systèmes d'une étape compilés une fois en tableaux plats,
  exécutés chaque frame sans une seule allocation, chaque tâche réduite à une référence de
  64 bits ;
- **les autres formes de travail**, dans le même ordonnanceur et avec des priorités
  comparables : tâches à charge fixe, voies ordonnées (séquenceur et limiteur en un seul
  mécanisme), jalons, minuteurs et tâches de service, travaux de fond des commandes,
  threads attachés (le thread principal, le conducteur de `frame.md`) et threads dédiés (le point
  d'entrée de `commandes.md`).

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Quels systèmes composent une frame, leurs accès aux composants, la détection de changement | `ecs.md` ; ce design reçoit des nœuds, leurs ensembles d'accès et leur plan de travail (§3.7) |
| L'ordre des étapes d'une frame, le pas fixe, la profondeur du pipelining, le rythme | `frame.md` ; ce design exécute les étapes qu'on lui soumet et dit quand elles finissent |
| Entrées-sorties asynchrones (fichiers, Metal IO) | P4, `io-et-streaming.md` ; en P1, une tâche bloquante est déclarée et ne tourne que sur la famille de service (§3.13) |
| Le thread audio temps réel (politique de contrainte de temps, groupe de travail du système) | P6b, `audio.md` : il demandera alors les appels qui manquent ici (§10, « Frontières non Rust ») |
| La boucle d'événements du thread principal, le thread de soumission au GPU | P2, `presentation.md` et `gpu.md` : ils s'attachent à l'ordonnanceur (§3.11) |
| Le mode jeu de macOS (clé du paquet de l'application) | P7, `application-native.md` (§8, état de l'art) |
| Le panneau de l'éditeur qui montre les workers | P3c au plus tôt ; il n'appellera que les commandes du §9 |

**En quoi ce système fait mieux qu'Unreal.** L'ordonnanceur ne touche pas à l'image :
C-11 est sans objet. Il touche directement au temps de frame CPU (C-10, banc `cmp-1` à
partir de P3) : sur la machine de référence, Unreal plafonne un jeu à quatre workers sans
distinguer les cœurs (TSK-F7, TSK-F6) ; ce design en donne huit sur les cœurs performance
et quatre de plus pour le service. En P1, le gain se montre par les critères suivants.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Aucune allocation par tâche** : une tâche du graphe est une référence de 64 bits, les files ont une capacité fixe, les tâches à charge fixe viennent d'une réserve allouée au démarrage | `TSK-F1`, `TSK-F2`, `TSK-F19` : un objet alloué par tâche, des listes de suivants sous verrou, un pool de liens jamais rendu | C-2 (test bloquant, sonde par tâche) ; banc annoncé `bench/ordonnanceur`, partie « allocations » : 0 sur 10 000 frames. L'essai compilé le montre déjà : 0 allocation sur 1 000 frames de trois systèmes à 256 lots, à 1, 2, 4 et 8 participants (§3.8) |
| **Le nombre de workers suit le matériel**, sans plafond ; deux familles réglées sur les deux niveaux de cœurs, chacune avec sa classe, **relue** auprès du système | `TSK-F6`, `TSK-F7` : quatre workers pour un jeu sous macOS, aucune classe, aucune lecture des niveaux ; `CL-15` : une demande de priorité sans effet, en silence | C-4 (≥ 80 % d'efficacité à 8 participants, `bench/ecs-scaling`) ; test « classe relue » sur chaque thread (§12) ; `task.thread.list` |
| **Un seul monde de files, la priorité avant la localité** : toutes les files (workers, threads attachés, file globale) rangent les mêmes bandes de priorité ; un participant prend toujours la bande la plus haute qui a du travail, où qu'il soit | `TSK-F3`, `TSK-F8` : threads nommés hors ordonnanceur, localité avant priorité, priorités non comparées pendant le vol | test « urgence d'abord » ; `bench/ordonnanceur`, partie « inversion » : retard d'une tâche urgente sous charge borné par la durée d'un lot |
| **Chercher du travail ne coûte rien quand il n'y en a pas, et un worker qui n'a rien à faire dort** : une lecture par bande pour savoir qu'aucune file n'a rien ; attente active bornée en temps, réglée sur le coût mesuré d'un réveil ; aucun réveil périodique | `TSK-F8` (recherche linéaire), `TSK-F11` (53 rotations en cycles), `TSK-F16` (sondage déclaré à 1 ms, valeur déclarée ≠ valeur effective) | `bench/ordonnanceur`, parties « recherche vide » et « repos » : 0 réveil par seconde sans minuteur armé ; C-5 (scène immobile : un graphe dont aucun système n'a de travail finit chez celui qui le soumet, sans réveiller un worker) |
| **4 Kio de files par worker** au lieu d'environ 1,25 Mio | `TSK-F17` | relevé de `task.worker.list` (mémoire des files par participant) |

## 2. Exigences reprises des specs

### `core-taches-threads.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` un seul ordonnanceur, aucune seconde file aux priorités non comparables | §3.6 : quatre bandes de priorité communes à toutes les files ; les threads attachés (thread principal, conducteur de frame) ont une boîte de réception rangée par les mêmes bandes (§3.11) ; aucun thread n'a de boucle de files à lui |
| `EX-2` dépendances sans bloquer un worker : prérequis, imbrication, séquenceur, jalon manuel | prérequis : arêtes du graphe et départ d'une exécution après une autre (§3.7) ; imbrication : une tâche ajoute des enfants comptés dans son nœud, qui ne finit qu'après eux (§3.7) ; séquenceur : voie à une place (§3.14) ; jalon : nœud que l'on termine de l'extérieur (§3.7) |
| `EX-3` attendre fait du travail utile ; toute attente bloquante visible ; nombre de workers maîtrisé | attente coopérative : celui qui attend exécute des tâches (§3.10) ; aucune attente dans une tâche ; aucune compensation par threads de réserve ; les attentes bloquantes (threads extérieurs, tâches déclarées bloquantes) sont comptées et lisibles (`task.status`) |
| `EX-4` zéro allocation par tâche sur le chemin chaud | §3.5, §6 ; C-2 et sonde par tâche (§12) |
| `EX-5` nombre de workers suivant le matériel, sans plafond ; classes de cœurs distinguées | §3.3, §3.4 : famille de frame = cœurs performance moins les threads attachés qui participent (aucun par défaut : le conducteur de `frame.md` ne participe pas) ; famille de service = cœurs efficacité ; machine homogène : une seule famille de frame et un worker de service |
| `EX-6` classes par rôle et par plateforme ; un thread critique n'est pas relégué sans décision explicite | §3.4 : table rôle → classe, chaque classe est un réglage ; jamais de priorité POSIX. Limite écrite : sans épinglage, le système peut placer un thread critique sur un cœur efficacité sous forte charge ; le moteur demande, vérifie que la demande est prise, mesure le placement (`prep-ordonnanceur` A) ; il ne peut pas l'interdire |
| `EX-7` boucle parallèle : l'appelant participe, granularité adaptative, pas d'allocation par worker, interruption du travail de fond | un thread attaché de rôle `Participant` exécute des tâches de l'exécution qu'il attend (§3.10) ; le conducteur de `frame.md`, lui, ne participe pas : il dort jusqu'à la fin de l'étape, choix de `frame.md` ; lots calculés à chaque exécution depuis le plan du nœud (§3.7) ; aucune donnée par worker allouée ; un travail de fond découpé en pas cède sa place quand une bande plus haute attend (§3.13) |
| `EX-8` traçage et statistiques sans coût quand personne n'écoute | zones de profilage compilées seulement dans un build instrumenté ; durée par nœud coupée par défaut dans un jeu livré ; compteurs de base sur des lignes privées, sans opération atomique de lecture-modification-écriture, mesurés et coupables (§3.17) |
| `EX-9` attente d'une tâche par son propre thread = erreur identifiable | `task.wait_inside_task` et `task.wait_on_worker` (§3.10), rendus tout de suite, jamais une attente |
| `EX-10` tout réglage lisible et modifiable par commande | §9, réglages `tasks.*`, par `setting.get` et `setting.set` (`reglages.md`) |
| `EX-11` test de passage à l'échelle, machine hétérogène comprise | `bench/ecs-scaling` (C-4) et `bench/ordonnanceur` à 1, 2, 4, 8 participants de frame, puis 8 + 4 de service (§12) |
| `EX-12` aucun plafond propre à une plateforme sans mesure ; valeur et règle lisibles | aucun plafond ; `task.topology.get` rend la règle et les nombres calculés (§9) |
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
| `Q-4` répartir les cœurs performance et efficacité entre familles ; comment le dire au système | Famille de frame ↔ cœurs performance, classe `Critical` (interactive pour l'utilisateur) ; famille de service ↔ cœurs efficacité, classe `Economy` (utilitaire). On l'exprime par la classe seule, la seule voie documentée (spec 6.9) ; l'étiquette d'affinité n'est pas utilisée (§10). Ce que le système en fait réellement : `[à mesurer : banc préparatoire prep-ordonnanceur, partie A]` |
| `Q-5` réveil le moins coûteux depuis le thread qui lance, sans laisser un cœur inactif | Réveiller un seul worker, et seulement si personne ne cherche déjà ; celui qui trouve du travail réveille le suivant (§3.9). Le conducteur peut **réveiller d'avance** les workers juste avant le début d'une frame, quand `frame.md` sait quand elle commence. Politique « en chaîne » ou « d'un coup » : `[à mesurer : prep-ordonnanceur, partie B]` |
| `Q-6` héritage ou élévation de priorité | Aucun mécanisme : l'inversion est évitée par construction. Aucune tâche n'attend une autre (les dépendances sont des arêtes) ; aucun verrou ; un nœud de frame ne peut pas dépendre d'un travail de fond (refusé à la compilation du graphe) ; une tâche urgente est prise au prochain lot fini par n'importe quel participant : son retard est borné par la durée d'un lot (`bench/ordonnanceur`, partie « inversion »). C'est aussi ce que demande Apple : ne pas faire dépendre un travail de haute classe d'un travail de basse classe (§8) |
| `Q-7` un pool séparé pour l'I/O et le travail bloquant ? | Non en P1 : la famille de service exécute les tâches déclarées bloquantes, plafonnées par `tasks.service.max_blocking` ; elles sont refusées dans les bandes de frame. Les entrées-sorties sans thread bloqué viennent avec P4 |
| `Q-8` lier tâches et graphe de systèmes sans recréer des tâches individuelles | Le graphe est compilé une fois quand ses nœuds changent (§3.7) : tableaux plats des prédécesseurs et des suivants, compteurs remis à leur valeur par chaque nœud quand il finit ; chaque frame ne fait que poser les racines |
| `Q-9` primitives pour les données de jeu | Aucun verrou. `WorkerLocal<T>` (une valeur par participant, sans opération atomique partagée, réduite par un nœud suivant), le tampon de frame et l'arène de tâche de `core.md`, les emprunts vérifiés à l'exécution de l'ECS (§3.8), des compteurs atomiques alignés (`CacheAligned`) |
| `Q-10` taille de file locale ; borne mémoire par worker | 256 emplacements de 8 octets par bande servie (2 bandes par famille) : 4 Kio par participant. Le découpage en lots borne le nombre de tâches posées d'un coup (§3.7) ; au-delà, la file globale ; réglages bornés (§9) |
| `Q-11` attente avant sommeil en temps ? coupée sur les cœurs efficacité ? | En temps, oui : la rotation est bornée par une durée lue à l'horloge monotone, réglée par famille ; défaut proposé : la médiane du coût d'un réveil pour la frame, **aucune** rotation pour le service `[à mesurer : prep-ordonnanceur, partie B]` |
| `Q-12` attribution des rôles aux niveaux de cœurs | Par niveau seulement (clés documentées `hw.perflevel*`) ; le moteur ne s'appuie sur **aucun** numéro de cœur, ni sur la numérotation du firmware : sans épinglage, un thread peut changer de cœur à tout instant, donc un numéro ne dirait rien d'utile (§3.3) |
| `Q-13` un séquenceur distinct, ou une propriété des tâches ordinaires ? | Une voie (§3.14) : une file ordonnée et un nombre maximal de tâches simultanées ; séquenceur = voie à une place, limiteur = voie à n places. Ses éléments sont des tâches à charge fixe ordinaires : aucune planification complète par maillon (`TSK-F20`) |
| `Q-14` une classe ou une priorité POSIX par rôle ; vérifier au démarrage | La classe, toujours, posée par le thread sur lui-même dès sa création, avant toute autre chose ; aucun code du moteur ne pose une priorité POSIX (l'outil qui le ferait, la politique à tourniquet, est un réglage de classe à part, refusé par défaut : §3.4). Vérification : relecture immédiate (§3.4) |

### Ce que le brief de P1 et les deux premiers designs demandent en plus

| Demande | Réponse |
|---------|---------|
| Contrat de l'arène de tâche, `core.md` §6.1 | **Honoré au niveau (a)**, tel que l'essai A de `core.md` le prouve : la boucle de chaque participant possède son `WorkerArena` et prête un `TaskScratch<'t>` à chaque tâche, une lecture atomique du numéro d'étape par tâche (§3.16). **Niveau (b) non offert** : ce design n'a pas de portée (§3.8) ; ce qui passe d'une tâche à une autre va dans un `FrameBuffer` ou dans un `WorkerLocal` |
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

### 3.3 La topologie

`CpuTopology` est une valeur lue au démarrage par `read_topology()`, relisible par
commande, jamais lue dans une frame.

| Ce qui est lu | Sous macOS (mesurable) | Sous Linux et Windows (spécifié seulement) |
|---------------|------------------------|--------------------------------------------|
| niveaux de cœurs, du plus rapide au plus lent | `hw.nperflevels`, `hw.perflevelN.name` (par `gdt-cpus`, qui lit les mêmes clés) | `gdt-cpus` : capacités des cœurs (Linux), classe d'efficacité (Windows) |
| cœurs par niveau : disponibles dans le mode d'énergie courant, et maximum | `hw.perflevelN.logicalcpu` et `…_max` (par `sysctl`, déjà une dépendance de `t3dd_alloc`) | `gdt-cpus` |
| caches par niveau : L1 données, L2, cœurs par L2 | `hw.perflevelN.l1dcachesize`, `l2cachesize`, `cpusperl2` — **jamais** les clés non qualifiées, qui donnent les valeurs du niveau efficacité (spec 6.9) | `gdt-cpus` (domaines L2 et L3) |
| ligne de cache, page | `hw.cachelinesize`, `hw.pagesize` (`core.md` §6.3 les lit aussi : une seule lecture, par `t3dd_alloc`, dont la valeur est passée ici) | idem |
| mode basse consommation, état thermique | `NSProcessInfo` (`isLowPowerModeEnabled`, `thermalState`), par `objc2-foundation`, interface sûre | non lu en P1 |

Relevé sur la machine le 2026-11-17 par le projet d'essai : 2 niveaux ; « Performance »,
8 cœurs, 4 par L2 de 16 Mio ; « Efficiency », 4 cœurs, 4 par L2 de 4 Mio ; ligne de 128
octets ; page de 16 384 octets ; mode basse consommation coupé ; état thermique nominal ;
`gdt-cpus` rend 12 cœurs dont 8 performance et 4 efficacité.

**La règle des nombres de workers**, lisible par `task.topology.get` :

| Machine | Famille de frame (`tasks.frame_workers = auto`) | Famille de service (`tasks.service_workers = auto`) |
|---------|-----------------------------------------------|-----------------------------------------------------|
| deux niveaux ou plus | cœurs disponibles du niveau 0 − threads attachés qui participent (aucun par défaut : le conducteur de `frame.md` ne participe pas) | cœurs disponibles des niveaux ≥ 1, au plus `tasks.service_workers_max` |
| un seul niveau | cœurs physiques − threads attachés qui participent − 1 | 1 |
| référence (M2 Max) | **8 workers** (le conducteur dort à côté, il ne calcule pas) | **4** |

Aucun plafond propre à une plateforme (`TSK-F7`, EX-12). Le moteur ne s'appuie sur
**aucun numéro de cœur** : macOS n'expose aucun épinglage (spec 6.9), donc ni le vol par
groupe de cache ni un placement par cœur n'ont de sens sous macOS. Sous Linux et Windows,
où l'on peut épingler, le vol par groupe de cache est conçu (§3.6), non mesuré.

**Quand le mode d'énergie change.** Le nombre de cœurs « disponibles » peut baisser
(spec 6.9, point 4, non établi). En P1, le moteur le relit à la commande et, si le banc
le justifie, à intervalle (`tasks.topology.reread_interval_ms`, coupé par défaut
`[à mesurer : prep-ordonnanceur, partie E]`) ; un changement est journalisé et émet
`task.topology.changed`. Adapter le nombre de workers à cet événement est un amendement
conditionné par la même mesure.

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
| worker de service | `Economy` | la documentation d'Apple : utilitaire = équilibre entre réactivité, vitesse et énergie ; des observations tierces disent que le système l'oriente vers les cœurs efficacité `[à mesurer : prep-ordonnanceur, partie A]` |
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
de lot. Une `TaskRef` tient dans un `AtomicU64` : c'est ce qui permet des files sans
verrou écrites en Rust sûr (§3.6).

### 3.6 Bandes de priorité, files, ordre de prise, vol

**Quatre bandes**, les mêmes pour toutes les files du moteur :

| Bande | Contenu | Servie par |
|-------|---------|------------|
| `Urgent` | ce qui est sur le chemin de la latence d'entrée à l'image (étapes que `frame.md` marque urgentes) | famille de frame, threads attachés qui y participent |
| `Frame` | les autres nœuds des graphes de frame | famille de frame, threads attachés qui y participent |
| `Service` | tâches de service (journal, pression, vidage des caches, minuteurs) | famille de service |
| `Deferred` | travaux de fond (commandes, outils) | famille de service |

Qui aide qui, par réglage : la famille de service peut **voler** dans les bandes de frame
(`tasks.service_helps_frame`, défaut `never`) ; la famille de frame peut prendre du
travail de service ou de fond quand aucun graphe n'est en cours
(`tasks.frame_helps_service`, défaut `never`). Les deux défauts protègent la régularité
de la frame ; ils se tranchent par le banc annoncé `bench/ordonnanceur`, partie « aide »
(un cœur efficacité vaut environ un tiers d'un cœur performance d'après des observations
tierces : l'aider peut gagner des images par seconde et perdre de la régularité) `[à
mesurer : banc annoncé]`.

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

### 3.7 Le graphe de frame

**Ce qu'on lui donne.** Un `GraphSpec` : des nœuds dans un ordre de déclaration, chacun
avec un nom statique, le module qui le possède, sa bande, son affinité éventuelle (un
thread attaché), son **ensemble d'accès** (ressources lues, ressources écrites :
identifiants `ResourceId` que l'ECS attribue à ses composants et ressources) et des
contraintes « après » explicites, et l'objet qui fait le travail : un `FrameTask`
`'static` (§4). Qui construit le `GraphSpec` d'une étape : `[à accorder avec ecs.md et
frame.md]` ; proposition : `ecs.md` fournit les nœuds de systèmes et leurs accès, `frame.md`
les étapes et leur ordre, ce design la compilation et l'exécution.

**Compilation** (hors de la frame : une tâche de service, ou le démarrage ; elle
alloue) :

1. arêtes : deux nœuds sont en conflit si l'un écrit ce que l'autre lit ou écrit ; le
   premier déclaré passe avant ; plus les contraintes « après » ; un cycle est refusé
   avec les noms en cause (`task.graph_cycle`) ; un nœud de bande de frame qui dépend
   d'un nœud de bande de service ou de fond est refusé (`task.graph_band_inversion`) ;
2. réduction transitive des arêtes (moins de décréments à chaque frame) ;
3. tableaux plats : pour chaque nœud, son nombre de prédécesseurs et l'intervalle de ses
   suivants dans un tableau unique de `u32` ; un compteur atomique de prédécesseurs en
   attente et un compteur atomique de lots restants par nœud, alloués ici une fois.

Le même `GraphSpec` donne toujours le même graphe : l'ordre des conflits est l'ordre de
déclaration, jamais celui d'une table de hachage ni de l'horloge. Les résultats d'une
frame ne dépendent donc pas de l'ordre réel d'exécution, tant que chaque nœud respecte
ses accès déclarés — ce que §3.8 vérifie à chaque exécution.

**Exécution d'une frame** (`run_graph`, zéro allocation) :

1. le soumetteur remet le compteur de nœuds restants et pose les racines ;
2. un nœud prêt demande son **plan** (`FrameTask::plan`) : combien d'éléments à traiter
   cette fois (des morceaux de l'ECS, en général). **Zéro : le nœud est fini sur place**,
   sans tâche posée ni réveil (D16 : un système dont les entrées n'ont pas changé ne coûte
   que cet appel) ; sinon le nœud est découpé en lots de
   `max(tasks.min_items_per_batch, éléments ÷ (participants × tasks.batches_per_participant))`
   éléments ; le premier lot va dans l'emplacement de suite, les autres dans la file locale ;
3. un lot fini décrémente le compteur de lots de son nœud ; le dernier finit le nœud :
   il **remet lui-même ses deux compteurs** à leur valeur de départ pour la frame suivante
   (aucune remise à zéro du graphe entier), puis décrémente chaque suivant ; le premier
   suivant prêt va dans son emplacement de suite, les autres dans sa file locale ;
4. le dernier nœud fini prévient le soumetteur : il dépose l'entrée et le bilan dans son
   port de fin (exécution avec entrée possédée, ci-dessous), ou réveille celui qui attend,
   s'il dort (§3.10).

**Imbrication.** Pendant un lot, une tâche peut ajouter des enfants (tâches à charge fixe)
comptés dans son nœud : le nœud ne finit qu'après eux, sans que personne n'attende
(INV-2 de la spec).

**Jalons.** Un nœud déclaré « jalon » n'a pas de travail : il finit quand quelqu'un
appelle `signal_milestone`, de n'importe quel thread (une fin de chargement, par exemple).
Ses suivants partent alors, sans qu'aucun worker n'ait attendu.

**Plusieurs exécutions en même temps.** Chaque graphe a son emplacement et ses compteurs ;
deux graphes différents peuvent tourner ensemble (simulation N+1 et préparation du rendu
N, D3), chacun dans sa bande. Un même graphe ne tourne qu'une fois à la fois
(`task.graph_busy` sinon). Une exécution peut être **armée pour partir à la fin d'une
autre** (`run_graph_after`) : la fin de la première pose les racines de la seconde, sans
attente.

**Exécution avec une entrée possédée** (le « lot possédé » de `frame.md` §3.6).
`run_graph_owned(slot, band, input, port)` : l'entrée (`Box<dyn RunInput>` : le monde d'une
piste et son emplacement de frame, par exemple) est **déplacée** dans l'emplacement de
l'exécution — déplacer une boîte ne copie qu'un pointeur, rien n'est alloué — et revient
à celui qui l'a soumise par son port de fin (`CompletionPort`, que `frame.md` implémente
par sa file sans verrou), avec le bilan de l'exécution. Les tâches l'atteignent en lecture
partagée par `TaskContext::input()` ; ce qu'elles modifient, elles l'atteignent à travers
elle par les emprunts vérifiés de §3.8. Chaque participant prend l'emprunt partagé de
l'entrée **une fois par exécution**, à sa première tâche de celle-ci, et le rend avant de
dormir ou quand l'exécution finit : aucune opération atomique partagée par tâche. L'entrée
repart quand l'exécution est finie **et** que le dernier emprunt est rendu : c'est celui
qui rend le dernier qui la dépose dans le port. Le soumetteur évalue lui-même les plans des
racines, et ceux des suivants d'un nœud sans travail : une étape où rien n'a changé finit
chez lui sans réveiller un worker (§5) `[à accorder avec frame.md : ce coût est chez le
conducteur, de l'ordre de 20 ns par nœud]`. Dans un build de développement, un lot qui
panique est rattrapé : l'exécution finit en `Failed` avec le nom du nœud, et l'entrée
revient quand même ; dans un build livré, `panic = "abort"` (`07-conventions-rust.md`).

**Le bilan d'une exécution** (`RunReport`, de taille fixe, réutilisé : aucune allocation)
accompagne l'entrée : nœuds exécutés, nœuds sautés (plan nul) et leurs noms, lots, durée
par nœud si `tasks.node_timing`, défaillance éventuelle. Ce que les systèmes veulent faire
remonter (« quelque chose a changé ? », la plus proche échéance de réveil, demandées par
`frame.md`) passe par des `WorkerLocal` réduits par un nœud final que `ecs.md` déclare
`[à accorder avec ecs.md et frame.md]`.

**Changer le graphe à chaud** (module allumé ou éteint, système ajouté). Le nouveau graphe
est compilé hors de la frame, puis **installé à la frontière** par le conducteur : chaque
participant garde sa propre référence au graphe d'un emplacement et la renouvelle quand
le numéro de version de l'emplacement change (une lecture par tâche, sur une ligne lue
par tous et écrite seulement à l'installation : aucune dispute). L'ancien graphe est
rendu par une tâche de service quand plus personne ne le tient. Un module éteint n'a
donc plus aucun nœud (DEC-101).

### 3.8 Atteindre les données du monde sans portée : l'essai et la règle

C'est la décision qui commande le reste.

**Ce que Rust sûr permet et refuse** (essais compilés le 2026-11-17, `unsafe_code =
"forbid"`) :

| Essai | Résultat |
|-------|----------|
| Remettre à des workers persistants un nœud qui emprunte une donnée locale (`&'w`) du thread qui l'a créé | **refusé** (E0597) : un thread persistant ne reçoit que du `'static` ; c'est aussi l'essai A de `core.md` |
| Un graphe de frame de trois systèmes (intégrer, amortir, mesurer) sur 1 024 morceaux de 256 éléments, 256 lots par système, sur des workers à nous : files fixes de Chase et Lev sur `AtomicU64`, file globale `ArrayQueue<u64>`, compteurs remis par chaque nœud, sommeil par `park` et `unpark`, arène de tâche prêtée par la boucle ; les systèmes sont `'static` et atteignent chaque morceau par un emprunt vérifié à l'exécution (`atomic_refcell` 0.1.14) | **compile et tourne** ; **0 allocation sur 1 000 frames** à 1, 2, 4 et 8 participants, mesuré par `stats_alloc` pour tout le processus, une fois les arènes réservées à leur taille (sans réserve, l'arène d'un worker qui reçoit un jour plus de lots qu'avant demande un bloc de plus : c'est le réglage `memory.arena.initial_bytes` de `core.md`) |
| Deux emprunts du même morceau qui se recouvrent | **refusé à l'exécution**, sans attente : le second emprunt échoue, il n'attend pas |

Les temps de l'essai ne sont **pas des mesures** : la machine était chargée (charge moyenne
de 36 à 38, d'autres sessions compilaient) et le placement des threads n'était pas réglé.
Ils ne disent que l'ordre de grandeur (de l'ordre de 10 ns par nœud vide sur un seul
participant).

**La règle.** Une tâche de l'ordonnanceur est `'static`. Elle atteint les données de
l'ECS par des **emprunts vérifiés à l'exécution, qui n'attendent jamais** : la
granularité (morceau, colonne de morceau) est le choix de `ecs.md`, et le graphe garantit
que deux tâches qui tournent ensemble n'empruntent jamais la même donnée en conflit. Un
emprunt refusé n'arrive donc que si un système a mal déclaré ses accès : la tâche rend
l'erreur `task.access_conflict` avec les deux noms, au lieu de corrompre une donnée. C'est
la vérification des accès non déclarés que demande `core-boucle-de-frame.md` (EX-13 de
cette spec), présente dans tous les builds. `[à accorder avec ecs.md]`

**Ce que cela coûte, et ce que l'autre voie coûterait.** Un emprunt coûte une opération
atomique de lecture-modification-écriture à la prise et une au rendu, sur la ligne du
morceau (que seule la tâche de ce morceau touche) ; aucune n'est partagée par tous les
workers. Budget proposé : moins de 1 % du temps d'un système, avec des morceaux assez
gros (`ecs.md`) `[à mesurer : banc annoncé bench/ordonnanceur, partie « emprunts »]`.
L'autre voie — emprunter `&mut` le monde pour la durée d'une étape et prêter des morceaux
aux workers — exige une **portée** : soit celle d'une bibliothèque (`rayon-core`, écartée
en §10 pour des raisons qui ne sont pas de vitesse), soit une portée à nous, qui ne
s'écrit qu'avec `unsafe` (effacer une durée de vie et garantir la jointure). DEC-083 n'admet
pas ce `unsafe` : on peut faire autrement, et l'autre façon est mesurable.

**Conséquence pour `core.md` §6.1.** Le niveau (a) est honoré tel quel (§3.16). Le
niveau (b), le partage d'une arène entre les tâches d'une étape, n'existe pas : ce design
n'offre pas de portée. Ce qui passe d'une tâche à une autre va dans un `FrameBuffer`
(possédé par le producteur ou l'emplacement de frame) ou dans un `WorkerLocal<T>` (une
valeur par participant, réduite par un nœud suivant).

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
   d'instructions `isb sy`, lu dans le source de `core`). Défaut proposé : la médiane du
   coût d'un réveil pour la famille de frame (20 µs avant mesure), **0** pour la famille
   de service `[à mesurer : prep-ordonnanceur, partie B]`. C'est la règle classique qui
   borne le gâchis : on ne tourne pas plus longtemps que ce que coûterait de s'endormir et
   d'être réveillé. Apple déconseille l'attente active et le fait de céder le cœur (§8) :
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
| le **conducteur** de `frame.md` | il n'attend pas : la fin de l'étape arrive par son port de fin avec l'entrée possédée (§3.7) ; il dort dans son propre réveil | aucun |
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

**Thread attaché** (`attach_current_thread(role)`) : un thread que l'ordonnanceur n'a pas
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

### 3.13 Travaux de fond (`commandes.md` §3.7.1)

`JobRunner` implémente le `BackgroundRunner` de `commandes.md` : `spawn(JobTask)` dépose
une tâche en boîte dans la bande `Deferred` (la boîte est allouée par l'appel de la
commande, hors de la frame). Le travail reçoit un `TaskContext` qui donne :
`is_cancelled()` (le drapeau que `job.cancel` pose), `publish_progress(ratio, étape)`, et
`should_yield()`, vrai quand une bande plus haute attend sur sa famille. Un travail long se
découpe en pas et rend `JobStep::Continue` : il est reposé en fin de file de sa bande,
et laisse passer le service (EX-7, l'interruption du travail de fond, sans changer la
priorité d'un thread : `TSK-F10`). Une tâche bloquante y est permise (§3.10).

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

### 3.15 Changer le nombre de workers en marche

Les files et les emplacements des participants sont réservés au démarrage pour le
maximum (`tasks.max_participants`, défaut : cœurs logiques + threads attachés prévus + 4). Ajouter un
worker : une tâche de service crée le thread (`spawn` alloue sa pile : hors de la frame)
et l'inscrit ; il commence à voler. En retirer un : il est marqué « sur le départ », ne
prend plus rien, laisse voler ce qui reste dans ses files, et sort à son prochain repos.
Aucun redémarrage de l'ordonnanceur, aucune immobilisation des autres (`TSK-F18`). Prise
d'effet : « immédiat » au sens de `10-tout-reglable.md`.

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

## 4. API publique

Esquisses. Les seuls génériques publics sont `WorkerLocal<T>`, conteneur par nature (la
justification de `core.md` §4 vaut ici), et la petite méthode `with_mut` qui délègue.
Les frontières entre crates passent par des objets-traits (`FrameTask`) et des types
concrets.

```rust
// t3dd_topology
pub struct CpuTopology { /* levels, line_bytes, page_bytes, source of each value */ }
pub struct CoreLevel { pub rank: u8, pub label: LevelLabel, pub cores_available: u16, pub cores_max: u16,
                       pub cores_per_l2: u16, pub l1d_bytes: u32, pub l2_bytes: u64 }
pub fn read_topology(line_bytes: u32, page_bytes: u32) -> Result<CpuTopology, TopologyError>; // never in a frame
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
pub struct SchedulerConfig { /* resolved tasks.* settings, built by the façade (reglages.md) */ }
pub struct Scheduler; // owns the participants; created by the façade (core.md)
impl Scheduler {
    pub fn start(config: &SchedulerConfig, topology: &CpuTopology) -> Result<Scheduler, TaskError>;
    pub fn compile_graph(&self, spec: GraphSpec) -> Result<CompiledGraph, GraphError>;      // allocates: never in a frame
    pub fn install_graph(&self, slot: GraphSlot, graph: CompiledGraph) -> Result<(), TaskError>; // at the frame boundary
    pub fn attach_current_thread(&self, role: AttachedRole) -> Result<AttachedThread, TaskError>;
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
    /// frame.md's owned stage: the input is moved in (no allocation) and comes back through `port`.
    pub fn run_graph_owned(&mut self, slot: GraphSlot, band: Band, frame: FrameIndex,
                           input: Box<dyn RunInput>, port: &'static dyn CompletionPort) -> Result<RunTicket, TaskError>;
    pub fn run_graph(&mut self, slot: GraphSlot, band: Band, frame: FrameIndex) -> Result<RunTicket, TaskError>;
    pub fn run_graph_after(&mut self, slot: GraphSlot, band: Band, after: RunTicket) -> Result<RunTicket, TaskError>;
    pub fn wait(&mut self, ticket: RunTicket) -> Result<WaitReport, TaskError>; // cooperative for a Participant
    pub fn is_done(&self, ticket: RunTicket) -> bool;
    pub fn pump(&mut self, budget: NanoDuration) -> PumpReport;             // tasks bound to this thread
    pub fn prewake(&self, family: Family, count: u32);
}
pub trait FrameTask: Send + Sync + 'static {
    fn plan(&self, frame: &FramePlanInput) -> WorkPlan;                     // items this run; 0 = nothing to do
    fn run(&self, ctx: &TaskContext<'_>, items: core::ops::Range<u32>) -> Result<(), TaskFault>;
}
pub struct GraphSpec { pub nodes: Vec<NodeSpec> }
pub struct NodeSpec { pub name: &'static str, pub module: ModuleName, pub band: Band, pub affinity: Option<AttachedId>,
                      pub access: AccessSet, pub after: Vec<&'static str>, pub kind: NodeKind }
pub enum NodeKind { Work(Box<dyn FrameTask>), Milestone }
pub struct AccessSet { /* reads, writes: BitSet of ResourceId (ids given by the ECS) */ }
pub struct TaskContext<'t> { /* participant, band, frame, scratch, cancel flag for jobs */ }
impl<'t> TaskContext<'t> {
    pub fn scratch(&self) -> &TaskScratch<'t>;                              // core.md §6.1, level (a)
    pub fn participant(&self) -> ParticipantIndex;
    pub fn spawn_child(&self, kind: &'static TaskKind, payload: TaskPayload) -> Result<(), TaskError>; // counted in the node
    pub fn input(&self) -> Option<&dyn RunInput>;                          // shared, borrowed once per run per participant
    pub fn is_cancelled(&self) -> bool;
    pub fn should_yield(&self) -> bool;
    pub fn publish_progress(&self, ratio: f32, step: &'static str);
}
pub struct TaskKind { pub name: &'static str, pub run: fn(&TaskContext<'_>, TaskPayload) }
pub struct TaskPayload(pub [u64; 4]);
pub struct WorkerLocal<T> { /* one CacheAligned cell per participant */ }
impl<T: Send> WorkerLocal<T> {
    pub fn new(scheduler: &Scheduler, make: impl FnMut() -> T) -> Self;
    pub fn with_mut<R>(&self, ctx: &TaskContext<'_>, f: impl FnOnce(&mut T) -> R) -> R; // own cell: never contended
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T>;              // reduction, exclusive
}
pub struct RunTicket { /* slot + generation */ }
pub enum AttachedRole { Conductor, Main, Participant(&'static str) }
pub trait RunInput: Send + Sync + 'static { fn as_any(&self) -> &dyn core::any::Any; }
pub trait CompletionPort: Send + Sync { fn finish(&self, input: Box<dyn RunInput>, report: &RunReport, outcome: RunOutcome); }
pub struct RunReport { /* fixed size, reused: nodes run and skipped, batches, per-node times if enabled, fault */ }
pub enum RunOutcome { Done, Failed { node: &'static str } }
pub struct DedicatedSpec { pub name: &'static str, pub class: ThreadClass, pub stack_bytes: usize }
pub enum JobStep { Done, Continue }
```

Codes d'erreur (domaine `task`, liste fermée, `commandes.md` §3.5.3) : `task.pool_full`,
`task.inbox_full`, `task.lane_full`, `task.graph_busy`, `task.graph_cycle`,
`task.graph_band_inversion`, `task.unknown_graph`, `task.wait_inside_task`,
`task.wait_on_worker`, `task.access_conflict`, `task.blocking_in_frame_band`,
`task.class_refused`, `task.thread_spawn_failed`, `task.too_many_threads`,
`task.timer_table_full`, `task.stopping`.

## 5. Modèle d'exécution

**Les threads du moteur sur la machine de référence**, P1 (exemple sans fenêtre) :

| Thread | Combien | Classe | Ce qu'il fait | Au repos |
|--------|:---:|--------|---------------|----------|
| conducteur de frame (attaché, rôle `Conductor` ; en P1 le thread principal de l'exemple, `frame.md` §3.5) | 1 | `Critical` | soumet les exécutions des étapes, reçoit leur fin, passe le point de service ; n'exécute aucune tâche | dort dans son propre réveil (`frame.md`) |
| workers de frame | 8 | `Critical` | bandes `Urgent` et `Frame` | `park` sans échéance |
| workers de service | 4 | `Economy` | bandes `Service` et `Deferred`, minuteurs | `park` ; avec échéance pour le gardien du temps seulement si un minuteur est armé |
| point d'entrée `link` (dédiés) | 1 à 2 + connexions selon la forme retenue par `commandes.md` | `Economy` | sockets | attente du système |
| client du profileur | ses threads | — | build instrumenté seulement (DEC-093) | — |

En P2, le thread principal (boucle d'événements) s'attache en rôle `Main` ; si le
conducteur passe sur un thread à lui (ce que `frame.md` recommande), ce thread est créé
par `spawn_dedicated` puis s'attache en rôle `Conductor` `[à accorder avec frame.md]`.

**Place dans le pipelining (D3).** La simulation N+1 et la préparation du rendu N sont
deux graphes qui peuvent tourner **en même temps** sur les mêmes workers, chacun dans sa
bande ; `run_graph_after` enchaîne les étapes sans attente. Le GPU N−1 n'est pas du
travail CPU. Les points de synchronisation sont ceux que `frame.md` déclare (frontière de
commandes, point de service) : l'ordonnanceur n'en ajoute aucun.

**Ce que coûte chaque opération** (mécanisme ; les durées sont des budgets proposés,
confirmés par le banc annoncé `bench/ordonnanceur` après l'implémentation) :

| Opération | Ce qu'elle fait | Budget proposé |
|-----------|-----------------|----------------|
| lot pris dans l'emplacement de suite | aucune file ; une lecture atomique (numéro d'étape) ; à la fin, une décrémentation | ≤ 10 ns hors travail |
| poser puis reprendre dans sa file locale | poser : deux lectures, une écriture d'emplacement, une barrière de publication, une écriture ; reprendre : une écriture, une barrière, une lecture (une comparaison-échange seulement pour le dernier élément) | ≤ 15 ns la paire |
| fin d'un nœud | deux écritures (compteurs remis) ; une décrémentation par suivant ; une pour le graphe | ≤ 10 ns + 3 ns par suivant |
| nœud sans travail (plan = 0) | l'appel du plan, la fin du nœud ; ni file, ni réveil | ≤ 20 ns ; 1 000 systèmes immobiles ≤ 20 µs par frame chez le soumetteur, sans réveiller un worker |
| vol réussi | lectures du masque, barrière, lecture d'emplacement, une comparaison-échange | ≤ 100 ns |
| recherche dans une bande sans travail | une lecture par mot de masque + une lecture de longueur | ≤ 10 ns par bande, quel que soit le nombre de workers |
| réveil d'un worker (côté réveilleur) | barrière, lecture du compteur de chercheurs, lecture et comparaison-échange du masque, `unpark` (un appel au système si le thread dort) | ≤ 5 µs au p99 `[à mesurer : prep-ordonnanceur B]` |
| réveil jusqu'à ce que le worker tourne | sémaphore du système | ≤ 50 µs au p99 `[à mesurer : prep-ordonnanceur B]` |
| attente d'un thread `Participant` | coopérative ; au plus une rotation et un `park` par exécution | aucune si du travail reste |
| fin d'une étape pour le conducteur | l'entrée revient par son port (un dépôt dans une file sans verrou), puis son réveil | un `unpark` par étape au plus |
| emprunt d'un morceau (§3.8) | deux opérations atomiques sur la ligne du morceau | < 1 % du temps d'un système `[à mesurer : banc annoncé]` |
| participant au repos | rotation bornée, puis `park` | 0 CPU, 0 réveil par seconde sans minuteur |

## 6. Mémoire

| Donnée | Taille | Allocation | Durée |
|--------|--------|------------|-------|
| files locales | 256 × 8 octets par bande servie, 2 bandes : **4 Kio par participant**, plus deux lignes de 128 octets (sommet, base) par file | démarrage, pour `tasks.max_participants` | processus |
| files globales | 4 bandes × 1 024 emplacements (16 octets chacun dans `ArrayQueue`) : 64 Kio | démarrage | processus |
| boîtes de réception | 256 × 16 octets par bande servie et par thread attaché | à l'attache | jusqu'au détachement |
| masques (bandes, dormeurs, chercheurs) | un mot par tranche de 64 participants, chacun sur sa ligne | démarrage | processus |
| compteurs par participant | 2 lignes de 128 octets | démarrage | processus |
| réserve de tâches à charge fixe | `tasks.fixed_task_slots` (4 096) × 64 octets : 256 Kio | démarrage | processus |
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
| D1 | oui | Aucune donnée de jeu dans l'ordonnanceur ; une tâche est un indice, jamais un pointeur compté ; les tâches atteignent l'ECS par handles et emprunts vérifiés. Le graphe compilé et l'état partagé de l'ordonnanceur sont tenus par un compteur de références de la bibliothèque standard, qui ne change qu'à l'installation d'un graphe et au démarrage : ce ne sont pas des données de jeu (`07-conventions-rust.md`, « Données et mémoire »). | revue : aucun `Rc`/`Arc` dans une `TaskPayload` ni dans `TaskContext` ; test : le compte de références du graphe ne bouge pas pendant 1 000 frames |
| D2 | oui | Tout le design : workers à vol de travail, graphe par frame dont le parallélisme vient des accès déclarés, priorité commune, aucun thread nommé avec ses files. | C-4 (`bench/ecs-scaling`) ; `bench/ordonnanceur` ; test « urgence d'abord » |
| D3 | oui | Deux graphes (simulation N+1, préparation N) tournent ensemble ; `run_graph_after` enchaîne sans attente ; aucune synchronisation ajoutée. | test : deux exécutions concurrentes, aucune n'attend l'autre hors de ses arêtes ; revue de `frame.md` |
| D4 | oui | Tâches sans allocation, files fixes, réserve fixe ; arènes de tâche. | **C-2, test bloquant** ; sonde par tâche (§3.17) ; essai : 0 sur 1 000 frames |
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
| D15 | oui | Aucune attente bloquante dans une frame ; inversion de priorité bornée par la durée d'un lot ; réveil d'avance ; rotation réglée sur le coût mesuré d'un réveil ; aucune création de thread ni compilation de graphe dans une frame. | `bench/ordonnanceur` : retard d'une tâche urgente, temps de démarrage d'une étape après repos ; C-6 en P2 |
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
| `TSK-F7` plafond de 4 workers sous macOS | aucun plafond ; 8 et 4 ici (§3.3) | `task.topology.get` ; C-4 |
| `TSK-F8` vol linéaire et biaisé, localité avant priorité | masques par bande, départ au hasard, priorité d'abord (§3.6) | `bench/ordonnanceur`, « recherche vide » et « inversion » |
| `TSK-F9` pool à section critique unique | aucune section critique ; files sans verrou | revue |
| `TSK-F10` priorité de thread changée par tâche | jamais ; un travail de fond cède sa place par `should_yield` (§3.13) | revue : aucun appel de classe hors démarrage et repos |
| `TSK-F11` rotation fixe en cycles | rotation bornée en temps, réglée par famille, 0 pour le service (§3.9) | `prep-ordonnanceur` B ; réglage |
| `TSK-F12` contexte capturé et traçage dès la création | rien capturé ; zones seulement dans le build instrumenté ; durée par nœud coupable (§3.17) | test : sans feature ni réglage, aucune lecture d'horloge par tâche |
| `TSK-F13` aucun héritage de priorité | inversion évitée par construction (Q-6) | `bench/ordonnanceur`, « inversion » |
| `TSK-F14` deux interfaces de lancement aux sémantiques voisines | une interface : trois formes de tâches aux règles écrites (§3.5) | revue |
| `TSK-F15` événement sur condition et mutex | `park`/`unpark` sur sémaphore, sans verrou (§3.9) | `prep-ordonnanceur` B |
| `TSK-F16` sondage déclaré ≠ effectif | aucun sondage ; tout réglage appliqué au démarrage et à chaque changement (§9) | test de couverture de `reglages.md` : valeur déclarée = valeur effective |
| `TSK-F17` files de 1,25 Mo par worker | 4 Kio (§6) | `task.worker.list` |
| `TSK-F18` redémarrage complet pour changer la configuration | workers ajoutés et retirés en marche, classe reposée au repos (§3.4, §3.15) | test : changer `tasks.frame_workers` pendant 100 frames, aucune frame perdue |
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
| Ordonnancement par battement : créer du parallélisme seulement à intervalle, découpage à la demande | Acar, Charguéraud, Guatto, Rainey, Sieczkowski, « Heartbeat Scheduling », PLDI 2018, https://www.chargueraud.org/research/2018/heartbeat/heartbeat.pdf ; mis en œuvre par `chili` 0.2 (2024) et `forte` 1.0 bêta (2025, lus dans leur source) | moins de tâches pour le même équilibrage | **plus tard** : le découpage en lots fixes d'abord ; le découpage à la demande s'ajoute si `bench/ordonnanceur` montre moins de 80 % d'efficacité à 8 participants à cause de lots mal équilibrés. `chili` lui-même est écarté (§10) | `bench/ordonnanceur`, partie « équilibrage » |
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
`t3dd_tasks`, par le mécanisme de `commandes.md` `[à accorder avec commandes.md : sinon la
façade, comme pour la couche 0]`. Toutes rendent l'enveloppe `t3dd.result.v1`.

| Commande ou requête | Classe | Arguments | Résultat | Effet | Événements émis |
|---------------------|:---:|-----------|----------|-------|-----------------|
| `task.status` | `observe` | — | familles, participants actifs et endormis, tâches par bande, débordements, attentes bloquantes, réserve de tâches occupée | aucun ; lecture sans verrou | — |
| `task.topology.get` | `observe` | `reread` (booléen) | niveaux, cœurs disponibles et maximum, caches par niveau, ligne, page, état d'énergie ; **la règle des nombres de workers et les nombres calculés** (EX-12) | relit le système si `reread` | `task.topology.changed` si une valeur a changé |
| `task.worker.list` | `observe` | `family` (option) | par participant : rôle, famille, classe demandée et relue, compteurs (§3.17), mémoire de ses files, état (actif, endormi, sur le départ) | aucun | — |
| `task.thread.list` | `observe` | — | tous les threads créés ou attachés par l'ordonnanceur : nom, rôle, classe demandée, classe relue, état (`ok`, `refused`), pile | aucun | — |
| `task.graph.list` | `observe` | — | emplacements de graphes : nom, version, nombre de nœuds, exécution en cours | aucun | — |
| `task.graph.get` | `observe` | `slot` | nœuds (nom, module, bande, accès, plan de la dernière exécution, durée si `tasks.node_timing`), arêtes, racines | aucun | — |
| `task.lane.list` | `observe` | — | voies : nom, places, éléments en attente, tête bloquée par un prérequis | aucun | — |
| `task.timer.list` | `observe` | — | minuteurs armés : module, tâche, prochaine échéance | aucun | — |
| `task.counter.clear` | `control` | `dry_run` | compteurs remis à zéro | remet les compteurs de base à zéro | — |
| `task.probe.status` | `observe` | — | sonde d'allocation compilée ou non ; tâches fautives et nombre d'allocations (build de test) | aucun | — |
| — sujets | — | `event.subscribe` | — | — | `task.thread.class_refused`, `task.topology.changed`, `task.overflowed` (débordement d'une file, au plus un par `tasks.overflow_report_interval_ms`), `task.access_conflict` (deux noms), `task.graph.installed` |

Les réglages `tasks.*` se lisent et s'écrivent par `setting.get` et `setting.set`
(`reglages.md`). Les travaux de fond se pilotent par `job.*` (`commandes.md`), les systèmes
par les commandes de `ecs.md` (lister, activer, désactiver), les modules par `module.*`
(`core.md`).

**Ce qui ne peut pas être exposé** : soumettre une tâche quelconque, l'attendre ou
l'annuler — une tâche est du code compilé, pas une donnée ; ce qui en tient lieu est
exposé ailleurs (`job.*`, `system.*`, `module.*`).

### Réglages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `tasks.frame_workers` | entier ou `auto` | `auto` : règle de §3.3 (8 ici), tirée des faits de la topologie (`from_fact`, `reglages.md`) | 0 à `tasks.max_participants` − 1 | workers | moteur, projet, plateforme, utilisateur | immédiat (§3.15) | — |
| `tasks.service_workers` | entier ou `auto` | `auto` : règle de §3.3 (4 ici), à mesurer : `prep-ordonnanceur` A | 1 à 64 | workers | moteur, projet, plateforme | immédiat | — |
| `tasks.service_workers_max` | entier | 4 : le nombre de cœurs efficacité des puces Apple courantes ; à revoir avec une seconde machine | 1 à 64 | workers | moteur, plateforme | immédiat | — |
| `tasks.max_participants` | entier ou `auto` | `auto` : cœurs logiques + threads attachés prévus + 4 | 2 à 4 096 | participants | moteur, plateforme | démarrage | — |
| `tasks.frame_class` | choix : `critical`, `prompt`, `fixed_realtime` | `critical` : documentation d'Apple (§8) ; `fixed_realtime` seulement selon `prep-ordonnanceur` A et la question 2 | — | — | moteur, projet, plateforme | immédiat (au repos de chaque thread) | — |
| `tasks.conductor_class` | choix | `critical` | — | — | moteur, projet | immédiat | — |
| `tasks.service_class` | choix : `prompt`, `standard`, `economy`, `idle` | `economy`, à mesurer : `prep-ordonnanceur` A | — | — | moteur, projet, plateforme | immédiat | — |
| `tasks.dedicated_class.<rôle>` | choix | `economy` pour `link` (`commandes.md`) | — | — | moteur, projet | création du thread | — |
| `tasks.spin_before_sleep_us.frame` | entier | 20, à mesurer : médiane du coût d'un réveil (`prep-ordonnanceur` B) | 0 à 1 000 | µs | moteur, plateforme | immédiat | — |
| `tasks.spin_before_sleep_us.service` | entier | 0 : économie sur les cœurs efficacité ; à mesurer | 0 à 1 000 | µs | moteur, plateforme | immédiat | — |
| `tasks.wake_policy` | choix : `chain`, `burst` | `chain` : réveiller ce que le travail justifie (§8) ; à mesurer : `prep-ordonnanceur` B | — | — | moteur, plateforme | immédiat | — |
| `tasks.wake_burst_max` | entier | 2, à mesurer | 1 à 64 | workers | moteur, plateforme | immédiat | — |
| `tasks.max_searching_ratio` | réel | 0,5 : Tokio (§8), à mesurer | 0,1 à 1 | — | moteur, plateforme | immédiat | — |
| `tasks.batches_per_participant` | entier | 4 : au moins trois tâches par cœur (Apple, §8), à mesurer : `bench/ordonnanceur` | 1 à 64 | lots | moteur, projet | immédiat | — |
| `tasks.min_items_per_batch` | entier | 1, chaque nœud peut demander plus dans son plan | 1 à 2³² − 1 | éléments | moteur, projet | immédiat | — |
| `tasks.service_helps_frame` | choix : `never`, `steal` | `never` : régularité d'abord ; à mesurer : `bench/ordonnanceur`, « aide » | — | — | moteur, projet, plateforme | immédiat | — |
| `tasks.frame_helps_service` | choix : `never`, `between_frames` | `never` ; à mesurer : même partie | — | — | moteur, projet | immédiat | — |
| `tasks.local_queue_slots` | entier, puissance de deux | 256 : 4 Kio par participant (§6) ; à mesurer : aucun débordement sur `p1-simulation` | 64 à 65 536 | emplacements | moteur, projet | démarrage | — |
| `tasks.global_queue_slots` | entier | 1 024, à mesurer | 64 à 1 048 576 | emplacements | moteur, projet | démarrage | — |
| `tasks.attached_inbox_slots` | entier | 256 | 16 à 65 536 | emplacements | moteur, projet | à l'attache | — |
| `tasks.fixed_task_slots` | entier | 4 096 (256 Kio), à mesurer : aucun `task.pool_full` sur `p1-simulation` | 64 à 2²⁰ | tâches | moteur, projet | démarrage | — |
| `tasks.max_graphs` | entier | 16 | 1 à 1 024 | graphes | moteur, projet | démarrage | — |
| `tasks.max_timers` | entier | 32 | 1 à 1 024 | minuteurs | moteur, projet | démarrage | — |
| `tasks.max_dedicated_threads` | entier | 16 | 0 à 256 | threads | moteur, projet | immédiat | — |
| `tasks.service.max_blocking` | entier | 2 : la moitié des workers de service ici | 0 à 64 | tâches | moteur, projet | immédiat | — |
| `tasks.stack_bytes.frame` | entier | 2 Mio, à mesurer : plus profonde pile observée sur `p1-simulation`, × 4 | 64 Kio à 64 Mio | octets | moteur, projet | création du thread | — |
| `tasks.stack_bytes.service` | entier | 1 Mio, même règle | 64 Kio à 64 Mio | octets | moteur, projet | création du thread | — |
| `tasks.stack_bytes.dedicated.<rôle>` | entier | 256 Kio pour `link` (`commandes.md` : pile réglée petite) | 64 Kio à 64 Mio | octets | moteur, projet | création du thread | — |
| `tasks.counters` | booléen | vrai, à mesurer : coût < 1 ns par tâche | — | — | moteur, projet | immédiat | — |
| `tasks.node_timing` | booléen | vrai en développement, faux dans un jeu livré | — | — | moteur, projet, session | immédiat | — |
| `tasks.overflow_report_interval_ms` | entier | 1 000 | 0 à 60 000 | ms | moteur, session | immédiat | — |
| `tasks.topology.reread_interval_ms` | entier | 0 (coupé), à mesurer : `prep-ordonnanceur` E | 0 ; 1 000 à 600 000 | ms | moteur, plateforme | immédiat | — |

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| format d'une `TaskRef` | 64 bits : 2 de forme, 10 d'emplacement, 20 de nœud, 32 de lot | invariant de structure : une tâche doit tenir dans un `AtomicU64` pour des files sans verrou en Rust sûr |
| nombre de bandes | 4 | invariant de structure de l'ordre de prise et des masques |
| charge d'une tâche à charge fixe | 4 × `u64` | invariant de structure de la réserve |
| alignement des états partagés | celui de `CacheAligned` (`core.md`) | constante de compilation par cible |
| période de lecture de l'horloge pendant la rotation | toutes les 64 itérations | invariant d'implémentation : la durée de la rotation, elle, est réglable |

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
| **Une portée à nous dans une crate-frontière** (effacer la durée de vie d'un emprunt et garantir la jointure, comme le font les bibliothèques de portée) | emprunter le monde sans vérification à l'exécution | `unsafe` pour un gain de quelques opérations atomiques par morceau ; DEC-083 et DEC-086 ne l'admettent qu'en dernier recours, mesure à l'appui : la voie sûre existe et se mesure (§3.8) |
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

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-2` | graphe de `p1-simulation` en régime établi ; fenêtre de comptage de `core.md` ; la sonde par tâche nomme la tâche fautive | `bench/alloc-frame` (`core.md`), feature `allocation-probe` | 0 |
| `C-4` | efficacité à 8 participants de frame sur la charge de l'ECS, placement vérifié par `task.thread.list` (classe relue) | `bench/ecs-scaling` `[à accorder avec ecs.md]` | ≥ 80 % |
| `C-5` (contribution) | `p1-simulation` immobile : nombre de lots posés et de réveils par frame, temps des plans chez le soumetteur | `bench/scene-immobile-cpu` (`frame.md`) | 0 lot posé, 0 réveil ; ≤ 20 ns par nœud sans travail |
| coûts par opération | budgets de §5 : suite, file locale, fin de nœud, nœud vide, vol, recherche vide, réveil, emprunt | **banc annoncé `bench/ordonnanceur`** (code du moteur ; après implémentation) | budgets de §5 ; et au moins aussi bien que la meilleure bibliothèque de `prep-ordonnanceur` D sur ses quatre charges |
| équilibrage | efficacité à 1, 2, 4, 8 participants sur la charge D1 et sur des lots de durées inégales | `bench/ordonnanceur` | ≥ 80 % à 8 ; sinon découpage à la demande (§8) |
| inversion | retard d'une tâche `Urgent` posée pendant que 8 participants exécutent des lots `Frame` de 200 µs | `bench/ordonnanceur` | ≤ la durée d'un lot + 20 µs au p99 |
| aide des cœurs efficacité | `bench/ordonnanceur` D2 avec `tasks.service_helps_frame` = `never` puis `steal` : p50, p99 et écart-type du temps de frame | `bench/ordonnanceur` | le défaut passe à `steal` si p50 gagne ≥ 5 % sans dégrader p99 ni l'écart-type au-delà du bruit |
| repos | 10 s sans frame ni minuteur, puis avec le seul minuteur du journal | `bench/ordonnanceur` | 0 réveil sans minuteur ; exactement un réveil par période du minuteur |
| emprunts | coût des emprunts vérifiés sur la charge de l'ECS, selon la taille des morceaux | `bench/ordonnanceur` `[à accorder avec ecs.md]` | < 1 % du temps des systèmes |
| placement, réveil, files, bibliothèques, topologie, poids | bancs préparatoires (bibliothèques et appels de la plateforme seulement) | **`bench/prep-ordonnanceur`**, parties A à F (demande remise à l'agent qui conduit) | règles de la demande |

**Bancs préparatoires demandés** (`bench/prep-ordonnanceur/`, écrit par un agent de mesures,
sans logique du moteur ni `unsafe`) : A placement par classe, B coût d'un réveil, C files
de référence, D bibliothèques de tâches (barre de vitesse), E topologie et état
d'énergie, F poids des dépendances. Questions du design qui en attendent la réponse :
Q-S1 (classe des workers de frame), Q-S2 (classe et nombre des workers de service), Q-S3
(rotation), Q-S4 (politique de réveil), Q-S5 (files), Q-S6 (barre de vitesse), Q-S7
(relecture de l'état d'énergie), Q-S8 (poids). Chaque question a une règle de repli si la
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
réveil sans minuteur ; « classe relue » sur chaque thread créé ; classe changée en marche ;
workers ajoutés et retirés en marche sans frame perdue ; **module éteint** : aucun nœud du
module dans `task.graph.get`, aucun minuteur à lui, aucun lot de lui posé ; conflit
d'emprunt rendu comme erreur nommée ; nombre de threads du processus égal à celui que
`task.thread.list` annonce (aucun thread hors de l'ordonnanceur, hors build instrumenté).

**Test de compilation qui doit échouer** : remettre à l'ordonnanceur un nœud qui emprunte
une donnée locale (E0597, essai de §3.8).

Exemple : `examples/p1-simulation` (partagé par les designs de P1) ; ce design y apporte
le démarrage de l'ordonnanceur, l'attache du conducteur, l'exécution des graphes d'étape et
`task.*`.

## 13. Écarts, risques, questions ouvertes

**Écarts au brief et aux designs reçus.**

- **Pas de portée** : le brief prévoit qu'« une tâche qui emprunte des données de l'ECS
  repose sur une bibliothèque qui garantit cette portée ». Ce design n'en prend pas (la
  seule qui conviendrait, `rayon-core`, prend des verrous et alloue) et remplace la
  portée par des emprunts vérifiés à l'exécution, sans attente (§3.8). Coût : deux
  opérations atomiques par morceau et par lot, mesuré ; gain : aucune règle du projet
  enfreinte, et les accès non déclarés attrapés dans tous les builds.
- **Niveau (b) du contrat des arènes de `core.md` non offert** (conséquence directe) : le
  partage passe par `FrameBuffer` ou `WorkerLocal`, comme `core.md` l'a prévu dans ce cas.
- **« Un worker par cœur physique » (T-CPU-4)** devient « une famille par niveau de
  cœurs » : 8 workers de frame sur les 8 cœurs performance, 4 workers de
  service pour les cœurs efficacité. **« Affinité des threads critiques »** : impossible
  sous macOS ; remplacée par la classe, vérifiée par relecture, son effet mesuré.
- Le placement réel d'un thread critique n'est **pas garanti** (EX-6) : le moteur le
  demande, le vérifie, le mesure ; il ne peut pas l'imposer.

**Risques, et comment ils se lèvent.**

- `gdt-cpus` est jeune : si elle déçoit (abandon, défaut), le remplaçant est une
  crate-frontière de quelques appels (poser la classe), dossier DEC-083 à faire alors ;
  rien d'autre ne bouge (tout est dans `t3dd_topology`).
- Le coût des emprunts vérifiés dépend de la taille des morceaux de l'ECS : `ecs.md` la
  fixe ; le banc annoncé le mesure ; si le budget de 1 % n'est pas tenu, les emprunts se
  prennent par groupe de morceaux contigus.
- Placement sous charge : les classes ne sont qu'une intention ; sous une forte charge
  étrangère, des workers de frame peuvent tourner sur des cœurs efficacité. `prep-ordonnanceur`
  A le chiffre ; le découpage en lots (au moins quatre par participant) limite l'effet
  d'un worker lent, comme le conseille Apple.
- La file globale `ArrayQueue` cède le processeur sous forte dispute : mesuré (C3), repli
  écrit (§10).
- Une file sans verrou écrite chez nous peut cacher une erreur d'ordre mémoire : elle suit
  la forme prouvée de Lê et al., et ses tests passent sous un vérificateur de modèle des
  entrelacements (§12).
- Le retour de l'entrée possédée (§3.7) suppose que chaque participant rende son emprunt
  partagé avant de dormir : un oubli bloquerait le retour de l'étape. Le protocole est
  couvert par un test dédié (un participant qui s'endort au milieu d'une exécution) et
  par les tests sous vérificateur de modèle (§12).
- Les plans évalués chez le soumetteur coûtent au conducteur de `frame.md` (de l'ordre de
  20 ns par nœud) : si son budget ne le permet pas, les racines partent à un worker de
  frame, au prix d'un réveil par étape même quand rien n'a changé `[à accorder avec
  frame.md]`.

**Attendu de `core.md`** :

1. `WorkerArena`, `TaskScratch<'t>`, `end_stage`, `trim_requested_epoch` (§6.1, §6.4) : tels
   quels ; ce design honore le niveau (a) et déclare le niveau (b) non offert (§3.16).
2. `CacheAligned<T>`, `BoundedQueue<T>` sur `u64` (§3.4, §6.3) : tels quels.
3. `register_current_thread` du journal (§3.5) : appelée par chaque thread créé ou attaché
   par l'ordonnanceur.
4. La ligne de cache et la page lues une fois par `t3dd_alloc` et passées à
   `read_topology` (une seule lecture, §3.3).
5. `core.md` §3.8, ligne « Lecture d'une clé du système » : aucune crate-frontière n'est
   demandée ici ; `sysctl` reste la seule dépendance pour les clés ; la lecture sans
   allocation et celle de l'empreinte mémoire restent donc ouvertes de son côté.
6. `StartContext` (§4) donne l'accès à l'ordonnanceur pour les tâches propres du module
   (`spawn_fixed`, `open_lane`, `arm_timer`) ; `StopContext` permet de fermer ses voies et
   retirer ses minuteurs ; `StartOutput` porte ses nœuds de graphe `[à accorder avec
   ecs.md et frame.md : qui les assemble en `GraphSpec`]`.
7. Le démarrage en parallèle des modules d'un même rang passe par `spawn_boxed` et une
   attente coopérative de la façade (§2).
8. La façade crée le `Scheduler` à partir de `SchedulerConfig` (réglages résolus) et de
   `CpuTopology`, avant tout module, et l'arrête en dernier.

**Attendu de `commandes.md`** :

1. `BackgroundRunner` : `JobRunner` l'implémente (§3.13) ; `JobTask` porte la fermeture, le
   drapeau d'annulation et le canal de progression que `job.*` lit ; `should_yield` et
   `JobStep::Continue` sont offerts aux travaux longs.
2. Threads `t3dd-link-*` : `spawn_dedicated` avec `DedicatedSpec { name, class: Economy,
   stack_bytes }` (§3.11) ; la forme A crée un thread par connexion à l'arrivée de la
   connexion : chaque appel passe par `spawn_dedicated`, borné par
   `tasks.max_dedicated_threads`.
3. Réveil de la boucle en pause : c'est la poignée de `frame.md` (`WakeHandle`) ; le
   conducteur ne dort jamais dans l'ordonnanceur.
4. `CommandSender` : ses arguments vont dans un `FrameBuffer` par participant ; ce design
   offre `WorkerLocal<FrameBuffer<…>>` et `TaskContext::participant()` pour l'indexer.
5. `[à accorder]` : `t3dd_tasks` dépend de `t3dd_command` (et de ses macros) pour déclarer
   `task.*` et implémenter `BackgroundRunner` ; aucun cycle tant que `t3dd_command` ne
   dépend pas de `t3dd_tasks`. Sinon la façade déclare `task.*` comme pour la couche 0.
6. Les codes d'erreur du domaine `task` (§4) entrent dans la liste fermée.

**Attendu de `ecs.md`** :

1. `[à accorder]` Les systèmes sont des `FrameTask` `'static` : `plan` dit combien de
   morceaux sont à traiter (0 si aucune entrée n'a changé, D16), `run` traite une plage de
   morceaux.
2. `[à accorder]` Le stockage est atteint par des **emprunts vérifiés à l'exécution, sans
   attente** (`atomic_refcell` proposée), à une granularité que `ecs.md` choisit (morceau
   ou colonne de morceau) ; un emprunt refusé rend `task.access_conflict` avec les noms.
3. `[à accorder]` Chaque système déclare un `AccessSet` sur des `ResourceId` attribués par
   l'ECS ; ce design en tire les arêtes (§3.7). Les changements structurels différés
   s'appliquent hors de toute exécution de graphe (frontière de `frame.md`).
4. `[à accorder]` Le banc `bench/ecs-scaling` (C-4) relève, pour chaque participant, la
   classe relue (`task.thread.list`).
5. Un module éteint ne fournit aucun nœud ; ses systèmes sortent du `GraphSpec`.

**Attendu de `frame.md`** (son premier brouillon, committé le 2026-11-17, a été lu ; ses
six attentes envers ce design, son §13, reçoivent ici leur réponse) :

1. **Le lancement d'un lot possédé** (son attente 1) : offert par `run_graph_owned`
   (§3.7) — l'entrée est déplacée sans allocation, s'étend sur les workers par le graphe
   de l'étape sans bloquer de thread, et revient par le `CompletionPort` de `frame.md` avec
   le `RunReport` `[à accorder : la forme exacte de `RunInput` et du port ; ce design
   propose que le port soit un objet-trait `'static` que le conducteur enregistre une fois]`.
2. **Le conducteur n'est pas un worker** (son attente 2) : **accepté** ; il s'attache en
   rôle `Conductor` (§3.11) ; les workers de frame sont dimensionnés sans lui (§3.3 : 8 ici).
   En P2, son thread à lui est créé par `spawn_dedicated` puis attaché.
3. **Sa classe** (son attente 3) : `Critical`, posée et relue par `attach_current_thread`
   (§3.4) ; réglage `tasks.conductor_class`.
4. **Le bilan d'une exécution** (son attente 4) : `RunReport` (§3.7) donne les nœuds
   exécutés et sautés avec leurs noms, les lots, les durées par nœud ; « quelque chose
   a changé ? » et la plus proche échéance viennent des systèmes, par des `WorkerLocal`
   réduits par un nœud final `[à accorder avec ecs.md]`.
5. **Un lot qui panique** (son attente 5) : en développement, l'exécution finit en
   `RunOutcome::Failed { node }` et l'entrée revient ; dans un build livré, abandon du
   processus (`panic = "abort"`).
6. **Qui possède quoi** (son attente 6) : accepté — `frame.md` les étapes, leur ordre et
   l'anneau des frames en vol ; `ecs.md` les nœuds et leurs accès ; ce design la
   compilation, l'installation à la frontière et l'exécution (§3.7).
7. `[à accorder]` Le point de service à chaque frontière, où le conducteur dépose les
   tâches de service (§3.12) et installe un graphe recompilé (§3.7).
8. `[à accorder]` La bande de chaque étape (`Urgent` pour ce qui est sur le chemin de
   l'entrée à l'image) ; l'enchaînement par `run_graph_after` quand une étape doit en
   suivre une autre sans repasser par le conducteur.
9. `[à accorder]` `prewake` : le conducteur l'appelle s'il connaît l'échéance de l'étape
   suivante (§3.9).
10. `[à accorder]` Les plans des racines évalués chez le conducteur quand il soumet
    (§3.7, risque ci-dessus).

**Attendu de `reglages.md`** :

1. Les réglages `tasks.*` de §9, déclarés par son mécanisme, avec leurs portées et leurs
   prises d'effet ; la façade construit `SchedulerConfig` à partir des valeurs résolues.
2. Un changement de réglage `tasks.*` « immédiat » arrive à la frontière ; la façade le
   transmet à l'ordonnanceur (`Scheduler::apply`), qui l'applique sans redémarrer (§3.4,
   §3.15).
3. Le test de couverture vérifie, pour chaque réglage `tasks.*`, que la valeur déclarée
   est la valeur effective au démarrage (EX-14, `TSK-F16`).
4. `[à accorder]` `t3dd_tasks` dépend-il de `t3dd_settings` pour déclarer ses réglages, ou
   les déclare-t-il par une donnée que la façade inscrit ?
5. Les **faits** que `reglages.md` attend (son §13) : le nombre de cœurs de chaque niveau
   et leurs caches, fournis par `CpuTopology` (§3.3) ; la façade les réunit au démarrage
   et les défauts `auto` des réglages `tasks.*` en sont tirés (`from_fact`).
6. Ce design lit `reglages.md` §13 : la portée « moteur » est le défaut, pas une source ;
   chaque réglage de §9 nomme donc au moins une autre portée.

**Questions pour le mainteneur** (recommandation en premier ; pour chacune, ce que le choix
change pour l'auteur d'un jeu) :

1. **Les cœurs efficacité.** (a) **recommandé** : ils font le travail de fond du moteur
   (journal, travaux longs, service), jamais celui de l'image par défaut ; le banc dira
   s'il vaut mieux qu'ils aident aussi (réglage) ; (b) ils aident l'image dès le départ ;
   (c) le moteur ne s'en sert pas. *Pour l'auteur d'un jeu* : avec (a), l'image reste
   régulière et le travail de fond ne la ralentit pas ; avec (b), quelques images par
   seconde de plus sont possibles dans les scènes très chargées, au risque d'images moins
   régulières ; avec (c), quatre cœurs de la machine restent inutilisés.
2. **(À poser seulement si `prep-ordonnanceur` A le trouve meilleur) Une priorité fixe pour
   les workers de l'image.** (a) **recommandé** : garder la classe « interactive » du
   système, que le système sait placer et économiser ; (b) passer à la priorité fixe (la
   politique à tourniquet), que le banc aurait trouvée plus rapide, en sachant qu'elle
   retire ces threads du système de classes pour toujours. *Pour l'auteur d'un jeu* : (b)
   peut donner des images un peu plus régulières sous forte charge, mais le système ne
   peut plus ménager la batterie ni la chaleur pour ces threads.
3. **Une bibliothèque jeune pour dire au système quels threads sont importants**
   (`gdt-cpus`, un an d'existence). (a) **recommandé** : la prendre, enfermée dans une
   seule crate, remplaçable par quelques lignes à nous si elle déçoit ; (b) écrire tout de
   suite ces quelques lignes nous-mêmes, dans une crate-frontière (du code que le
   compilateur ne vérifie pas, alors qu'une solution vérifiée existe : DEC-083 le
   déconseille). *Pour l'auteur d'un jeu* : rien ne change dans ce qu'il écrit ni dans ce
   que son jeu fait ; c'est le choix entre dépendre d'un petit projet extérieur et
   maintenir nous-mêmes un peu de code non vérifié.
4. **Combien de cœurs performance pour le jeu.** (a) **recommandé** : tous (8 workers ici),
   sans plafond ; (b) en laisser un libre pour le reste de l'ordinateur (7). *Pour l'auteur d'un jeu* : (a) donne toute la puissance
   au jeu ; (b) garde la machine plus réactive pour ce qui tourne à côté (l'éditeur, un
   navigateur), au prix d'environ un huitième de calcul en moins pour le jeu. C'est un
   réglage dans les deux cas : la question porte sur le défaut.

**Ce qui n'a pas pu être vérifié.**

- L'effet réel des classes sur le placement, sous charge et à vide ; le coût d'un réveil ;
  la cession du processeur par `ArrayQueue` sous dispute : `prep-ordonnanceur` A, B, C.
- Les temps de l'essai de §3.8 : machine chargée (charge moyenne 36 à 38), placement non
  réglé ; ils ne sont pas des mesures.
- La relecture de classe après la politique à tourniquet (le thread sort des classes) :
  non essayée ; le banc A la relève.
- Les chemins Linux et Windows de `gdt-cpus` (topologie, classes) : lus en surface,
  compilés seulement pour macOS ; la CI les compilera.
- Le guide d'optimisation CPU d'Apple pour Apple Silicon : son accès demande un compte de
  développeur et un accord ; non lu.
- L'effet du mode jeu de macOS : seulement des observations tierces (P7).
- `loom` : version et licence non contrôlées (lot L2).
- `ecs.md` n'était pas écrit : tout ce qui touche au stockage du monde, à la granularité des
  emprunts et à la construction des nœuds reste `[à accorder avec ecs.md]`. `frame.md` et
  `reglages.md` n'ont été lus que pour leurs attentes envers ce design (§13), dans leur
  premier brouillon.
- Le mode basse consommation n'a pas été basculé : son effet sur les cœurs disponibles est
  non établi (`prep-ordonnanceur` E, avec l'accord du mainteneur).

## 14. Découpage en lots

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L0 dépendances | les versions de §10 dans `[workspace.dependencies]` (section « Scheduler ») ; les manifestes des deux crates (dépendances déclarées pour tous les lots) | la section « Scheduler » de `[workspace.dependencies]` du `Cargo.toml` racine ; `crates/t3dd_topology/Cargo.toml` ; `crates/t3dd_tasks/Cargo.toml` | design validé ; L0 de `core.md` ; fait par l'agent qui conduit le chantier ou un implémenteur | `tools/check.sh` passe ; `cargo deny` passe |
| L1 topologie | `read_topology`, `read_energy_state`, `ThreadClass`, `apply_class_to_current_thread`, `current_thread_class` ; macOS mesuré, Linux et Windows compilés | `crates/t3dd_topology/src/**` | L0 ; L1 de `core.md` (`t3dd_base`) ; réponses de `prep-ordonnanceur` A et E | tests de §12 propres à la crate ; « classe relue » ; relevé de la machine identique à §3.3 |
| L2 noyau d'exécution | file fixe, files globales, masques, participants, ordre de prise, vol, sommeil et réveil, gardien du temps, tâches à charge fixe et en boîte, threads attachés et dédiés, arène de tâche, `WorkerLocal`, compteurs ; `lib.rs` déclare tous les modules de la crate, et crée vides les fichiers des lots L3 à L5, qui leur appartiennent ensuite | `crates/t3dd_tasks/src/lib.rs`, `src/queue/**`, `src/participant/**`, `src/sleep.rs`, `src/threads.rs`, `src/fixed.rs`, `src/local.rs`, `src/counters.rs` | L0, L1 ; L3, L4, L5 de `core.md` (`t3dd_alloc`, `t3dd_collections`, `t3dd_journal`) ; réponses de `prep-ordonnanceur` B et C | file fixe : chaque tâche exécutée une fois sous 8 voleurs, essais sous vérificateur de modèle ; aucun réveil perdu ; 0 allocation en régime établi |
| L3 graphe | compilation, arêtes depuis les accès, réduction, tableaux plats, exécution, plan, imbrication, jalons, `run_graph_after`, installation à la frontière, attente coopérative | `crates/t3dd_tasks/src/graph/**`, `src/wait.rs` | L2 | tests du graphe de §12 ; test de compilation qui doit échouer (E0597) |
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
