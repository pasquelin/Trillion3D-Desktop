# ordonnanceur — 3. Architecture … 3.7 Le graphe d'une étape
Index : [ordonnanceur.md](../ordonnanceur.md)

## 3. Architecture

### 3.1 Deux crates

```text
couche 0  t3dd_topology   topologie par niveau de cœurs, état d'énergie, classes de threads (poser, relire)
                          (t3dd_base ; gdt-cpus ; sur les systèmes d'Apple : sysctl, objc2, objc2-foundation)
couche 1  t3dd_tasks      participants, files fixes, vol, sommeil, graphe de frame, tâches à charge fixe,
                          voies, minuteurs et service, travaux de fond, threads attachés et dédiés,
                          compteurs, commandes task.*
                          (t3dd_base, t3dd_alloc, t3dd_collections, t3dd_journal, t3dd_topology,
                           t3dd_profiling, t3dd_command, t3dd_settings)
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
attente du système (zéro CPU, zéro réveil), 8 Kio de files et une arène par participant,
la réserve des tâches à charge fixe (§6). Ce qu'un **module éteint** y laisse : rien — ses
nœuds ne sont plus dans le graphe, ses minuteurs sont retirés, ses voies sont fermées par
son étape `stop` (`core.md` §3.7) ; test « module éteint » (§12).

### 3.3 La topologie, et la règle des nombres de workers

**Le principe (DEC-105).** Le moteur ne suppose rien de la machine. Il lit ce que le
**processus a le droit d'utiliser**, pas ce que la machine possède ; il en tire les nombres
de workers par une **fonction pure** ; il rejoue cette fonction quand ce qu'il a le droit
d'utiliser change (§3.15). Un chiffre de la machine de mesure ne paraît ici que comme
exemple de ce que la règle donne.

**Ce qui est lu.** `CpuTopology` est une valeur lue hors de toute frame par
`read_topology()`, ou **donnée** par un test ou un réglage de développement (§3.21).

| Ce qui est lu | macOS (mesurable ici) | Linux (conçu, non mesuré) | Windows (conçu, non mesuré) |
|---------------|-----------------------|---------------------------|-----------------------------|
| niveaux de cœurs, du plus rapide au plus lent | `hw.nperflevels`, `hw.perflevelN.name` (par `gdt-cpus` et `sysctl`) ; si ces clés manquent (Mac à processeur Intel, certaines machines virtuelles), la topologie compte un seul niveau, fait de tous les cœurs que donne `available_parallelism` `[à vérifier sur ces machines : aucune n'est disponible ici]` | `gdt-cpus` : capacité de chaque cœur (`cpu_capacity`, 0 à 1 024) | `gdt-cpus` : classe d'efficacité de chaque cœur |
| **capacité relative** d'un niveau | **non donnée** : seuls l'ordre et le nom des niveaux le sont | donnée (capacité moyenne du niveau ÷ celle du niveau 0) | non donnée (un rang seulement) |
| **cœurs permis** au processus, par niveau | les cœurs disponibles de chaque niveau (`hw.perflevelN.logicalcpu`), bornés par `available_parallelism`. Aucune interface de masque d'affinité d'un processus n'est documentée sous macOS (spec 6.9 : pas d'épinglage) `[à vérifier : documentation d'Apple]`. Mais le système **peut borner un processus entier** (plafonds de classe d'un processus lancé en arrière-plan ou bridé, spec 6.9) : les cœurs disponibles ne le montrent pas. Le moteur le voit par la **relecture de la classe** de chaque worker (§3.4) : une classe relue plus basse que demandée met le worker en état `refused` et émet `task.thread.class_refused` ; la règle ne change pas ses nombres pour autant (risque, §13 ; mesuré, A5, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072` : la classe relue ne suffit pas, d'où la sonde de vitesse, §3.25 point 3). Le mode basse consommation ne change pas `logicalcpu` (E2, basculé par le mainteneur, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072` : 12, 8, 4 des deux côtés) ; il ralentit les cœurs performance d'environ 16,5 %, sur batterie, à remesurer sur secteur (§3.25 point 9) | le masque d'affinité lu par `gdt-cpus` `current_affinity` (c'est le masque **du thread** appelant ; lu par le thread de démarrage avant toute pose d'affinité par le moteur, il vaut le masque hérité du processus) croisé avec les cœurs de chaque niveau ; le quota du groupe de contrôle, que `std::thread::available_parallelism` lit (cgroup v1 et v2 : documentation de la bibliothèque standard au commit `58cf8f9c35`) | les processeurs que liste `gdt-cpus` (`CpuInfo`, tous les groupes) ; le masque lu par `current_affinity` ne porte qu'**un** groupe de 64 processeurs (masque du thread, par conception du système) : le moteur suppose que le processus a droit à tous les groupes listés, ce qui est le défaut depuis Windows 11 et Windows Server 2022 ; un masque de processus restreint à d'autres groupes, ou un objet de travail qui limite le processeur, n'est pas lu : risque (§13) |
| maximum de cœurs, à vie du processus | `hw.perflevelN.logicalcpu_max` | cœurs en ligne possibles (`gdt-cpus`) | processeurs que `gdt-cpus` liste, tous groupes compris |
| fils matériels par cœur | 1 (pas de multithreading simultané sur Apple Silicon) | `gdt-cpus` | `gdt-cpus` |
| caches par niveau, ligne de cache, page | clés par niveau, **jamais** les clés non qualifiées (spec 6.9) ; ligne et page lues une fois par `t3dd_alloc` | `gdt-cpus` | `gdt-cpus` |
| mode basse consommation, état thermique | `NSProcessInfo` par `objc2-foundation`, interface sûre | non lu en P1 | non lu en P1 |

Relevé sur la machine de mesure le 2026-11-17 (exemple) : 2 niveaux ; « Performance »,
8 cœurs, 4 par L2 de 16 Mio ; « Efficiency », 4 cœurs, L2 de 4 Mio ; ligne de 128 octets ;
page de 16 384 octets.

**La règle** (`plan_workers`, fonction pure de `t3dd_topology` ; tous ses paramètres sont
des réglages, §9) :

1. `N` = unités permises : les cœurs permis (ou leurs fils matériels si la constante de
   règle `COUNT_HARDWARE_THREADS` le dit), bornés par le quota de processeur **arrondi
   au-dessus**. Pourquoi au-dessus : au-dessus de la partie entière, le travail en plus est
   celui de la famille de service, qui dort le plus souvent ; arrondir en dessous laisserait
   la fraction sans emploi en permanence. Le prix : quand toutes les familles travaillent en
   même temps, le processus dépasse son quota et le système le freine jusqu'à la période
   suivante — risque écrit (§13), conçu sous Linux, non mesuré.
2. Niveaux **rapides** : le niveau 0, plus tout niveau dont la capacité relative est connue
   et au moins `FAST_LEVEL_MIN_CAPACITY` (0,6). Là où le système ne donne que des
   noms (macOS), seul le niveau 0 est rapide : la règle ne range jamais d'office un niveau
   inconnu dans le travail de fond, elle laisse la classe de qualité de service orienter le
   placement (§3.4). `F` = unités permises des niveaux rapides.
3. `occ` = threads attachés ou dédiés qui **déclarent occuper un cœur** pendant la frame
   (thread de soumission au GPU, thread audio : §3.19) ; `A = max(1, N − occ)`.
4. Si `A = 1` : un worker de frame et un worker de service (un thread de plus que d'unités :
   le worker de service dort tant qu'il n'a pas de travail de fond, le conducteur aussi).
5. Sinon : plancher de service `S₀ = max(1, ⌈A × SERVICE_MIN_SHARE⌉)` (1/16) ;
   famille de frame `f = clamp(max(F − occ, ⌈A × FRAME_MIN_SHARE⌉), 1, A − S₀)`
   (part minimale : 1/2) ; famille de service `s = A − f`.
6. Tâches bloquantes permises : `max(1, ⌊s × BLOCKING_SHARE⌋)` (1/2).

**Les paramètres de la règle sont des constantes nommées, pas des réglages.** Les nombres
qu'elle donne sont des réglages à défaut `derived(…)` (§9) ; or une règle dérivée de
`reglages.md` §3.3 ne lit que des **faits**, jamais d'autres réglages. Ses paramètres
sont donc des constantes de `t3dd_topology`, chacune avec sa raison et la mesure qui peut
la changer par amendement :

| Constante | Valeur | Raison | Ce qui la changerait |
|-----------|--------|--------|----------------------|
| `FRAME_MIN_SHARE` | 1/2 | sur une machine dont le système ne donne que des noms de niveaux, la frame a au moins la moitié des unités, quelle que soit la forme ; en dessous, une machine à 2 cœurs rapides et 8 lents laisserait l'image à 2 workers | `bench/ordonnanceur`, « aide » et D2 sur la machine de mesure ; conçu ailleurs |
| `SERVICE_MIN_SHARE` | 1/16 | un worker de fond par seize unités, pour que le fond progresse sur une très grosse machine sans prendre plus d'un seizième à l'image | `bench/ordonnanceur`, « fond » |
| `FAST_LEVEL_MIN_CAPACITY` | 0,6 | un niveau qui fait au moins 60 % du plus rapide termine ses lots sans allonger la fin d'une étape de plus que l'écart entre lots ; seulement là où la capacité est donnée (Linux) | conçu, non mesuré : aucune machine à capacités connues ici |
| `BLOCKING_SHARE` | 1/2 | au moins la moitié des workers de service restent libres pour les tâches qui ne bloquent pas | `bench/ordonnanceur`, « fond » avec lectures de fichiers |
| `COUNT_HARDWARE_THREADS` | faux | un worker par cœur vaut partout ; compter les fils matériels ne se décide que mesure à l'appui | `bench/ordonnanceur`, « fils matériels », sur une machine qui en a |

L'auteur ne règle pas ces constantes : il règle les nombres eux-mêmes
(`task.frame_workers`, `task.service_workers`, `task.service.max_blocking`), qui
acceptent un nombre ou `auto`. Si `reglages.md` permet un jour à une règle dérivée de lire
des réglages de son propre ensemble, ces constantes redeviendront des réglages (demande non
bloquante, §13).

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
| **8 + 4 (machine de mesure)** | **8** | **4** | **2** | **mesurable ici** (classes relues ; placement : `prep-ordonnanceur` A) |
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

**Cœurs ou fils matériels** (constante de règle `COUNT_HARDWARE_THREADS`, défaut : cœurs ; l'auteur qui veut compter les fils règle `task.frame_workers`). Deux fils d'un
même cœur partagent ses unités de calcul : pour des systèmes de calcul serré, le second fil
rapporte peu et allonge la queue des lots ; le défaut « cœurs » est le choix prudent, le banc
annoncé (« fils matériels », conçu, mesurable seulement sur une machine qui en a) le
confirme ou le renverse. Sur la machine de mesure, sans objet.

**Windows au-delà de 64 processeurs logiques** : les processeurs sont rangés en groupes de
64 ; avant Windows 11 et Windows Server 2022, un processus est confiné à un groupe par
défaut, et `available_parallelism` peut sous-compter ou sur-compter (documentation de la
bibliothèque standard, même commit). Le moteur compte les processeurs de tous les groupes
que liste `gdt-cpus` ; il place ses workers de frame par l'**affinité souple** (ensembles de
processeurs, `gdt_cpus::set_thread_soft_affinity`, le seul outil de `gdt-cpus` qui traverse
les groupes : lu dans son source 0.2606.1), selon `task.pin_workers` (§3.4). C'est conçu,
non mesuré, et écrit en risque (§13).

**Aucun numéro de cœur sous macOS.** macOS n'expose aucun épinglage (spec 6.9) : ni le vol
par groupe de cache, ni un placement par cœur n'y ont de sens. Sous Linux et Windows, le
placement des threads critiques est conçu en §3.4 (« Affinité des threads critiques »), non
mesuré.

### 3.4 Les classes de threads, posées et relues

Le moteur nomme ses classes par ce qu'elles demandent ; chaque classe est posée par **un
seul niveau de `gdt-cpus`** (`ThreadPriority`), que la bibliothèque traduit pour chaque
système. Ce tableau dit ce que `gdt-cpus` 0.2606.1 fait réellement (lu dans son source,
modules `scheduling_policy` de chaque système), **et rien de plus** : sous Linux, elle ne
pose que la gentillesse ; sous Windows, que la priorité de thread. Ni la borne
d'utilisation de Linux (`uclamp`), ni le mode « Eco » de Windows (limitation d'énergie
d'un thread) ne sont offerts : ce design ne les emploie pas (pourquoi, et ce qu'il faudrait
pour les avoir : « Frontières non Rust », §10).

| `ThreadClass` | Ce qu'elle demande | niveau `gdt-cpus` | macOS (mesurable) | Linux (conçu, non mesuré) | Windows (conçu, non mesuré) |
|---------------|--------------------|-------------------|-------------------|---------------------------|-----------------------------|
| `Critical` | latence et débit maximaux : le chemin de la frame | `Highest` | interactive pour l'utilisateur, décalage 0 | gentillesse −10 si le système la permet ; sinon le thread garde la sienne, et `gdt-cpus` le rend (état « dégradé », relu) | `THREAD_PRIORITY_HIGHEST` |
| `Prompt` | l'utilisateur attend le résultat | `Normal` | initiée par l'utilisateur | 0 | `THREAD_PRIORITY_NORMAL` |
| `Standard` | sans intention particulière | `BelowNormal` | défaut | 5 | `THREAD_PRIORITY_BELOW_NORMAL` |
| `Economy` | débit avec économie d'énergie : service, point d'entrée, travaux de fond | `Lowest` | utilitaire | 10 | `THREAD_PRIORITY_LOWEST` |
| `Idle` | travail que personne n'attend | `Background` | arrière-plan | 19 | `THREAD_PRIORITY_IDLE` |
| `RealtimeAudio` (seconde passe) | un bloc de son à l'heure, toujours : le fil de l'appareil | — (aucun niveau de `gdt-cpus` ne la porte) | groupe de travail de l'appareil (P6b) | rtkit ou FIFO (P6b) | MMCSS « Pro Audio » (P6b) ; en P1, partout : refusée et dite, repli `task.realtime_audio_fallback_class` (§3.23, point 7) |
| `FixedRealtime` | priorité fixe, sans décroissance | `TimeCritical` | tourniquet POSIX 47 : **sort le thread des classes pour de bon** (spec 6.9) | gentillesse −20 si permise (le tourniquet temps réel de Linux passe par `promote_thread_to_realtime`, non employé) | `THREAD_PRIORITY_TIME_CRITICAL` |

Sous Linux et Windows, une priorité de thread n'oriente pas vers un type de cœur : c'est
l'**affinité** (ci-dessous) qui le fait.

**Rôles et défauts** (chaque défaut est un réglage, §9) :

| Rôle | Classe par défaut | Pourquoi |
|------|-------------------|----------|
| conducteur de frame (attaché, `frame.md`) | `Critical` | il décide et lance chaque étape ; un retard chez lui retarde toute la frame |
| worker de frame | `Critical` | travail de frame ; classe que la documentation d'Apple réserve au travail que l'utilisateur voit (§8) ; le mainteneur a choisi de garder cette classe du système (question 2, DEC-108) : `FixedRealtime` reste un réglage que l'auteur peut prendre, jamais le défaut, même si `prep-ordonnanceur` A la trouve meilleure |
| thread principal (attaché) | `Critical` (le système le lui donne déjà : relu « interactive » dans l'essai) | boucle d'événements (P2) |
| worker de service | `auto` : sur une machine qui a des niveaux plus lents, **`Idle` sous macOS, défaut pris en attendant la remesure** (à trancher par la mesure, TM-1 ; §3.25 point 1, §13) : la règle commune le lit dans la mesure faite ; dans le bruit à la remesure, `Economy`, le repli (la combinaison `Idle` pendant qu'une image calcule et `Economy` sinon reste une candidate, seulement là où elle est mesurée) ; ailleurs, `Economy`, conçu, non mesuré ; `Standard` sur une machine d'un seul niveau, où ses workers aident la frame (§3.6) | la documentation d'Apple : utilitaire = équilibre entre réactivité, vitesse et énergie ; arrière-plan = un thread qui peut ne pas tourner du tout pendant longtemps. Mesuré (partie A, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère) : un thread seul, de quelque classe, tourne aussi vite qu'un interactif tant que la machine n'est pas occupée ; à N = 4, l'utilitaire n'envoie que 7,3 % du service sur les cœurs efficacité, l'arrière-plan 74 % ; la classe exprime donc une intention, et le système place selon la charge. Sur un seul niveau, il n'y a pas de cœurs lents vers lesquels l'orienter, et une classe basse le ralentirait quand il aide la frame |
| thread dédié du point d'entrée (`commandes.md`) | `Economy` | demandé par `commandes.md` §5 : il ne doit pas prendre un cœur performance au repos |
| travail de fond très long et sans attente de l'utilisateur | reste sur les workers de service, à leur classe (`task.service_class` : `Idle` sous macOS en attendant TM-1, `Economy` ailleurs) ; aucun thread n'est posé `Idle` en dehors de cette règle | l'exposé technique d'Apple prévient qu'un thread en arrière-plan peut ne pas tourner du tout pendant longtemps (§8) : c'est pourquoi les workers de frame prennent les pas de fond entre deux exécutions (§3.13) et pourquoi TM-1 se tranche au calme, avec le repli `Economy` dans le bruit |

**Poser.** Chaque thread créé par l'ordonnanceur pose sa classe **sur lui-même, en
premier**, avant tout autre code (pour les ouvriers, remplacé par l'amendement 53, point 2) (le système ne permet de la poser que sur le thread
courant, ou dans les attributs de création, que la bibliothèque standard ne donne pas) :
`gdt_cpus::set_thread_priority` (interface sûre ; traduction lue dans son source : §10).
Aucun code du moteur n'appelle une interface de priorité POSIX : seule la classe
`FixedRealtime`, réglage à part, jamais par défaut (DEC-108), y conduit, et seulement quand
l'auteur la choisit.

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

**Relire sous Linux et Windows.** `gdt-cpus` rend la priorité **appliquée**
(`AppliedPriority` : demandée, effective, refusée et pourquoi) ; c'est ce que le moteur
garde. Sous Linux, une gentillesse négative refusée faute de droit laisse le thread à sa
valeur, et le rapport le dit : `task.thread.class_refused` comme sous macOS. Conçu, non
mesuré.

**Affinité des threads critiques (`T-CPU-4`).** Le réglage `task.pin_workers` (choix :
`off`, `level`, `level_soft`, `core`) dit comment les **workers de frame** sont placés.

| Valeur | Ce qu'elle fait | Appel (`gdt-cpus` 0.2606.1, interfaces sûres) | Où |
|--------|-----------------|-----------------------------------------------|----|
| `off` | rien : la classe seule oriente le placement | — | macOS (seul choix : aucun épinglage n'existe, spec 6.9) ; toute machine d'un seul niveau |
| `level` | chaque worker de frame reçoit pour masque **les cœurs des niveaux rapides** (§3.3), jamais un cœur précis : il ne peut pas tomber sur un cœur lent, et le système garde la liberté de le déplacer entre cœurs rapides | `set_thread_affinity` (Linux : `sched_setaffinity` ; masque du thread) | Linux, machine à plusieurs niveaux de capacité connue |
| `level_soft` | la même préférence, en affinité **souple** : le système préfère ces cœurs mais peut déplacer le thread sous contention ; seul outil qui traverse les groupes de 64 processeurs | `set_thread_soft_affinity` (ensembles de processeurs) | Windows, machine à plusieurs niveaux |
| `core` | un cœur par worker, en suivant les groupes de cache ; c'est ce qui donnerait un sens à `task.range_affinity = seeded` et au vol par groupe de cache (§3.6) | `pin_thread_to_core` | Linux et Windows, sur mesure seulement |

Défaut : `derived(pin_rule, reads = [os, cpu.levels])` — `off` sous macOS, **sous Android** (seconde passe : le système déplace lui-même les threads, §3.23) et sur une machine
d'un seul niveau ; `level` sous Linux quand plusieurs niveaux ont une capacité connue ;
`level_soft` sous Windows quand il y a plusieurs niveaux ; `core` jamais par défaut. Le
masque se recalcule quand la topologie change (§3.15), et le worker le repose sur lui-même
à son prochain repos. Statut : **conçu, non mesuré** (Linux et Windows ne sont pas
exécutables ici) ; la CI compile ces chemins. `[à mesurer : bench/ordonnanceur, partie
« affinité », sur une machine Linux ou Windows à deux niveaux, quand le projet en aura une]`.
Sous macOS, `T-CPU-4` reste un écart (§13).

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

**Format d'une `TaskRef`** (constante de structure, §9) : 2 bits de forme, 14 bits
d'emplacement (graphe, ou bloc de la réserve), 16 bits de nœud ou d'emplacement, 32 bits
de plage de blocs (16 de début, 16 de fin : §3.7). Une `TaskRef` tient dans un `AtomicU64` : c'est ce qui permet des files sans
verrou écrites en Rust sûr (§3.6).

### 3.6 Bandes de priorité, files, ordre de prise, vol

**Quatre bandes**, les mêmes pour toutes les files du moteur :

| Bande | Contenu | Servie par |
|-------|---------|------------|
| `Urgent` | ce qui est sur le chemin de la latence d'entrée à l'image (étapes que `frame.md` marque urgentes) | famille de frame, threads attachés qui y participent |
| `Frame` | les autres nœuds des graphes de frame | famille de frame, threads attachés qui y participent |
| `Service` | tâches de service sans monde (vidage du journal, relecture de la pression et de la topologie, minuteurs) ; le lot de service d'une piste, vidage des caches compris (nœud S5), n'y est **pas** : il part en bande `Frame` (§3.12) | famille de service |
| `Deferred` | travaux de fond (commandes, outils, chargement) | famille de service ; famille de frame entre deux étapes, pour les travaux écrits en pas (§3.13) |

**Qui aide qui** (des règles, réglables) :

- La famille de service **vole** dans les bandes de frame (`task.service_helps_frame`,
  défaut `auto`) quand ses cœurs sont rapides au sens de §3.3 (machine d'un seul niveau, ou
  niveaux de capacité connue proche du plus rapide) : un lot pris par elle ne ralentit pas
  la fin de l'étape, et aucun cœur ne reste sans emploi. Sur une machine à cœurs lents, non
  par défaut : un lot pris par un cœur lent peut allonger la fin de l'étape, d'autant plus
  que l'écart de vitesse entre niveaux est grand (mesuré, partie A, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072` : rapport de vitesse des deux niveaux de 4,03, 503,2 M contre 124,9 M
  itérations par seconde ; `bench/ordonnanceur`, « aide », décide). La décision mesurée sur la machine de mesure ne vaut que pour les
  machines dont les niveaux n'ont **pas** de capacité connue (comme elle) ; là où la
  capacité est donnée, la règle de §3.3 décide (DEC-105, point 4).
