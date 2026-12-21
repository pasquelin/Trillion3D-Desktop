# core — 6. Mémoire … 6.7 Seconde passe : allocateur par cible, gros blocs directs, pré-chauffage, grandes pages (DEC-153, DEC-154) (partie 2/2)
Index : [core.md](001-core-sommaire-et-validation.md)

### 6.4 Vider les caches du moteur, sur commande et sur pression

Ce qui se gagne sur l'app de référence n'est pas un retour plus précoce des blocs libres (chez lui aussi
un bloc entièrement libre et une grande allocation repartent au système tout de suite) ;
c'est le vidage de ce que le moteur garde, piloté et lu par commande, et déclenché par la
pression du système, que l'app de référence ne lit que pour l'afficher (`MEM-F14`).

**Le mot « trim ».** `memory.trim`, `TrimScope`, `RunningModule::trim` et `memory.trimmed`
emploient un terme générique du métier, pas un nom de l'app de référence : la bibliothèque C de GNU rend la
mémoire libre du tas au système par `malloc_trim`
(https://man7.org/linux/man-pages/man3/malloc_trim.3.html), et Android demande aux applications
de rendre leurs caches par `onTrimMemory`
(https://developer.android.com/reference/android/content/ComponentCallbacks2, lus le
2026-11-17). La spec l'emploie, entre guillemets, pour décrire ce que fait l'app de référence ; le mot
est plus ancien et plus large que lui. Nos types disent ce qu'ils font (portée, rapport) et ne reprennent aucune forme de l'app de référence (ni époque diffusée aux
threads, ni message aux abonnés).

- **Par où le vidage atteint un conteneur, sans verrou ni `Arc`.** Un conteneur qui garde de
  la capacité appartient à un module, au monde de l'ECS ou à un worker ; il n'est ni
  `'static` ni partagé. Le vidage passe donc **par son propriétaire, avec son accès
  exclusif** :
  - un **module** (ou une partie du socle : ECS, frame, scène) reçoit l'étape `trim` de son
    cycle de vie (`RunningModule::trim(&mut self, …)`, §3.7) au nœud exclusif S5 du lot de
    service, au point de service de la frontière de frame ; la façade possède chaque
    `RunningModule` et le prête au lot, qui l'appelle par `&mut`. Le module rend ce qu'il garde : blocs libres de ses pools
    (`release_free_blocks`), capacité de ses `RetainedVec` au-delà de leur longueur ou de
    leur plus haut niveau récent (`release_capacity`), ses caches propres. **Il ne libère
    rien lui-même** (issue 51) : il pose chaque bloc qu'il rend, entier, dans la place à
    libérer que le lot lui prête (`gone: &mut RoomToFree`, le type de `t3dd_ecs` que le monde
    emploie déjà, sans second type). Le nœud des modules la confie au lot
    (`ServiceLoad::free_apart`), qui la joint à la tâche que S5 a faite ; un ouvrier du fond
    libère le tout après le lot. Une valeur dont la destruction fait tourner du code est
    détruite dans `trim`, jamais posée là ;
  - les **arènes** appartiennent à la boucle de leur worker : la façade incrémente un
    numéro de demande (`trim_requested_epoch`, une valeur atomique) ; chaque worker le lit
    une fois par étape, à sa remise à zéro, et ramène alors son arène à son plus haut niveau
    récent (`WorkerArena::end_stage`) ;
  - les **`FrameBuffer`** des emplacements de frame appartiennent à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, qui les
    traite à son étape `trim`.
  Ce qui est ainsi libéré retourne à l'allocateur global. **Qu'il le rende au système n'est
  pas acquis** : mesuré (`prep-memoire` A5, §12), mimalloc 3 n'a rendu **rien** d'un Gio
  libéré, ni à son délai de purge (1 s par défaut, `options.c` de la version embarquée), ni
  5 s après, que le processus dorme ou qu'il alloue toutes les millisecondes (20 processus sur
  20). Le source de la version embarquée le dit : une purge n'est tentée qu'à la libération
  d'une page entière, une fois le délai passé (`_mi_arenas_collect`, appelé seulement depuis
  `page.c` et `theap.c`) ; un programme qui ne libère plus de page ne rend rien. Que faire :
  question 11 du §13. Les
  `trim` des modules passent dans le nœud exclusif de S5, module après module (§3.7) ; ce
  qu'un module garde **dans le monde** est vidé côté monde : les magasins dans les nœuds parallèles
  de S5, un par magasin (`trim_nodes(world)`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), le reste par `World::trim` au début du
  nœud exclusif de S5.
