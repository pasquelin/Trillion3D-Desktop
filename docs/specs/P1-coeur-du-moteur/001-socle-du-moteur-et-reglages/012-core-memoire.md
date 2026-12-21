# core — 6. Mémoire … 6.7 Seconde passe : allocateur par cible, gros blocs directs, pré-chauffage, grandes pages (DEC-153, DEC-154) (partie 1/2)
Index : [core.md](001-core-sommaire-et-validation.md)

## 6. Mémoire

### 6.1 Une durée de vie, un type

| Durée de vie | Type | Allocateur dessous | Fin de vie | Sur le chemin chaud |
|--------------|------|--------------------|-----------|:---:|
| une tâche | `TaskScratch<'t>` : `&'t T`, `&'t [T]`, `ScratchVec<'t, T>` | l'arène (bumpalo) du worker qui exécute la tâche | remise à zéro en bloc par le worker à la fin de l'étape ; le compilateur refuse qu'une référence survive à la tâche | oui |
| une frame en vol, à travers les étages, ou jusqu'à la frontière de commandes | `FrameBuffer<T>`, porté par l'emplacement de frame ou par le producteur | tas, capacité gardée | `recycle` quand son propriétaire le réutilise : longueur à zéro, capacité gardée | oui |
| un objet du jeu | `Pool<T>` + handle typé | tas, blocs de taille fixe (§6.2) | l'emplacement retourne à la liste libre, génération + 1 | oui (insertion et retrait sans allocation tant qu'un bloc a de la place) |
| durable, chargé | types de la bibliothèque standard, `RetainedVec<T>`, `FastMap` | tas | à la destruction | **non** : interdit dans une frame en régime établi, C-2 le prouve |

**Le contrat des arènes, essai à l'appui.** Ce contrat est remis tel quel à l'architecte de
`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`. Il a été **compilé** le 2026-11-17 dans un projet d'essai hors du dépôt
(édition 2024, toolchain 1.99.1, `unsafe_code = "forbid"`, `bumpalo` 3.20.4, `rayon`
1.12.0) :

| Essai | Résultat |
|-------|----------|
| A. Bibliothèque standard seule : threads de travail **persistants** ; la boucle de chaque worker possède son `Bump` ; chaque tâche (`for<'t> FnOnce(&TaskScratch<'t>)`) reçoit un emprunt de l'arène pour la durée de son exécution ; à la fin de l'étape, la boucle fait `reset()` | **compile et tourne** ; une tâche qui tente de garder une référence de l'arène après son exécution est **refusée** à la compilation (E0521) |
| Prêter à un thread persistant un emprunt de l'arène qui dure toute l'étape (`&mut Bump` envoyé à un thread non borné) | **refusé** (E0597, E0499) : un thread persistant ne peut recevoir qu'une donnée `'static` |
| B. `rayon::scope` : une arène par voie, prêtée `&'scope mut` à **une** tâche de la portée ; ce qu'elle y alloue est passé, en lecture, à d'autres tâches de la même portée, sur d'autres threads | **compile et tourne** ; mais seule la tâche qui tient l'arène peut y allouer |
| Deux tâches d'une portée qui allouent dans la même arène | **refusé** (E0277) : `Bump` n'est pas `Sync` |
| C. `rayon` + arène locale au thread (`thread_local!` + `RefCell`), remise à zéro sur chaque thread par `rayon::broadcast` | **compile et tourne** ; la donnée est bornée à la fermeture qui l'emprunte, donc à la tâche |

Le contrat a donc deux niveaux :