- La famille de frame prend les **pas de travail de fond** quand aucune étape ne tourne
  (`task.frame_helps_background`, défaut `between_runs`, §3.13) : un écran de chargement a
  toute la machine.

**Les files.**

| File | Forme | Capacité | Pleine |
|------|-------|----------|--------|
| file locale d'un participant, **une par bande** (quatre, que le participant serve la bande ou non : un worker de service qui aide la frame, un worker de frame qui prend un pas de fond, un thread attaché `Participant` reposent leurs moitiés de plage dans leur propre file de la bande de la tâche) | file de vol à capacité fixe, à nous, en Rust sûr : emplacements `AtomicU64`, sommet et base alignés sur 128 octets ; algorithme de Chase et Lev dans sa forme pour modèles mémoire faibles (Lê, Pop, Cohen, Zappa Nardelli, PPoPP 2013, §8) ; le propriétaire pose et reprend à la base (dernier entré, premier sorti), les voleurs prennent au sommet | `task.local_queue_slots` (256 : 2 Kio par bande, 8 Kio par participant) | la tâche part à la file globale de sa bande |
| file globale, une par bande | `BoundedQueue<u64>` de `core.md` (`crossbeam-queue` `ArrayQueue`) | `task.global_queue_slots` | selon qui pose et quelle bande (tableau suivant) : jamais d'attente, jamais de perte |
| emplacement de suite d'un participant | une `TaskRef`, non volable : la première tâche rendue prête par la fin d'un nœud (idée reprise de l'emplacement « tâche suivante » de Tokio, §8) | 1 | — |
| boîte de réception d'un thread attaché, une par bande servie | `BoundedQueue<u64>` | `task.attached_inbox_slots` (256) | pour un nœud de graphe : **ne peut pas déborder**, la place est réservée à l'installation (tableau suivant) ; pour une tâche à charge fixe : refus rendu à l'appelant |

**Quand la file globale est pleine : un comportement par poseur et par bande.**

| Qui pose | Quoi | Ce qui se passe | Test |
|----------|------|-----------------|------|
| un participant qui sert les bandes de frame (worker de frame, worker de service qui aide, thread `Participant`) | une tâche de bande `Urgent` ou `Frame` (lot, moitié de plage, enfant d'un nœud) | il l'exécute **tout de suite** : c'est le travail de frame qu'il ferait de toute façon ; compté `overflow_inline` | `frame_overflow_runs_inline` |
| un worker de frame | une tâche `Service` ou `Deferred`, bloquante ou non | **jamais exécutée sur place** : refus `task.queue_full` rendu à l'appelant (`spawn_*` rend l'erreur), compté ; l'appelant la garde et la repose à son cycle suivant | `background_never_runs_on_frame_worker` |
| un worker de service | une tâche `Service` ou `Deferred` | refus `task.queue_full` rendu à l'appelant, compté (même règle : une tâche bloquante exécutée sur place dépasserait `task.service.max_blocking`) | même test |
| un thread qui ne participe pas (conducteur, thread dédié, thread attaché d'un autre rôle) | toute tâche, départ d'une exécution compris | **jamais exécutée sur place** : refus `task.queue_full`, compté ; `run_graph_owned` rend alors l'entrée avec l'erreur (`RunRefused`), et le conducteur relance au cycle suivant (le lot est en retard, compté comme tout retard par `frame.md`) | `overflow_never_runs_on_conductor` |

**Un nœud lié à un thread ne perd jamais un lot.** Un nœud dont l'affinité est un thread
attaché n'est ni découpé ni volé : c'est **une** tâche par exécution, posée dans la boîte
de ce thread. À l'installation d'un graphe, `install_graph` réserve une place par nœud lié
dans la boîte du thread visé, pour tous les graphes installés qui peuvent tourner en même
temps ; s'il n'y a pas la place, l'installation est refusée (`task.inbox_too_small`), hors
de toute frame, et rien ne tourne avec une boîte trop petite. Une tâche à charge fixe posée
vers un thread attaché (`spawn_fixed` avec affinité) n'a pas de place réservée : boîte
pleine, refus `task.inbox_full` rendu à l'appelant, qui garde la tâche. Test :
`bound_batch_never_lost` (graphe à nœuds liés, boîte à la taille juste, 10⁵ exécutions).

Une file qui grandit est refusée : celle de `crossbeam-deque` 0.8.8 double son tampon
quand il est plein et le réduit de moitié quand il tombe au quart, et sa file globale
alloue un bloc tous les 63 éléments (lu dans son source) ; un graphe dont la taille varie
d'une frame à l'autre y alloue en régime établi : confirmé par `prep-ordonnanceur` partie C
(§3.25 point 6 : 6,0 et 19,8 allocations par frame à n = 200 et 1 000).

**L'ordre de prise d'un participant : la priorité avant la localité.** Pour chaque bande
qu'il sert, de la plus haute à la plus basse : son emplacement de suite si la tâche qu'il
porte est de cette bande, sa file locale, sa boîte de réception (thread attaché), la file
globale, puis le vol. Il s'arrête à la première tâche trouvée. Une bande vide se reconnaît
**sans parcourir les files** : chaque bande a un masque « file peut-être non vide », un
mot de 64 bits par tranche de 64 participants ; le propriétaire pose son bit quand il
pose dans une file vide et l'enlève quand il la trouve vide ; seul le propriétaire
l'enlève, donc un bit ne peut jamais manquer pour une file qui a du travail. Une
recherche dans une bande sans travail coûte une lecture par mot du masque, plus une
lecture de la longueur de la file globale : **une seule lecture de masque jusqu'à 64
participants**, puis une de plus par tranche de 64 (deux à 128, quatre à 256) ; elle ne
dépend pas du nombre de files à parcourir (EX-15, `TSK-F8`).

**Le vol.** Le voleur tire un point de départ au hasard (générateur par participant) et
essaie les bits posés à partir de là ; une prise ratée par conflit se retente
`task.steal_retries` fois (défaut 1), puis il passe. Au plus la moitié des participants d'une famille cherchent en même temps
(`task.max_searching_ratio`) : les autres s'endorment au lieu de se disputer les mêmes
files (règle de Tokio, §8). Vol par groupe de cache : seulement avec
`task.pin_workers = core` (§3.4), où le participant épinglé connaît son groupe et y vole
d'abord ; conçu pour Linux et Windows, non mesuré, sans objet sous macOS.

### 3.7 Le graphe d'une étape

**Ce qu'on lui donne.** Un `GraphSpec` : des nœuds dans un ordre de déclaration, chacun avec
un nom statique, le module qui le possède, sa bande, son affinité éventuelle (un thread
attaché), son **ensemble d'accès** (`AccessKey` lus et écrits : les clés du monde, attribuées
par `ecs.md` §3.4) et des contraintes d'ordre, et sa **sorte** :

| Sorte de nœud | Ce qu'il reçoit | Combien de tâches | Exemples |
|---------------|-----------------|-------------------|----------|
| **parallèle** (`FrameTask`) | `TaskContext` et une plage de blocs ; il atteint le stockage par la part qu'il tient depuis la liaison du graphe (§3.7, §3.8) | autant que de lots (ci-dessous) | les systèmes de `ecs.md`, l'application des changements différés « un nœud par magasin », la publication |
| **exclusif** (`ExclusiveTask`) | `&mut` sur l'**entrée** de l'exécution (le monde de la piste et ce qui va avec : §3.8), par un emprunt contrôlé qui n'attend jamais | une | la frontière de commandes et l'horloge, le plan d'application des changements différés, la table des entités et le journal, le bilan du pas, la création en lot, les systèmes déclarés `exclusive` par `ecs.md` |
| **jalon** | rien ; il finit quand quelqu'un appelle `signal_milestone` | aucune | une fin de chargement attendue par une étape |

Qui construit le `GraphSpec` (accord de ce passage avec `ecs.md` §3.9 et `frame.md` §3.7) :
`frame.md` fixe les phases d'un pas et leurs barrières ; `ecs.md` fournit les nœuds de
systèmes, leurs accès et `conflicts` ; ce design compile (hors de la frame), lie (dans le lot de
service, hors d'un pas), installe (S6 pour le graphe de pas, le conducteur pour le graphe de
service, au retour du lot) et exécute : les trois temps ci-dessous, et non « installé à la
frontière », formule d'une passe précédente (corrigée le 2026-11-19).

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

1. **départ** : le soumetteur remet le compteur de nœuds restants, écrit la **base de
   versions** de l'exécution (ci-dessous), et pose **une seule** tâche de départ dans la
   bande de l'exécution, ce qui réveille au plus un worker. Il n'évalue **aucun plan** et
   n'exécute rien : c'est le worker qui prend le départ qui traite les racines. Pour un pas
   ou un lot de service de `frame.md`, la racine est un nœud exclusif, qui a toujours du
   travail (accord de `frame.md` §3.7 : le conducteur garde sa borne, indépendante du nombre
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

**Fin anticipée d'une exécution** (demande de `frame.md` §3.7 : une pause appliquée par le
nœud de frontière au pas k). Un nœud exclusif est une barrière : quand il tourne, aucune
tâche de l'exécution n'est en vol, et aucun nœud qui le suit n'a été rendu prêt, donc leurs
compteurs sont intacts. `EndRun` n'a donc rien à défaire : le nœud remet son propre
compteur, l'entrée et le bilan partent aussitôt dans le port, avec
`RunOutcome::Ended { node, steps_completed }`. Coût : celui d'un dépôt dans le port, rien
de plus. `EndRun` ne joue pas le bilan du propriétaire : ce que l'entrée laisse ouvert, le
propriétaire le referme dans son port de fin (§3.8, « Qui referme… » ; pour un pas,
`frame.md` §3.7 décide la pause avant d'ouvrir le pas). Un nœud parallèle ne peut pas finir l'exécution (il n'a pas l'entrée, et d'autres
lots du même nœud peuvent tourner) ; s'il doit l'obtenir, il le dit par une donnée que le
nœud exclusif suivant lit. Un essai compilé hors du dépôt (`chain-essai`, Rust sûr, graphe
du pas de `frame.md`, alors compté à cinq nœuds exclusifs ; il en a au moins six, §3.8) montre que la forme s'écrit sans `unsafe` et
tourne : une pause posée au milieu d'un lot arrête l'exécution à la frontière, aucun nœud
suivant ne tourne, le monde revient et le lot suivant joue tous ses pas — essai, pas une
mesure ; le test « fin anticipée » de §12 en prend la place.

**Enchaîner les nœuds exclusifs sur un même worker, sans s'endormir** (demande de
`frame.md` §3.7 : un pas a **au moins six** nœuds exclusifs, 1, 4, 6, 8a, 8b et 10, plus un par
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
et le seuil de `frame.md` (≤ 25 µs de CPU par pas où rien ne change, tous threads), se
jugent au banc `bench/ordonnanceur`, partie « pas vide » (§12).

**La base de versions** (`frame.md`, demande (d) ; `ecs.md` §3.6). Une exécution ne reçoit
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

**Plages de blocs et ordre stable (`ecs.md`).** La plage d'un lot est faite de **blocs**
contigus (l'unité de stockage de `ecs.md`) ; le découpage en lots dépend du nombre de
participants, les blocs non : tout ce qui doit être identique d'une exécution à l'autre
(changements différés, réductions) se range par **rang de bloc**, jamais par lot ni par
worker (§3.18). Qu'une même plage revienne au même worker d'une frame à l'autre n'est **pas**
promis : sans épinglage, un worker n'est attaché à aucun cœur, donc ni à un cache ; c'est
proposé comme réglage mesuré (`task.range_affinity`, défaut `off`, §13) ; le rapprochement
par groupe de quatre cœurs est sans objet sous macOS.

**Ordre mélangé, pour les tests (`ecs.md`, attente 7).** Le réglage de développement
`task.test.shuffle_seed` mélange, à graine donnée, l'ordre des nœuds prêts en même temps et
l'ordre de prise des lots : une dépendance non déclarée change alors le résultat. Coupé, il
ne coûte qu'une comparaison par nœud prêt ; absent d'un jeu livré.

**Plusieurs exécutions en même temps.** Chaque graphe a son emplacement et ses compteurs ;
deux graphes différents peuvent tourner ensemble (simulation N+1 et préparation du rendu
N, D3). Un même graphe ne tourne qu'une fois à la fois (`task.graph_busy`). Une exécution
peut être armée pour partir à la fin d'une autre (`run_graph_after`).

**Deux graphes par piste** (`frame.md` §3.4, A3). Chaque piste a son graphe de **pas** et son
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
   installé**, et c'est le compilateur qui le garantit.

**Le mécanisme du temps 2, en Rust sûr, sans que `t3dd_tasks` voie le stockage et sans
générique entre crates.** Avant d'être installé, un graphe compilé est une valeur possédée
par celui qui le tient (une boîte dans l'entrée du lot de service) : `bind` prend `self`, donc
`&mut` sur chacun de ses nœuds, sans cellule ni compteur. Pour chaque nœud, dans l'ordre des
rangs, il appelle `FrameTask::bind(&mut self, binding: &mut dyn Any)` (et
`ExclusiveTask::bind`, de même) ; la méthode a un défaut qui ne fait rien, pour un nœud qui
n'atteint pas le stockage. Ce que contient `binding`, `t3dd_tasks` l'ignore : c'est une
valeur de `ecs.md`, la **`StorageBinding`**, que le nœud qui lie obtient par
`World::storage_binding(&self) -> Result<StorageBinding, EcsError>` (hors d'un pas
seulement, `EcsError::ShareInStep` sinon) ; un nœud de `ecs.md` la retrouve par
`binding.downcast_mut::<StorageBinding>()` et y prend sa part par
`StorageBinding::share(&mut self) -> StorageShare`. `StorageBinding` est `'static` (elle
tient la possession privée du stockage, sans l'exposer), n'est pas `Clone`, et ne vit que le
temps de la liaison : S6 ou S2 la crée, lie, puis la rend. Un nœud qui ne trouve pas la
valeur attendue (une autre valeur, un monde dans un pas) rend `BindError`, et le graphe
entier est refusé : `BindRefused` rend le `CompiledGraph`, pour un nouvel essai au service
suivant, et le journal nomme le nœud (`task.bind_failed`). Coût : un appel par nœud et une
part par nœud qui atteint le stockage, seulement quand un graphe change ; jamais dans un
pas.

**Ce que coûte la place vide à l'exécution.** Rien de mesurable. Un nœud d'`ecs.md` tient sa
part dans un champ à lui (`Option<StorageShare>`) ; un graphe non lié n'est jamais installé,
donc l'exécution ne voit jamais un nœud dont la place est vide : la lecture du champ est une
comparaison toujours vraie, sur une donnée déjà dans la ligne du nœud, prédite sans faute.
Si elle était fausse, ce serait un défaut nommé (`task.node_unbound`), jamais une attente ni
un accès.

**Qui installe quoi, et quand.**

- **Le graphe de pas** d'une piste qui tourne est lié puis installé par le nœud exclusif S6
  du **lot de service** de la piste (`frame.md` §3.8) : à ce moment, aucune exécution du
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
  l'un après l'autre, `frame.md` §3.8 ; un module servi qui apparaît ou disparaît ne change donc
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
  fin de son `prepare` (ses systèmes sont dans sa valeur préparée, `core.md` §3.7 : `install`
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
  - **qui le crée** : l'hôte des modules (`core.md`, `t3dd_module`), **une fois par module**,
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
  **Un magasin, lui, ne disparaît pas d'un monde en marche** : d'après `ecs.md` (`0da3e15`, §3.2,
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
  `t3dd_module`, au lot `core-L6`**, qui les prend (`docs/plan/P1-lots.md`, point 5), et qui a l'hôte des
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
| ancien graphe | gardé par l'ordonnanceur dans une liste de retraits, avec le numéro d'installation | rendu (libéré) par une **tâche de service**, quand chaque participant a annoncé, à son passage au repos, qu'il a vidé de son cache les entrées dont la version est dépassée ; celui qui prend une place y écrit d'abord la dernière installation, avant de lire un graphe, et ne tient donc jamais un graphe que la tâche croit libre (amendement 31 point 36). Ainsi la dernière référence n'est jamais celle d'un participant : aucune libération sur un worker, aucune dans une frame. Il est toujours libéré : la tâche qui remet un graphe relit les annonces après une barrière et refait un tour si plus personne n'est en retard, le repos qui annonce lit la liste après une barrière, l'installation qui range un graphe lève le drapeau sans relire la liste (amendement 31 point 40), et la tâche efface son drapeau par un échange, une seule fois, à son début ; elle est postée comme un jeton, jamais refusé, qu'une étagère pleine garde dans sa liste des reprises (amendement 31 points 30, points 32 et 33) |

Ce que cela coûte, et le compte de références : en régime établi, **une lecture par tâche**
et aucune opération sur un compte ; à une installation, chaque participant qui exécute
ensuite une tâche de ce graphe clone l'`Arc` une fois (une opération atomique sur le compte,
hors régime établi), puis le rend quand il purge son cache au repos. Le compte bouge donc à
l'installation et au retrait d'un graphe, **jamais en régime établi** — et non « jamais dans
une frame », comme l'écrivait la passe précédente. Une bibliothèque d'échange de pointeur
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
`frame.md` a son propre test, `service_graph_installed_between_lots`, dans son lot `frame-L3`),
`unbound_graph_cannot_be_installed` (test de compilation qui doit échouer : `install_graph`
avec un `CompiledGraph`), `bind_refused_returns_graph` (une liaison faite dans un pas, ou avec
une autre valeur, rend `BindRefused` avec le graphe, nomme le nœud, et rien n'est installé).

**La table des graphes grandit hors exécution, sans plafond fixé au démarrage.** Elle part de
`task.graphs.initial` emplacements ; quand il en faut plus, un **segment** de taille double
du précédent est alloué par la tâche de compilation (hors de la frame) et ajouté au bout.
La table est un tableau fixe de 32 `OnceLock<Box<[GraphSlot]>>` (un par segment possible) :
un segment s'écrit une seule fois, et le lire ne coûte qu'une lecture. Les segments ne
bougent jamais : une référence prise sur un emplacement reste valable, aucun participant
n'attend, rien n'est recopié (même forme que la table des pistes de `frame.md`,
qui double). Les emplacements des graphes d'une piste retirée sont repris, avec une
génération qui invalide les anciens `RunTicket`. La seule borne, `task.graphs.limit`, est une
garde contre une boucle qui créerait des mondes sans fin ; elle se change à chaud ; au-delà,
`task.too_many_graphs`. La limite de structure est celle du format d'une `TaskRef` : 14 bits
d'emplacement, soit 16 384 graphes vivants à la fois : 8 192 pistes qui ne prédisent pas (deux
graphes chacune), 5 461 pistes qui prédisent (trois graphes chacune, §3.22), un mélange entre les
deux sinon (corrigé le 2026-11-19).

