# core — 6. Mémoire … 6.7 Seconde passe : allocateur par cible, gros blocs directs, pré-chauffage, grandes pages (DEC-153, DEC-154)
Index : [core.md](../core.md)

## 6. Mémoire

### 6.1 Une durée de vie, un type

| Durée de vie | Type | Allocateur dessous | Fin de vie | Sur le chemin chaud |
|--------------|------|--------------------|-----------|:---:|
| une tâche | `TaskScratch<'t>` : `&'t T`, `&'t [T]`, `ScratchVec<'t, T>` | l'arène (bumpalo) du worker qui exécute la tâche | remise à zéro en bloc par le worker à la fin de l'étape ; le compilateur refuse qu'une référence survive à la tâche | oui |
| une frame en vol, à travers les étages, ou jusqu'à la frontière de commandes | `FrameBuffer<T>`, porté par l'emplacement de frame ou par le producteur | tas, capacité gardée | `recycle` quand son propriétaire le réutilise : longueur à zéro, capacité gardée | oui |
| un objet du jeu | `Pool<T>` + handle typé | tas, blocs de taille fixe (§6.2) | l'emplacement retourne à la liste libre, génération + 1 | oui (insertion et retrait sans allocation tant qu'un bloc a de la place) |
| durable, chargé | types de la bibliothèque standard, `RetainedVec<T>`, `FastMap` | tas | à la destruction | **non** : interdit dans une frame en régime établi, C-2 le prouve |