- **(a) Toujours exprimable : une arène de tâche.** La boucle de chaque worker possède son
  `WorkerArena` et la prête à chaque tâche qu'elle exécute (`TaskScratch<'t>`). Une donnée de
  travail vit le temps de la tâche. Quand la boucle passe à une tâche d'une étape nouvelle
  (une lecture atomique du numéro d'étape publié par l'orchestrateur), elle remet son arène à
  zéro, avec accès exclusif. **Coût : aucun verrou, aucune opération atomique par
  allocation**, une lecture atomique par tâche pour le numéro d'étape. C'est la forme A de
  l'essai ; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` la retient : `t3dd_tasks` possède la boucle de ses workers et
  honore ce niveau (son §3.16). (La forme C, arène locale au thread, ne servirait qu'avec une
  bibliothèque qui ne laisse pas posséder la boucle ; elle n'est pas retenue.)
- **(b) Le partage entre tâches d'une même étape : non offert.** L'essai B montre qu'il ne
  serait exprimable que par une **portée** dont une tâche tient l'arène d'une voie ;
  `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ne l'offre pas (son §3.16), c'est un fait. Ce qui le remplace : **une
  donnée qui doit passer d'une tâche à une autre va dans un `FrameBuffer`** possédé par la
  tâche ou le système qui la produit, ou par l'emplacement de frame, à capacité gardée,
  sans allocation en régime établi.

Ce que ce contrat **n'est pas** : « aucun verrou » au sens où une bibliothèque d'arènes
partagées le promettrait. `bumpalo-herd` et la réserve de `bump-scope` prennent un verrou de
la bibliothèque standard à chaque prise d'arène (lu dans leur source le 2026-11-17) : un
verrou non disputé par worker et par étape reste un verrou sur le chemin d'une frame
(`07-conventions-rust.md`) ; elles restent des témoins de mesure (`prep-memoire`, partie B),
pas une solution.

**L'appel interne d'une commande par un système** (`DeferredWriter::send`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8 ; le
nom `CommandSender` des premières écritures est retiré) : ses arguments vivent
jusqu'à la frontière de commandes, au-delà de la tâche. Ils voyagent dans le
**`DeferredWriter` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`**, avec la même clé d'ordre que les changements différés (rang
du système, rang de bloc, ligne, rang de l'enregistrement) : un seul mécanisme, un seul ordre
déterministe, des tampons à capacité gardée, zéro allocation en régime établi (tour d'accord
final, point 5). Un système ne peut pas envoyer une écriture de réglage : refus nommé
(question 6 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, tranchée par le mainteneur : le code du jeu ne change pas un
réglage en pleine partie, DEC-108).

Ce qui fait défaut chez l'app de référence et ce qui le remplace : une pile mémoire dont une donnée
peut survivre à sa marque sans que rien ne le voie (`MEM-F6`, CL-12) ; ici c'est une erreur
de compilation.

### 6.2 Rien ne dépend de « la bonne opération »

Chez l'app de référence le sort d'un tableau réutilisé dépend de l'opération employée (`MEM-F2`, CL-4).
Ici, les conteneurs de frame et les conteneurs gardés **n'ont qu'une opération pour se
vider**, `recycle`, qui garde la capacité. Aucun seuil de rétrécissement, aucune opération
qui libère par effet de bord. La capacité ne baisse que par `release_capacity`, que seule
l'étape `trim` de son propriétaire appelle (§6.4), avec la politique écrite dans les
réglages.

Une arène garde, après remise à zéro, la taille de son régime : bumpalo garde son dernier
bloc, le plus grand (lu dans `Bump::reset`, version 3.20.4) ; la taille initiale de chaque
arène est un réglage, arrondie au multiple de la page. Après échauffement, une tâche ne
demande donc plus rien au tas global, quelle que soit la taille de ses données (EX-13).

**Le pool est fait de blocs.** Un `Pool<T>` est une table de blocs de taille fixe
(`slots_per_block`, une puissance de deux, au moins `memory.pool.min_slots_per_block`, tirée
de `memory.pool.default_block_bytes` ; l'allocation du bloc s'arrondit à la page,
amendement [`007-ce-que-core-l3-et-son-premier-tour-de-relecture-ont-trouve`](amendements/007-ce-que-core-l3-et-son-premier-tour-de-relecture-ont-trouve.md) point 4). La table des blocs ne contient que des pointeurs : elle est réservée pour
`initial_blocks` à la création et double quand elle est pleine — une copie de pointeurs, les
objets ne bougent jamais. Un handle donne le bloc par décalage et l'emplacement par masque.
Le nombre maximal de blocs vient du réglage `memory.pool.max_bytes` (à clé par pool), dont le
défaut est une règle : le budget mémoire du processus (`memory.budget_bytes`) ; aucun pool n'a
donc de plafond en dur. `initial_blocks` vient du propriétaire : la capacité qu'il sait
nécessaire au chargement (le nombre d'objets d'une scène, par exemple), au moins un bloc ; ce
n'est pas une valeur de comportement, c'est une donnée de son contenu.

| Forme | Grandir | Rendre au système | Lire |
|-------|---------|-------------------|------|
| à plat (`Vec` unique ; **choix par pool**, `Refuse` seulement, depuis Q-C2) | réallouer et **déplacer tous les objets** : un pic au milieu d'une frame (D15), d'où la capacité fixée à la création | impossible par morceau | un accès |
| **par blocs (retenue)** | **une allocation d'un bloc**, aucun déplacement | un bloc entièrement libre se rend ; les générations de ses emplacements sont gardées à part (4 octets par emplacement), pour qu'aucun handle périmé ne redevienne valide | un accès de plus (la table des blocs, petite, reste dans le cache) |

Les deux politiques, une fois le pool plein :

| Politique | Pool plein, sous `max_blocks` | Pool plein, à `max_blocks` |
|-----------|-------------------------------|-----------------------------|
| `Refuse` (capacité fixée au chargement) | `PoolFull` : le pool ne grandit **jamais** après sa création ; sa capacité est `initial_blocks` | `PoolFull` |
| `GrowAndReport` | **une allocation d'un bloc** (`slots_per_block × taille de T`, arrondie à la page), et, quand la table de pointeurs est pleine, sa copie au double ; comptées par C-2 et donc visibles ; un avertissement au journal ; une croissance comptée dans `memory.pool.list` | `PoolFull`, et une erreur au journal (`memory.pool_full`) qui nomme le pool et son plafond |

Le défaut est un réglage par module (`memory.pool.default_overflow`).

**Ce que la mesure a tranché** (`prep-memoire` partie C, §12 « Résultats de `prep-memoire` » ;
machine chargée ; éléments de 16, 64 et 256 octets, pools de 1 024, 65 536 et 1 048 576
emplacements).

- **Q-C2, blocs ou à plat.** Les blocs coûtent à la lecture quand le pool tient dans le cache :
  à 1 024 emplacements, une lecture par handle valide prend 33 à 41 % de plus que la forme à
  plat (1,21 contre 0,86 ns à 16 octets ; 2,01 contre 1,51 ns à 256), et le parcours 12 à 65 %
  de plus, hors du bruit ; au-delà du cache (65 536 et 1 048 576), la lecture est dans le
  bruit, et le parcours aussi sauf trois cas hors du bruit : 55 % plus lent à 16 octets et
  1 048 576 emplacements, 7 et 5 % à 65 536 emplacements (16 et 64 octets, sous 10 %). En
  échange, **la pire insertion qui fait grandir** reste de l'ordre de la dizaine de
  microsecondes par blocs (9,5 à 11,0 µs pour 1 048 576 emplacements, selon la taille des
  objets) quand la forme à plat déplace tout : **0,44 ms, 1,12 ms et 3,24 ms** (16, 64 et 256
  octets ; à 64 octets l'écart est dans le bruit, la forme à plat dispersant de 1,6 ms).
  Chaque forme gagne donc sur un point au-delà du bruit : **on combine** (DEC-130, qui remplace
  le seuil de 10 % de la première règle et donne le même résultat). Les blocs restent la forme
  par défaut (seuls à grandir sans pic, D15, et à rendre un bloc), et
  **la forme à plat devient un choix par pool** (`PoolLayout::Flat`, réglage
  `memory.pool.layout`, §9), seulement avec `Refuse` et une capacité réservée au chargement :
  aucune croissance possible pendant le jeu. Elle sert un pool petit et chaud dont le
  propriétaire connaît la taille. **Une forme à plat demandée avec `GrowAndReport`** (le défaut
  de `memory.pool.default_overflow`) n'est jamais corrigée en silence (REG-14) : `Pool::new`
  la refuse avec le code `memory.pool_layout_needs_refuse`, qui nomme le pool, les deux
  réglages et la valeur à poser (`refuse`), et l'écriture de `memory.pool.layout = flat` pour un
  pool dont le débordement effectif est `grow_and_report` est refusée par le registre avec le
  même message (combinaison invalide détectée et expliquée, REG-6). Une seule taille de bloc a été mesurée (64 Kio) : le facteur
  de `memory.pool.default_block_bytes` reste à mesurer.
- **Q-C1, chez nous ou `slotmap`.** Face à `SlotMap`, le témoin à plat écrit en Rust sûr lit
  aussi vite partout, sauf sur trois cas où il est **33 à 34 % plus lent**, hors du bruit (64 et
  256 octets à 1 048 576 emplacements : 14,85 contre 11,06 ns et 15,88 contre 11,95 ns ; 256
  octets à 1 024 : 1,51 contre 1,12 ns, un petit pool). Par un **handle périmé** dont
  l'emplacement a resservi, `SlotMap` répond plus vite, hors du bruit, dans 8 cas sur 9, de 1,2
  à 2,1 fois (64 octets à 65 536 emplacements : 0,73 contre 1,49 ns ; 256 octets à 1 048 576 :
  4,75 contre 8,15 ns) ; par un handle périmé sur un emplacement libre, le témoin est plus
  rapide à 1 024 emplacements et dans le bruit ailleurs. Le témoin **parcourt 1,2 à 7,7 fois
  plus vite** partout. Face à `DenseSlotMap`, il lit aussi vite par un handle valide (plus vite
  à 16 octets et 1 048 576), moins vite par un handle périmé, parcourt jusqu'à 3,7 fois moins
  vite, et `DenseSlotMap` retire 2 à 9 fois moins vite. **Tranché par
  le mainteneur** (question 12, DEC-129, lu avec DEC-130) : chaque option gagne sur un point,
  donc on garde la plus rapide là où elle l'est et on reprend l'idée de l'autre. **Les deux
  formes du pool sont écrites chez nous en Rust sûr** ; `slotmap` n'est pas une dépendance du
  moteur. Les retards lisibles de notre forme se corrigent au lot L3, en reprenant au besoin
  l'idée de `slotmap` : sa génération dit aussi si l'emplacement est pris (impaire : pris ;
  lu dans `src/basic.rs` de `slotmap` 1.1.1, `Slot::occupied`), si bien qu'une lecture, valide
  ou périmée, ne compare qu'un mot. Ce qu'on ne reprend pas : le recouvrement de la valeur et
  du lien vers l'emplacement libre suivant par une `union`, impossible sans `unsafe`. Aucune
  ligne de son code n'est reprise ; c'est une piste, que `bench/pool` jugera. Puis ce banc (L9) compare notre pool à `SlotMap` et à `DenseSlotMap`, opération par
  opération (celles de la partie C de `prep-memoire`) : **aucune opération ne doit rester plus
  lente que `slotmap` au-delà du bruit** ; s'il en reste une, elle se corrige encore, par
  amendement si la forme doit changer. Notre avance au parcours (1,2 à 7,7 fois) ne doit pas
  être perdue en route : le même banc la suit.

### 6.3 La machine : ce qui se lit, ce qui se fixe à la compilation (DEC-105)

Le moteur ne suppose jamais la machine sur laquelle il tourne (DEC-105). Ce socle lit ce qu'il
peut, **une seule fois**, et le passe à ceux qui en ont besoin ; il ne garde en constante que
ce qui ne peut pas être autrement, et le vérifie.

| Grandeur | Comment le moteur la connaît | Exemple : la machine de mesure (M2 Max, relu le 2026-11-17) | Ce qu'elle change |
|----------|------------------------------|----------------------------------------------------------------|-------------------|
| taille de page | **lue au démarrage** par `t3dd_alloc` (voies de lecture par système : tableau ci-dessous) | 16 Kio | toute taille de bloc d'arène et de pool est un multiple de la page lue, jamais de 4 Kio supposés ; la plus petite arène coûte une page dès son premier octet (CL-2) |
| ligne de cache | **lue au démarrage** par `t3dd_alloc` (tableau ci-dessous) | 128 octets | l'alignement de `CacheAligned<T>` est une **constante de compilation par cible**, parce qu'un alignement de type ne peut pas varier à l'exécution : 128 octets sur `aarch64` et `x86_64` (sur x86, deux lignes de 64 se chargent par paire). Au démarrage, si la ligne lue dépasse la constante, le moteur le journalise (avertissement nommé, code `memory.cache_line_larger`) et `memory.status` le dit : le moteur reste correct, seul le faux partage peut revenir. Sur une cible absente du tableau des constantes, la valeur prise est la plus grande connue (128) : un alignement trop grand coûte de la place, jamais de justesse |
| les deux, pour l'ordonnanceur | **une seule lecture**, par `t3dd_alloc`, passée à `read_topology(line_bytes, page_bytes)` (`ordonnanceur.md` §3.3) | — | aucune crate ne relit ces clés de son côté |
| **mémoire** | deux faits (accord avec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` `0ccf7b2`, §3.6) : `memory.total_bytes`, la mémoire physique, lue une fois ; **`memory.allowed_bytes`**, la mémoire que **le processus** a le droit d'utiliser : la plus petite de la mémoire physique et de la limite posée au processus (groupe de contrôle sous Linux ; objet de tâche sous Windows : non lisible sans `unsafe` en P1, ci-dessous ; sous macOS, aucune limite par processus exposée, donc la mémoire physique). `memory.allowed_bytes` est lue au démarrage avec les autres, puis **relue à l'intervalle de la pression**, dans la même tâche de service (§6.4) : une limite de conteneur peut changer en marche | 96 Gio, permise = physique | **toute règle « par Gio » lit `memory.allowed_bytes`, jamais la mémoire physique** : le budget des anneaux du journal (§3.5), le plafond des pools (§6.2), les seuils de pression dérivés (§6.4), le journal de structure de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`. Quand elle change en marche, la façade pousse le fait au registre (`setting.fact.changed`), les règles se réévaluent, et chaque propriétaire applique la nouvelle valeur à ce qu'il crée ensuite (un nouvel anneau, un nouveau bloc) ; rien d'existant n'est coupé : le vidage des caches (§6.4) est la seule réponse à une baisse |
| niveaux de cœurs, nombre de cœurs, caches par niveau | lus par `t3dd_topology` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), pour **un, deux, trois niveaux ou plus**, et pour les seuls cœurs que le processus a le droit d'utiliser ; relus quand le matériel disponible change | deux niveaux (8 + 4), L2 de 16 Mio par groupe de 4 cœurs performance, aucun cache de niveau 3 annoncé | les arènes sont **une par worker**, quel que soit leur nombre ; un worker ajouté en marche reçoit la sienne à sa création, un worker retiré rend la sienne à sa fin (étiquette `memory.arenas`) |
| grandes pages | aucune pour un programme sur Apple Silicon : les demandes de pages de 2 Mio y échouent (forum des développeurs Apple, https://developer.apple.com/forums/thread/713579, lu le 2026-11-17) | aucune | T-CPU-7 : « spécifiée seulement » ici ; sur Linux et Windows, mimalloc sait les demander, le design qui les visera (P4) le mesurera ; depuis la seconde passe, un réglage éteint par défaut, ses chemins par système et ses tests de CI : §6.7 (DEC-154) |

**Les voies de lecture, par grandeur et par système** (DEC-083 : rien ici ne demande `unsafe` ;
recherche du 2026-11-17, bibliothèques et licences en §10). macOS est mesuré sur la machine de
référence ; **Linux et Windows sont conçus, non mesurés** : la CI compile et exécute ces
lectures, aucun chiffre n'en sort (DEC-105, point 4). **amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md) (DEC-148)** : la première
colonne vaut pour **tous les systèmes d'Apple que `sysctl` porte** (macOS, iOS et iPadOS, tvOS,
visionOS : README et `src/lib.rs` de `sysctl` 0.7.1, lus le 2026-11-19 ; le noyau est le même), la
deuxième pour **Linux et Android** (même noyau : `page_size` lit la page par l'interface POSIX
sur tout Unix, `src/lib.rs` de `page_size` 0.6.0 ; `sysinfo` 0.40.4 nomme Android parmi ses
systèmes et le lit par son code Linux, README et `src/unix/mod.rs`, lus le 2026-11-19). Les
lectures d'iOS, d'iPadOS et d'Android sont **conçues, non mesurées** ; la CI les compile (étape
`mobile-targets`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.17). Deux points restent `[à vérifier sur un appareil]` :
la clé de pression de la première colonne, lisible ou non par une application d'iOS dans son bac
à sable, et le fichier de pression du noyau, lisible ou non par une application d'Android.
Illisible sous Android, la règle de la mémoire disponible (`sysinfo`) prend le relais, comme sous
Linux sans ce fichier ; illisible sous iOS, la pression reste lue comme normale, le fait est
marqué absent avec sa raison, et `memory.status` le dit.

| Grandeur | macOS, iOS, iPadOS (`sysctl`) | Linux, Android | Windows |
|----------|-------|-------|---------|
| page | `sysctl` 0.7.1 : `hw.pagesize` | `page_size` 0.6.0 (interface sûre) | `page_size` 0.6.0 |
| ligne de cache | `sysctl` : `hw.cachelinesize` | fichier du noyau `/sys/devices/system/cpu/cpu0/cache/index0/coherency_line_size`, lu par `std::fs` ; à défaut, sur x86-64, `raw-cpuid` 11.6.0 (taille de ligne de l'instruction d'identification) | x86-64 : `raw-cpuid` 11.6.0 ; **aarch64 : non lue** (aucune interface sûre trouvée), constante de la cible (128) et `memory.status` le dit |
| mémoire physique | `sysctl` : `hw.memsize` | `sysinfo` 0.40.4, option `system` : `System::total_memory` | `sysinfo` : `System::total_memory` |
| mémoire permise | = physique (aucune limite par processus exposée) | la limite du groupe de contrôle **prouvé être celui du processus** (v1 : `memory.limit_in_bytes` ; v2 : `memory.max` ; la plus petite limite en remontant la hiérarchie ; https://docs.kernel.org/admin-guide/cgroup-v2.html), lue par `std::fs`, puis le plus petit avec la physique. `sysinfo` 0.40.4 (`Process::cgroup_limits`) n'est plus employé : il prend le dossier que nomme le premier montage, sans vérifier que ce dossier liste le processus, et ne trouve pas un groupe que les noms ne désignent pas (lu dans sa source, `src/unix/linux/cgroup.rs`, le 2026-12-19). Une limite inconnue est dite, avec sa cause | **= physique en P1**, et `memory.status` le dit : la limite d'un objet de tâche ne se lit que par `QueryInformationJobObject`, `unsafe` dans `windows` et `windows-sys` ; `win32job` 2.1.0 (MIT OR Apache-2.0, interface sûre) ne sait que **créer** un objet de tâche, pas lire celui qui contient le processus (lu dans sa source, `src/job.rs`) ; `sysinfo` ne le lit pas. Le premier design qui ouvrira une crate-frontière des appels de Windows y ajoutera cette lecture, après sa propre recherche (DEC-083) |
| pression | `sysctl` : `kern.memorystatus_vm_pressure_level` (§6.4) | pression du noyau (PSI) lue par `std::fs` : le fichier `memory.pressure` du groupe de contrôle prouvé être celui du processus s'il existe, sinon `/proc/pressure/memory` (https://docs.kernel.org/accounting/psi.html) ; sans PSI, la règle de la mémoire disponible, comme sous Windows | mémoire disponible (`sysinfo` : `System::available_memory`) comparée à deux seuils dérivés de la mémoire permise (§6.4, §9) |

Si une lecture échoue, la valeur prise est la plus prudente (page 4 Kio pour les arrondis,
ligne 128, mémoire permise = physique), `MachineMemoryFacts::how_read` le note et un
avertissement le dit. Un fichier de limite absent d'un dossier présent dit que le groupe ne pose
pas de limite ; un fichier présent qui ne se lit pas, ou un dossier de groupe disparu, laisse
la limite **inconnue pour ce relevé**, jamais absente
(essai : `a_limit_file_that_does_not_read_is_not_an_absent_limit`). La limite d'un groupe
au-dessus, si elle se lit, borne encore. Si la mémoire employée par un groupe limité ne se lit
pas, la pression est dite illisible : rien ne dit ce qui reste libre.

**Un système où aucune lecture de la limite n'existe n'est pas une panne** (Windows, iOS, iPadOS,
tvOS, visionOS, le web). Le journal le dit **au niveau information, une seule fois, au
démarrage** ; `memory.status` garde la raison. L'avertissement reste pour une lecture qui échoue
(`FactOrigin::NoReading` et `FactOrigin::Fallback` ; essai :
`a_limit_this_system_has_no_reading_of_is_an_information_said_once`). Sous Windows, le même
message dit aussi que la limite du temps de processeur d'un objet de tâche n'est pas lue
(`JOBOBJECT_CPU_RATE_CONTROL_INFORMATION`, depuis Windows 8 ; elle se lit par le même appel
`unsafe` ; https://learn.microsoft.com/windows/win32/api/winnt/ns-winnt-jobobject_cpu_rate_control_information ;
essai : `windows_says_both_limits_of_a_job_object_whole`). Recherche du 2026-12-19
d'une lecture sans `unsafe` :

| Système | Ce qui existe | Pourquoi cela ne convient pas |
|---------|---------------|-------------------------------|
| Windows | `QueryInformationJobObject`, avec une poignée nulle pour l'objet de tâche du processus (https://learn.microsoft.com/windows/win32/api/jobapi2/nf-jobapi2-queryinformationjobobject) | l'appel est `unsafe` ; `win32job` 2.1.0 et `win-custody` 0.1.6 l'enveloppent, mais seulement pour un objet de tâche que le programme a créé (lu dans leurs sources, `src/job.rs`) |
| iOS et les systèmes proches | `os_proc_available_memory` (https://developer.apple.com/documentation/os/os_proc_available_memory) : la mémoire qui reste avant la limite, pas la limite | l'appel est `unsafe` ; `frust-device-info` 0.6.9 l'enveloppe, mais ne donne que ce reste : sans la mémoire employée que le système compte, il ne donne pas la limite. Cette bibliothèque a un mois et 17 téléchargements |

**Ce que les règles de ce socle donnent sur d'autres machines** (DEC-105, point 2) :

| Machine | Ce qui change |
|---------|---------------|
| très petite : 1 à 2 cœurs, un seul niveau, pages de 4 Kio, 2 à 4 Gio | une ou deux arènes de tâche, de 4 pages (16 Kio) au départ ; blocs de pool de 4 pages ; anneaux du journal créés seulement pour les threads qui écrivent, bornés par le budget du journal (§3.5) : moins de 1 Mio en tout ; aucune lecture de niveau supposée |
| très grosse : 128 à 256 threads, plusieurs niveaux, 512 Gio | une arène par worker, créée avec lui ; pas de plafond fixe du nombre d'écrivains du journal (§3.5) ; budget des anneaux borné par la mémoire permise (256 Mio) ; l'alignement reste 128 |
| conteneur étroit : hôte de 64 cœurs et 256 Gio, processus limité à 512 Mio | `memory.allowed_bytes` = 512 Mio : budget des anneaux 1 Mio (le plancher, 0,1 % donnant 0,5 Mio) ; plafond d'un pool 512 Mio ; seuils de pression dérivés de 512 Mio (§6.4), et sous Linux la pression lue est celle du groupe de contrôle, pas celle de l'hôte. Si l'orchestrateur porte la limite à 2 Gio en marche, la relecture suivante le voit : le budget passe à 2 Mio pour les anneaux créés ensuite |
| cible inconnue du tableau des constantes | alignement 128 (le plus grand connu), page et ligne lues ; si la lecture échoue, valeurs les plus prudentes (page 4 Kio pour les arrondis, ligne 128) et un avertissement |

Ce qui ne se mesure que sur la machine de mesure (le coût des arènes, du journal, des
pools, des lectures) est **conçu** pour les autres et le dit.