- **Qui le déclenche.** La commande `memory.trim` (portée : arènes, pools, tampons,
  tout) ; la pression du système quand elle atteint le niveau réglé ; jamais une opération
  de conteneur. Le vidage se fait au nœud S5 du lot de service qui suit, au point de service de
  la frontière de frame, jamais au milieu d'une frame. Chaque propriétaire écrit ce qu'il a rendu dans le `TrimReport`, que
  la commande renvoie et que l'événement `memory.trimmed` porte.
- **La pression.** Sur macOS, une tâche de service lit `kern.memorystatus_vm_pressure_level`
  (lu sur la machine le 2026-11-17 : 1, normal ; niveaux de la source du noyau :
  https://cs.iossec.tech/xnu/latest/source/doc/vm/memorystatus_notify.md) et publie le
  niveau dans une valeur atomique ; un changement émet `memory.pressure.changed`, et le
  conducteur lit la valeur à chaque point de service pour déclencher le vidage. Chromium et
  Firefox lisent la même clé, en plus d'une source d'événements du système (leur observateur
  de mémoire pour macOS, dans `xpcom/base` sur https://searchfox.org/firefox-main/, lu le
  2026-11-17).
- **La pression sous Linux et Windows** (conçus, non mesurés ; voies de lecture : §6.3).
  Sous Linux, la pression du noyau (PSI) donne la part du temps où des tâches attendent la
  mémoire : `warning` quand la part « some » sur 10 s atteint
  `memory.pressure.psi_warning_percent` (7 %), `critical` quand la part « full » atteint
  `memory.pressure.psi_critical_percent` (70 %). Ces deux défauts sont ceux du démon qui libère
  la mémoire sous Android, ramenés à une seconde : 70 ms de blocage partiel et 700 ms de
  blocage complet par fenêtre d'une seconde
  (https://android.googlesource.com/platform/system/memory/lmkd/+/ffce101/README.md, lu le
  2026-11-17). Sous Windows, et sous Linux sans PSI, la mémoire disponible est comparée à deux
  seuils : `memory.pressure.available_warning_bytes` et `…_critical_bytes`, des règles qui
  lisent `memory.allowed_bytes` (§9). C'est la méthode de Chromium sous Windows, qui n'a pas de
  signal du système et interroge une fois par seconde (en-tête de son observateur de la pression mémoire
  sous Windows, dans sa bibliothèque de base, révision `8733d815f`, site des sources de
  Chromium, chromium.googlesource.com, lu le 2026-11-17) ; ses seuils pour une grosse machine, 1 000 et 400 Mo de mémoire libre,
  relevés dans une révision ancienne de sa source, sont `[à vérifier]`. La notification de
  ressource mémoire de Windows (`CreateMemoryResourceNotification`) n'est appelable que par
  `unsafe` : non retenue (DEC-083).
- **Être prévenu au lieu d'interroger** (recherche du 2026-11-17, DEC-083) :

  | Piste | Ce qu'elle donne | Pourquoi elle n'est pas retenue en P1 |
  |-------|------------------|----------------------------------------|
  | filtre mémoire de `kqueue` (`EVFILT_VM`, `NOTE_VM_PRESSURE`), par `nix` 0.31.4 (MIT), interface sûre | un thread bloqué sans réveil jusqu'à l'événement | **essayé** dans un projet d'essai (`unsafe_code = "forbid"`) : l'inscription est **refusée** par le noyau pour un programme ordinaire (`EV_ERROR`, code 45, « non pris en charge ») ; le noyau ne l'accepte qu'avec ce filtre précis, réservé (source du noyau : https://git.saurik.com/apple/xnu.git/blob/7ee9d059c4eecf68ae4f8b0fb99ae2471eda79af:/bsd/kern/vm_pressure.c) |
  | source d'événements de la file du système (`DISPATCH_SOURCE_TYPE_MEMORYPRESSURE`), voie documentée par Apple, par `dispatch2` 0.3.1 | aucun réveil jusqu'à l'événement ; le gestionnaire tourne sur un thread du système | `DispatchSource::new` est `unsafe` à appeler dans `dispatch2` 0.3.1 (https://docs.rs/dispatch2/0.3.1/dispatch2/struct.DispatchSource.html#method.new ; lu aussi dans sa source, `src/generated/mod.rs`, le 2026-11-17) : il faudrait une crate-frontière ; le gestionnaire tourne hors de l'ordonnanceur (il ne ferait que poser la valeur atomique et réveiller le conducteur) |
  | lecture de la clé, par `sysctl` (retenue) | une lecture par intervalle | — |

  **Retenue : la lecture, avec un intervalle qui s'allonge au repos.** Tant que des lots
  tournent, la valeur est lue à l'intervalle `memory.pressure.poll_interval_ms` (1 s) par
  la tâche de service ; quand tout dort, l'intervalle est multiplié par
  `memory.pressure.idle_backoff_factor` (2) à chaque lecture sans changement, jusqu'à
  `memory.pressure.idle_poll_max_ms` (10 s), et revient à 1 s dès que le moteur se réveille
  ou que le niveau change. La même lecture relit `memory.allowed_bytes` (§6.3). Au repos, cela fait **0,1 réveil par
  seconde**. La source d'événements du système ferait 0 : c'est une crate-frontière que ce
  design ne demande pas (on peut faire autrement, DEC-083). Le mainteneur a retenu la
  lecture, sans aucun `unsafe` (DEC-108, question 8 du §13). **Remplacé sous les systèmes
  d'Apple par le amendement [`045-la-pression-des-systemes-d-apple-sans-allocation-le-signal`](amendements/045-la-pression-des-systemes-d-apple-sans-allocation-le-signal.md) (DEC-311)** : la source d'événements du système, par la
  crate-frontière `t3dd_apple_pressure_signal` (un seul `unsafe`, justifié) ; 0 allocation et
  aucun appel au système par lecture au niveau Normal, une relecture de la clé par passage lent
  sous pression ; Linux, Android et Windows gardent la lecture ci-dessus.
- **Une pression simulée : un seul moyen** (accord avec `reglages.md` §3.6). `t3dd_alloc`
  garde **une** valeur de remplacement (`simulate_pressure`). `memory.pressure.simulate
  {level}` est un **alias** de `setting.fact.simulate {facts: {"memory.pressure": level}}` :
  les deux arrivent à cette valeur, puis suivent le chemin ordinaire — `pressure()` rend le
  niveau simulé, `memory.pressure.changed` est émis, le conducteur déclenche le vidage, la
  façade pousse le fait au registre et les réglages qui le lisent se réévaluent.
  `setting.fact.clear` rend la lecture réelle. Comme tout fait simulé, en développement
  seulement.
- **Réveils par seconde au repos, venus de ce socle** : journal **0** (réveil par l'écrivain,
  §3.5) ; pression **0,1** (intervalle allongé) ; rien d'autre. La seconde passe en faisait
  environ 11.
- **Ce qui se lit, et ce qui ne se lit pas.** `memory.status` rend ce que le moteur sait lire
  sans crate-frontière :
  - la **mémoire résidente** du processus (`memory-stats`, qui lit `resident_size`) ;
  - le **rapport de l'allocateur global** (`MiMalloc::stats_json`, option `extended`,
    version 3, sur les cibles où l'option se prend, ailleurs dit non disponible par son code,
    amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 285 (accordé par le point 285) : interface sûre, qui alloue, donc seulement dans une commande). **Relevé**
    (`prep-memoire` A5, build sans statistiques détaillées de mimalloc) : il remplit la
    mémoire réservée et engagée, les purges (appels et octets), les appels au système, les
    pages et les arènes, les threads et les tas, et un bloc `process` (résident, engagé, temps
    écoulé, temps utilisateur et système, défauts de page) ; il laisse à zéro ce qui demande
    les statistiques détaillées (`malloc_requested`, `malloc_normal`, les classes de taille
    `malloc_bins`). Son compteur `purged` dit ce que mimalloc a demandé au système, pas ce
    que l'empreinte a perdu : à la fin des processus de A5, il comptait 255 purges et
    1 017 Mio alors que l'empreinte relevée à 5 s n'avait pas bougé, et le même rapport, lu
    à 5 108 ms, gardait 1 033 Mio engagés (`committed`) et 1 083 Mo engagés au processus
    (`process.commit_current`) : **non expliqué** ;
  - les totaux **par étiquette**, les arènes, les pools ;
  - l'**empreinte** (la grandeur du Moniteur d'activité) : **non disponible**, et la
    réponse le dit avec sa raison. La lire demande `task_info` du noyau (un appel C, donc une
    crate-frontière) ou `libproc`, écartée pour son coût de build (§10). Elle diffère du
    résident quand la mémoire est rendue en « réutilisable » (CL-3). Ce qui lèverait la
    limite : la crate-frontière des appels au système de macOS, si `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` en
    demande une (la lecture s'y ajouterait par amendement), ou une bibliothèque sûre sans
    `bindgen`. **Ce que l'écart pèse, mesuré** (`prep-memoire` A5) : tout ce qui est rendu.
    Une mémoire rendue en « réutilisable » quitte l'empreinte et reste résidente : snmalloc a
    rendu 1 020 Mio d'empreinte et 0 Mio de résident. Le résident ne montre donc jamais ce
    que l'allocateur rend sous macOS. Le test du vidage (§12) lit l'empreinte par la commande
    du système `/usr/bin/footprint`, comme le banc, sans `unsafe` ; `memory.status`, lui, la
    dit non disponible jusqu'à ce que le complément 2 ait tranché la voie du retour
    (question 11, DEC-129).
  Ce qu'aucune étiquette ne couvre s'écrit « non étiqueté » (résident moins étiqueté).
- **Forcer l'allocateur global** à rendre tout de suite. La règle de Q-A3 voulait 90 % rendus
  dans le délai de purge ; mimalloc 3 en a rendu **0 %** à 1 s comme à 1,5 s (§12) : la
  question est remontée au mainteneur (question 11 du §13), qui a répondu (a) (DEC-129) : **les
  deux voies sans `unsafe` ni dépendance nouvelle se mesurent d'abord** (complément 2 de la
  demande, Q-A3 bis), et la première qui rend au moins 90 % en 1,5 s sans ralentir le reste
  est prise ; si aucune ne le fait, la question revient avec les chiffres. **Recherche faite** (DEC-083,
  2026-11-18 ; sources de la version embarquée lues dans le registre local, `libmimalloc-sys`
  0.1.49 et `mimalloc` 0.1.52). Quatre voies, de la plus sûre à la moins sûre :

  | Voie | Ce qu'elle fait | Sans `unsafe` chez nous ? | Ce qui manque pour la prendre |
  |------|-----------------|:---:|-------------------------------|
  | **délai de purge à zéro** (`purge_delay = 0`, option documentée de mimalloc : https://microsoft.github.io/mimalloc/environment.html) | mimalloc purge à chaque libération d'une page au lieu d'attendre (« purge directly », `mi_arena_schedule_purge` dans `arena.c`) | **oui**, si la variable `MIMALLOC_PURGE_DELAY=0` est posée **avant** le lancement du processus : mimalloc lit ses options au chargement (`_mi_options_init`, appelé par `init.c`) ; le moteur ne peut pas la poser lui-même (`std::env::set_var` est `unsafe` en édition 2024, et arriverait trop tard) ; pas de défaut changeable à la compilation (dans `options.c`, la valeur 1 000 est écrite telle quelle, sans macro `MI_DEFAULT_…`, et le script de build de `libmimalloc-sys` ne transmet pas de définition) ; `mi_option_set` existe, mais seulement dans un bloc `extern "C"` de `libmimalloc-sys` (`src/extended.rs`), donc `unsafe`, et la crate `mimalloc` ne l'offre pas. Qui la pose : l'outil `t3dd` qui lance le jeu et l'éditeur ; dans un jeu livré pour macOS, la clé `LSEnvironment` de l'`Info.plist` (documentation d'Apple archivée : seulement pour une application lancée par les services de lancement, https://developer.apple.com/library/watchos/documentation/General/Reference/InfoPlistKeyReference/Articles/LaunchServicesKeys.html ; `[à vérifier]` sur macOS 27) ; à défaut, le programme se relance lui-même avec la variable (`std::process::Command::env`, sûr ; un lancement de plus, 2,65 ms mesurés par A6) | son **coût** : rendre à chaque page libérée est ce que snmalloc paie sur A3 (2,3 à 2,8 fois plus lent sur un tampon de 64 Mio) ; probable pour mimalloc, **non mesuré** ; et elle vaut tout le temps, pas seulement au moment choisi |
  | **coup de pouce** | le service mémoire prend puis rend un grand bloc une fois le délai passé, pour qu'une page se libère et que la purge parte | **oui**, sans dépendance | repose sur un fonctionnement interne de mimalloc (§6.4 plus haut), qu'une version suivante peut changer ; **non mesuré** |
  | **`mi_collect(true)` par une crate-frontière à nous** | demande à mimalloc de tout rendre, au moment choisi ; la voie que donnent sa documentation et son mainteneur (https://github.com/microsoft/mimalloc/issues/351) | non : un appel C, sans argument pointeur ni précondition, dans une crate-frontière d'une ligne | n'est admise (DEC-083) que si les deux voies sûres échouent à la mesure ; ce que l'appel rend sous macOS n'est **pas mesuré** |
  | **`brk_alloc`** 0.13.0 (`collect()`, une fonction sûre qui appelle `mi_collect(true)` ; https://docs.rs/brk_alloc/latest/src/brk_alloc/lib.rs.html) | la même chose, l'`unsafe` restant dans la bibliothèque | oui | **à vérifier** : licence lue sur docs.rs seulement (MIT), chaîne et options de `mimalloc` qu'elle active non contrôlées, absente du registre local, `cargo deny` non passé ; publiée le 2026-10-30, petite, peu employée, liée à un autre projet : la règle 07 veut une bibliothèque éprouvée, elle ne l'est pas |

  **En attendant la mesure, rien n'est forcé** : aucune dépendance ni crate-frontière de
  plus, et la limite est dite par `memory.status`. Ce que chaque voie demande à la surface
  de commande et aux réglages est déclaré dès maintenant (§9) : la portée
  `allocator` de `memory.trim`, `memory.release.on`, `memory.allocator.purge_delay_ms`,
  `memory.release.nudge_bytes` et `memory.release.nudge_delay_ms`. **À trancher par la mesure**
  (point C-M4 du §13, DEC-223) : L3 écrit les deux voies sûres derrière ces réglages, aux défauts
  qui ne forcent rien (`memory.release.on = never`, délai de purge de 1 000 ms) ; le complément 2
  de `prep-memoire` dira laquelle prendre, et la prendre sera un changement de valeur.

### 6.5 Des compteurs par étiquette, livrés, sans coût sur le chemin chaud

- Un module déclare ses étiquettes à l'étape `declare` (`ecs.tables`, `render.frame`…) ;
  chacune a un `MemoryAccount` sur 16 bits.
- Les compteurs ne bougent que sur un **événement de bloc** : une arène prend ou rend un
  bloc, un pool grandit ou rend un bloc, un `FrameBuffer` ou un `RetainedVec` change de
  capacité. Une allocation dans une arène, une insertion dans un pool qui a la place, un
  `push` sous le plus haut niveau ne touchent à aucun compteur. En régime établi, le chemin
  chaud n'a donc **aucune** opération de comptage : c'est ce que le test du §12 vérifie.
- L'occupation d'une arène pendant une étape se relève une fois, à sa remise à zéro (une
  lecture), pour tenir son plus haut niveau.
- Les compteurs existent dans tous les builds, livré compris (EX-7). Le tas global non
  étiqueté se lit par différence avec le résident.
- Un nom déjà déclaré se retrouve en une seule recherche, sans parcourir les étiquettes.
  L'index des noms vit sous le verrou des déclarations, hors de l'image. Il prend la table de
  hachage de la bibliothèque standard, car `t3dd_collections` dépend de `t3dd_alloc`. L'essai
  `a_declaration_reads_no_name_of_the_declared_tags` le prouve : il compte les lectures du nom
  d'une étiquette. Le champ `name` n'est lu qu'à un seul endroit, `TagCounters::name()`, et c'est
  là que le compteur est placé ; une seconde lecture du champ échapperait au compteur.

Ce que ce suivi ne fait pas, et pourquoi : il ne compte pas chaque allocation du tas global
par étiquette. Il le faudrait pour attribuer une allocation isolée ; ce serait une
enveloppe de l'allocateur global (un `unsafe` à nous) et un coût sur chaque allocation,
exactement le défaut relevé chez l'app de référence (`MEM-F5`). Comme le chemin chaud n'alloue rien,
l'attribution par bloc suffit (§11).

### 6.6 Budget

| Chemin | Allocations du tas global par frame, régime établi | Opérations sur les compteurs par frame |
|--------|:---:|:---:|
| systèmes chauds, données de tâche, écriture du journal, pools dans leur capacité | 0 | 0 |
| service : pression et mémoire permise | aucune dans le graphe de frame ; la lecture par `sysctl` (et, sous Linux et Windows, par `sysinfo` ou `std::fs`) alloue, une fois par intervalle, sur le thread de service. **Mesuré sur macOS** (`prep-memoire` Q-D2, §12) : 4 allocations et 1 réallocation par lecture, 29 à 37 octets selon le compteur, pour 1,66 µs. **Remplacé sous les systèmes d'Apple par le amendement [`045-la-pression-des-systemes-d-apple-sans-allocation-le-signal`](amendements/045-la-pression-des-systemes-d-apple-sans-allocation-le-signal.md) (DEC-311)** : 0 allocation et aucun appel au système par lecture au niveau Normal ; sous pression, une relecture de la clé par passage lent (2 allocations) ; la fonction de rappel du système n'alloue rien | 0 |
| service : vidage du journal | 0 (historique borné, alloué au démarrage) | 0 |
| commande `memory.trim` | hors frame, au point de service | quelques-unes par bloc rendu |

Quand rien ne change, ce socle ne fait rien : une arène inutilisée ne coûte qu'une
comparaison à la fin de l'étape, aucun compteur ne bouge, un journal vide ne coûte qu'une
lecture atomique par anneau à chaque point de service, et au repos ce socle ne réveille le
processus que 0,1 fois par seconde (la lecture de la pression, §6.4) (D16).

### 6.7 Seconde passe : allocateur par cible, gros blocs directs, pré-chauffage, grandes pages (DEC-153, DEC-154)

L'étude `docs/specs/000-etudes/003-core-memoire-conteneurs/etudes/etude-p1-socle-memoire.md` (§2, §4, recommandations 1 à 4 et 10) et les
décisions DEC-153 et DEC-154 ajoutent quatre choses à la mémoire. Aucune ne touche le chemin chaud ;
chacune a sa mesure.

**L'allocateur se choisit par cible (DEC-153, T-CPU-3 amendé).** Sur les téléphones et les
tablettes qui ont le marquage matériel de la mémoire (Pixel 8 et suivants, iPhone 17 d'après
l'étude, §2.1), l'allocateur du système s'en sert, et un allocateur de remplacement le contourne :
le mainteneur choisit la protection. Le réglage `memory.allocator` (`auto`, `mimalloc`, `mimalloc_v2`, `system` ;
portée projet et plateforme ; prise d'effet `build`) vaut `auto` : **l'allocateur du système sous
iOS, iPadOS et Android, mimalloc ailleurs**. `install_engine_allocator!` reste la seule ligne qui
installe un allocateur ; elle **reçoit le choix** en argument (`install_engine_allocator!(auto)`,
`(mimalloc)`, `(mimalloc_v2)` ou `(system)`), et `auto` se déplie en un choix par `cfg(target_os)` ;
`project.module.generate` l'écrit dans `engine_modules.rs` avec le choix du projet pour la cible, la marque de construction le porte (§3.6) et `memory.info` le rend. Un
banc sur un vrai téléphone publiera l'écart de vitesse dès qu'un appareil existe ; il ne change pas
le défaut sans une nouvelle décision. Test : `allocator_line_follows_target` (§12).

**mimalloc à la dernière 3.x publiée (DEC-154).** `core-L0` prend la version de la crate
`mimalloc` qui embarque la plus récente 3.x (au moins 3.4.1, qui corrige les nœuds mémoire et les
blocs de plus de 4 Gio, d'après l'étude, §2.1) et refait `cargo deny` ; s'il n'en existe pas encore,
il garde 3.3.2 et le dit. Le complément B1 de `prep-memoire` (A1 à A3 et A5 avec les deux versions,
machine au calme) publie l'écart ; une perte au-delà du bruit revient au mainteneur. Si `core-L0` prend
une version plus récente, le complément 2 (Q-A3 bis, le retour au système, §6.4) se rejoue avec les
deux versions (recommandation de la fiche, retenue).

**Les gros blocs d'octets rendus au système, sans `unsafe` (T-CPU-9, MUST).** Mesuré, mimalloc 3
ne rend rien tant qu'aucune page ne se libère (§6.4, question 11). Pour les gros tampons faits de
**types simples** (des octets ou des types `bytemuck::Pod` : les voies de publication de
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, l'historique du journal, les tampons de copie), un `DirectBuffer<T>` prend sa mémoire
directement au système, par une mémoire anonyme de `memmap2` (`MmapMut::map_anon`, fonction sûre,
lue sur docs.rs, version 0.9.12, le 2026-11-18), et la vue typée par `bytemuck` (sûre parce que `T`
est `Pod`). Il la **rend au système à sa destruction** ou à l'étape `trim` de son propriétaire : un
retour sûr et prévisible, sans dépendre d'un fonctionnement interne de l'allocateur. Seuil :
`memory.block.direct_min_bytes` ; en dessous, un `FrameBuffer` ordinaire. **Limite écrite** : un
`Pool<T>` d'un type quelconque ne peut pas vivre dans un tel bloc sans `unsafe` (il faudrait
implémenter le trait d'allocateur, que Rust marque `unsafe`) ; les pools restent sur l'allocateur
global, et leur retour suit les voies de la question 11 (§6.4). **Mesuré d'abord** par B3 (étude,
§6) : allouer et libérer 1, 4, 16 et 64 Mio, empreinte lue par `/usr/bin/footprint`, temps par
appel ; règle : retenu si au moins 90 % de la mémoire est rendue et le coût dans le bruit du banc
d'allocation courant ; **« dans le bruit » se lit sur un cycle complet** (prendre, toucher, rendre) face au
même tampon pris à mimalloc, et la taille à partir de laquelle le bloc direct gagne, si elle existe,
devient la donnée du défaut de `memory.block.direct_min_bytes` (recommandation de la fiche du banc,
retenue). Sinon, `DirectBuffer` garde son interface et prend un `Vec` dessous : ses
utilisateurs ne changent pas. **À trancher par la mesure** (point C-M6 du §13, DEC-223) : le
défaut en attendant est le bloc direct au-dessus du seuil ; L3 écrit les deux dessous, et
`memory.block.direct_min_bytes = never` met tout tampon sur un `Vec`, si bien que la décision de
B3 est un changement de valeur. Tout `unsafe` pour cela n'est envisagé qu'après cette mesure et la
recherche écrite de DEC-083.

**Le pré-chauffage (T-CPU-10).** Un défaut de page dans les premières frames est un pic que rien
n'annonce. Le réglage `memory.prefault` (`off`, `arenas`, `arenas_and_pools` ; défaut
`arenas_and_pools`) fait **toucher les pages au chargement, par le thread qui s'en servira** :
chaque worker écrit, à sa création, la taille initiale de son arène puis la remet à zéro (deux
appels de bumpalo, sûrs) ; le propriétaire d'un pool écrit son premier bloc ; un `DirectBuffer`
est écrit par son propriétaire, et sous Linux il reçoit en plus le conseil « remplir pour écrire »
(`memmap2::Advice::PopulateWrite`, noyau 5.14 et suivants, sûr). Toucher par son propre thread
place aussi la page sur le nœud mémoire de ce thread (politique par défaut sous Linux, §3.14).
Mesure : B2, partie de `bench/alloc-frame` (`core-L9`) : défauts de page comptés sur 300 frames
(bloc `process` du rapport de mimalloc), avec et sans ; règle (DEC-194) : la décision se prend **plateforme par plateforme** ; le défaut ne passe à `off`
que sur la plateforme où B2 montre un gain dans le bruit, et reste allumé ailleurs, y compris là où B2
n'a pas encore tourné (le défaut du réglage est donc une règle sur le fait `os`).

**Les grandes pages, en réglage éteint (T-CPU-7 amendé, DEC-154).** `memory.huge_pages` (`off`,
`on` ; défaut `off`). Allumé : sous Linux, le conseil `HugePage` sur les `DirectBuffer` alignés sur
2 Mio (la réservation prend 2 Mio de plus d'adresses, jamais de mémoire résidente, pour s'aligner) ;
sous Windows, les pages larges de mimalloc, que demande ce qui lance le processus (la variable
d'environnement, comme le délai de purge de §6.4) et qui exigent un droit du système ; sous macOS,
iOS et Android, refusé avec sa raison (`memory.huge_pages_unavailable`). Ce que la machine de
mesure ne peut pas tester s'exécute en CI (T-CPU-16) : les règles du socle sur des pages de 4, 16
et 64 Kio, par des faits fournis ; l'appel du conseil sous Linux (accepté, ou refusé et dit).

**Le handle compact** (T-CPU-11) : réservé (§3.3) ; `bench/pool` mesure un témoin de 32 bits face à
notre handle de 64 bits (B6 : lecture et parcours à 1 024, 65 536 et 1 048 576 emplacements, objets
de 16, 64 et 256 octets) ; s'il gagne au-delà du bruit sur un cas sans en perdre un autre, un
amendement l'ajoute à `t3dd_base` et à `Pool<T>` ; s'il gagne sur certains cas et perd sur
d'autres, on combine avant de choisir (DEC-130) : un handle compact au choix par pool, comme la
forme à plat (`memory.pool.layout`). **À trancher par la mesure** (point C-M8 du §13) : en
attendant, le handle de 64 bits, seul.