**Le contrat des arènes, essai à l'appui.** Ce contrat est remis tel quel à l'architecte de
`ordonnanceur.md`. Il a été **compilé** le 2026-11-17 dans un projet d'essai hors du dépôt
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
  l'essai ; `ordonnanceur.md` la retient : `t3dd_tasks` possède la boucle de ses workers et
  honore ce niveau (son §3.16). (La forme C, arène locale au thread, ne servirait qu'avec une
  bibliothèque qui ne laisse pas posséder la boucle ; elle n'est pas retenue.)
- **(b) Le partage entre tâches d'une même étape : non offert.** L'essai B montre qu'il ne
  serait exprimable que par une **portée** dont une tâche tient l'arène d'une voie ;
  `ordonnanceur.md` ne l'offre pas (son §3.16), c'est un fait. Ce qui le remplace : **une
  donnée qui doit passer d'une tâche à une autre va dans un `FrameBuffer`** possédé par la
  tâche ou le système qui la produit, ou par l'emplacement de frame, à capacité gardée,
  sans allocation en régime établi.

Ce que ce contrat **n'est pas** : « aucun verrou » au sens où une bibliothèque d'arènes
partagées le promettrait. `bumpalo-herd` et la réserve de `bump-scope` prennent un verrou de
la bibliothèque standard à chaque prise d'arène (lu dans leur source le 2026-11-17) : un
verrou non disputé par worker et par étape reste un verrou sur le chemin d'une frame
(`07-conventions-rust.md`) ; elles restent des témoins de mesure (`prep-memoire`, partie B),
pas une solution.

**L'appel interne d'une commande par un système** (`DeferredWriter::send`, `ecs.md` §3.8 ; le
nom `CommandSender` des premières écritures est retiré) : ses arguments vivent
jusqu'à la frontière de commandes, au-delà de la tâche. Ils voyagent dans le
**`DeferredWriter` de `ecs.md`**, avec la même clé d'ordre que les changements différés (rang
du système, rang de bloc, ligne, rang de l'enregistrement) : un seul mécanisme, un seul ordre
déterministe, des tampons à capacité gardée, zéro allocation en régime établi (tour d'accord
final, point 5). Un système ne peut pas envoyer une écriture de réglage : refus nommé
(question 6 de `reglages.md`, tranchée par le mainteneur : le code du jeu ne change pas un
réglage en pleine partie, DEC-108).

Ce qui fait défaut chez Unreal et ce qui le remplace : une pile mémoire dont une donnée
peut survivre à sa marque sans que rien ne le voie (`MEM-F6`, CL-12) ; ici c'est une erreur
de compilation.

### 6.2 Rien ne dépend de « la bonne opération »

Chez Unreal le sort d'un tableau réutilisé dépend de l'opération employée (`MEM-F2`, CL-4).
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
amendement 8 point 4). La table des blocs ne contient que des pointeurs : elle est réservée pour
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
| **mémoire** | deux faits (accord avec `reglages.md` `0ccf7b2`, §3.6) : `memory.total_bytes`, la mémoire physique, lue une fois ; **`memory.allowed_bytes`**, la mémoire que **le processus** a le droit d'utiliser : la plus petite de la mémoire physique et de la limite posée au processus (groupe de contrôle sous Linux ; objet de tâche sous Windows : non lisible sans `unsafe` en P1, ci-dessous ; sous macOS, aucune limite par processus exposée, donc la mémoire physique). `memory.allowed_bytes` est lue au démarrage avec les autres, puis **relue à l'intervalle de la pression**, dans la même tâche de service (§6.4) : une limite de conteneur peut changer en marche | 96 Gio, permise = physique | **toute règle « par Gio » lit `memory.allowed_bytes`, jamais la mémoire physique** : le budget des anneaux du journal (§3.5), le plafond des pools (§6.2), les seuils de pression dérivés (§6.4), le journal de structure de `ecs.md`. Quand elle change en marche, la façade pousse le fait au registre (`setting.fact.changed`), les règles se réévaluent, et chaque propriétaire applique la nouvelle valeur à ce qu'il crée ensuite (un nouvel anneau, un nouveau bloc) ; rien d'existant n'est coupé : le vidage des caches (§6.4) est la seule réponse à une baisse |
| niveaux de cœurs, nombre de cœurs, caches par niveau | lus par `t3dd_topology` (`ordonnanceur.md`), pour **un, deux, trois niveaux ou plus**, et pour les seuls cœurs que le processus a le droit d'utiliser ; relus quand le matériel disponible change | deux niveaux (8 + 4), L2 de 16 Mio par groupe de 4 cœurs performance, aucun cache de niveau 3 annoncé | les arènes sont **une par worker**, quel que soit leur nombre ; un worker ajouté en marche reçoit la sienne à sa création, un worker retiré rend la sienne à sa fin (étiquette `memory.arenas`) |
| grandes pages | aucune pour un programme sur Apple Silicon : les demandes de pages de 2 Mio y échouent (forum des développeurs Apple, https://developer.apple.com/forums/thread/713579, lu le 2026-11-17) | aucune | T-CPU-7 : « spécifiée seulement » ici ; sur Linux et Windows, mimalloc sait les demander, le design qui les visera (P4) le mesurera ; depuis la seconde passe, un réglage éteint par défaut, ses chemins par système et ses tests de CI : §6.7 (DEC-154) |

**Les voies de lecture, par grandeur et par système** (DEC-083 : rien ici ne demande `unsafe` ;
recherche du 2026-11-17, bibliothèques et licences en §10). macOS est mesuré sur la machine de
référence ; **Linux et Windows sont conçus, non mesurés** : la CI compile et exécute ces
lectures, aucun chiffre n'en sort (DEC-105, point 4). **Amendement 2 (DEC-148)** : la première
colonne vaut pour **tous les systèmes d'Apple que `sysctl` porte** (macOS, iOS et iPadOS, tvOS,
visionOS : README et `src/lib.rs` de `sysctl` 0.7.1, lus le 2026-11-19 ; le noyau est le même), la
deuxième pour **Linux et Android** (même noyau : `page_size` lit la page par l'interface POSIX
sur tout Unix, `src/lib.rs` de `page_size` 0.6.0 ; `sysinfo` 0.40.4 nomme Android parmi ses
systèmes et le lit par son code Linux, README et `src/unix/mod.rs`, lus le 2026-11-19). Les
lectures d'iOS, d'iPadOS et d'Android sont **conçues, non mesurées** ; la CI les compile (étape
`mobile-targets`, `workspace.md` §15.17). Deux points restent `[à vérifier sur un appareil]` :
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
| mémoire permise | = physique (aucune limite par processus exposée) | `sysinfo` : `Process::cgroup_limits` du processus (groupes de contrôle v1 et v2, la plus petite limite en remontant la hiérarchie, lu dans sa source le 2026-11-17 ; https://docs.kernel.org/admin-guide/cgroup-v2.html), puis le plus petit avec la physique | **= physique en P1**, et `memory.status` le dit : la limite d'un objet de tâche ne se lit que par `QueryInformationJobObject`, `unsafe` dans `windows` et `windows-sys` ; `win32job` 2.1.0 (MIT OR Apache-2.0, interface sûre) ne sait que **créer** un objet de tâche, pas lire celui qui contient le processus (lu dans sa source, `src/job.rs`) ; `sysinfo` ne le lit pas. Le premier design qui ouvrira une crate-frontière des appels de Windows y ajoutera cette lecture, après sa propre recherche (DEC-083) |
| pression | `sysctl` : `kern.memorystatus_vm_pressure_level` (§6.4) | pression du noyau (PSI) lue par `std::fs` : le fichier `memory.pressure` du groupe de contrôle du processus s'il existe, sinon `/proc/pressure/memory` (https://docs.kernel.org/accounting/psi.html) ; sans PSI, la règle de la mémoire disponible, comme sous Windows | mémoire disponible (`sysinfo` : `System::available_memory`) comparée à deux seuils dérivés de la mémoire permise (§6.4, §9) |

Si une lecture échoue, la valeur prise est la plus prudente (page 4 Kio pour les arrondis,
ligne 128, mémoire permise = physique), `MachineMemoryFacts::how_read` le note et un
avertissement le dit.

**Ce que les règles de ce socle donnent sur d'autres machines** (DEC-105, point 2) :

| Machine | Ce qui change |
|---------|---------------|
| très petite : 1 à 2 cœurs, un seul niveau, pages de 4 Kio, 2 à 4 Gio | une ou deux arènes de tâche, de 4 pages (16 Kio) au départ ; blocs de pool de 4 pages ; anneaux du journal créés seulement pour les threads qui écrivent, bornés par le budget du journal (§3.5) : moins de 1 Mio en tout ; aucune lecture de niveau supposée |
| très grosse : 128 à 256 threads, plusieurs niveaux, 512 Gio | une arène par worker, créée avec lui ; pas de plafond fixe du nombre d'écrivains du journal (§3.5) ; budget des anneaux borné par la mémoire permise (256 Mio) ; l'alignement reste 128 |
| conteneur étroit : hôte de 64 cœurs et 256 Gio, processus limité à 512 Mio | `memory.allowed_bytes` = 512 Mio : budget des anneaux 1 Mio (le plancher, 0,1 % donnant 0,5 Mio) ; plafond d'un pool 512 Mio ; seuils de pression dérivés de 512 Mio (§6.4), et sous Linux la pression lue est celle du groupe de contrôle, pas celle de l'hôte. Si l'orchestrateur porte la limite à 2 Gio en marche, la relecture suivante le voit : le budget passe à 2 Mio pour les anneaux créés ensuite |
| cible inconnue du tableau des constantes | alignement 128 (le plus grand connu), page et ligne lues ; si la lecture échoue, valeurs les plus prudentes (page 4 Kio pour les arrondis, ligne 128) et un avertissement |

Ce qui ne se mesure que sur la machine de mesure (le coût des arènes, du journal, des
pools, des lectures) est **conçu** pour les autres et le dit.

### 6.4 Vider les caches du moteur, sur commande et sur pression

Ce qui se gagne sur Unreal n'est pas un retour plus précoce des blocs libres (chez lui aussi
un bloc entièrement libre et une grande allocation repartent au système tout de suite) ;
c'est le vidage de ce que le moteur garde, piloté et lu par commande, et déclenché par la
pression du système, qu'Unreal ne lit que pour l'afficher (`MEM-F14`).

**Le mot « trim ».** `memory.trim`, `TrimScope`, `RunningModule::trim` et `memory.trimmed`
emploient un terme générique du métier, pas un nom d'Unreal : la bibliothèque C de GNU rend la
mémoire libre du tas au système par `malloc_trim`
(https://man7.org/linux/man-pages/man3/malloc_trim.3.html), et Android demande aux applications
de rendre leurs caches par `onTrimMemory`
(https://developer.android.com/reference/android/content/ComponentCallbacks2, lus le
2026-11-17). La spec l'emploie, entre guillemets, pour décrire ce que fait Unreal ; le mot
est plus ancien et plus large que lui. Nos types disent ce qu'ils font (portée, rapport) et ne reprennent aucune forme d'Unreal (ni époque diffusée aux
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
    leur plus haut niveau récent (`release_capacity`), ses caches propres ;
  - les **arènes** appartiennent à la boucle de leur worker : la façade incrémente un
    numéro de demande (`trim_requested_epoch`, une valeur atomique) ; chaque worker le lit
    une fois par étape, à sa remise à zéro, et ramène alors son arène à son plus haut niveau
    récent (`WorkerArena::end_stage`) ;
  - les **`FrameBuffer`** des emplacements de frame appartiennent à `frame.md`, qui les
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
  de S5, un par magasin (`trim_nodes(world)`, `ecs.md`), le reste par `World::trim` au début du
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
  d'Apple par l'amendement 47 (DEC-311)** : la source d'événements du système, par la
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
    amendement 25 point 285 (accordé par le point 285) : interface sûre, qui alloue, donc seulement dans une commande). **Relevé**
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
    limite : la crate-frontière des appels au système de macOS, si `ordonnanceur.md` en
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

Ce que ce suivi ne fait pas, et pourquoi : il ne compte pas chaque allocation du tas global
par étiquette. Il le faudrait pour attribuer une allocation isolée ; ce serait une
enveloppe de l'allocateur global (un `unsafe` à nous) et un coût sur chaque allocation,
exactement le défaut relevé chez Unreal (`MEM-F5`). Comme le chemin chaud n'alloue rien,
l'attribution par bloc suffit (§11).

### 6.6 Budget

| Chemin | Allocations du tas global par frame, régime établi | Opérations sur les compteurs par frame |
|--------|:---:|:---:|
| systèmes chauds, données de tâche, écriture du journal, pools dans leur capacité | 0 | 0 |
| service : pression et mémoire permise | aucune dans le graphe de frame ; la lecture par `sysctl` (et, sous Linux et Windows, par `sysinfo` ou `std::fs`) alloue, une fois par intervalle, sur le thread de service. **Mesuré sur macOS** (`prep-memoire` Q-D2, §12) : 4 allocations et 1 réallocation par lecture, 29 à 37 octets selon le compteur, pour 1,66 µs. **Remplacé sous les systèmes d'Apple par l'amendement 47 (DEC-311)** : 0 allocation et aucun appel au système par lecture au niveau Normal ; sous pression, une relecture de la clé par passage lent (2 allocations) ; la fonction de rappel du système n'alloue rien | 0 |
| service : vidage du journal | 0 (historique borné, alloué au démarrage) | 0 |
| commande `memory.trim` | hors frame, au point de service | quelques-unes par bloc rendu |

Quand rien ne change, ce socle ne fait rien : une arène inutilisée ne coûte qu'une
comparaison à la fin de l'étape, aucun compteur ne bouge, un journal vide ne coûte qu'une
lecture atomique par anneau à chaque point de service, et au repos ce socle ne réveille le
processus que 0,1 fois par seconde (la lecture de la pression, §6.4) (D16).

### 6.7 Seconde passe : allocateur par cible, gros blocs directs, pré-chauffage, grandes pages (DEC-153, DEC-154)

L'étude `docs/references/etude-p1-socle-memoire.md` (§2, §4, recommandations 1 à 4 et 10) et les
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
`frame.md`, l'historique du journal, les tampons de copie), un `DirectBuffer<T>` prend sa mémoire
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

