# ordonnanceur — 3. Architecture … 3.7 Le graphe d'une étape (partie 1/2)
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md)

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

**Les deux crates sont du socle** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 les y range) : aucun projet ne tourne
sans exécuter ses systèmes, et le thread qui conduit la frame est attaché à
l'ordonnanceur (ou créé par lui en P2). Ce qu'elles coûtent quand rien ne tourne : des workers endormis dans une
attente du système (zéro CPU, zéro réveil), 8 Kio de files et une arène par participant,
la réserve des tâches à charge fixe (§6). Ce qu'un **module éteint** y laisse : rien — ses
nœuds ne sont plus dans le graphe, ses minuteurs sont retirés, ses voies sont fermées par
son étape `stop` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7) ; test « module éteint » (§12).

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
| **cœurs permis** au processus, par niveau | les cœurs disponibles de chaque niveau (`hw.perflevelN.logicalcpu`), bornés par `available_parallelism`. Aucune interface de masque d'affinité d'un processus n'est documentée sous macOS (pas d'épinglage) `[à vérifier : documentation d'Apple]`. Mais le système **peut borner un processus entier** (plafonds de classe d'un processus lancé en arrière-plan ou bridé) : les cœurs disponibles ne le montrent pas. Le moteur le voit par la **relecture de la classe** de chaque worker (§3.4) : une classe relue plus basse que demandée met le worker en état `refused` et émet `task.thread.class_refused` ; la règle ne change pas ses nombres pour autant (risque, §13 ; mesuré, A5, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072` : la classe relue ne suffit pas, d'où la sonde de vitesse, §3.25 point 3). Le mode basse consommation ne change pas `logicalcpu` (E2, basculé par le mainteneur, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072` : 12, 8, 4 des deux côtés) ; il ralentit les cœurs performance d'environ 16,5 %, sur batterie, à remesurer sur secteur (§3.25 point 9) | le masque d'affinité lu par `gdt-cpus` `current_affinity` (c'est le masque **du thread** appelant ; lu par le thread de démarrage avant toute pose d'affinité par le moteur, il vaut le masque hérité du processus) croisé avec les cœurs de chaque niveau ; le quota du groupe de contrôle, que `std::thread::available_parallelism` lit (cgroup v1 et v2 : documentation de la bibliothèque standard au commit `58cf8f9c35`) | les processeurs que liste `gdt-cpus` (`CpuInfo`, tous les groupes) ; le masque lu par `current_affinity` ne porte qu'**un** groupe de 64 processeurs (masque du thread, par conception du système) : le moteur suppose que le processus a droit à tous les groupes listés, ce qui est le défaut depuis Windows 11 et Windows Server 2022 ; un masque de processus restreint à d'autres groupes, ou un objet de tâche qui limite le temps de processeur, n'est pas lu : risque (§13) ; le journal dit cette limite non lue une fois, au démarrage, au niveau information, avec celle de la mémoire |
| maximum de cœurs, à vie du processus | `hw.perflevelN.logicalcpu_max` | cœurs en ligne possibles (`gdt-cpus`) | processeurs que `gdt-cpus` liste, tous groupes compris |
| fils matériels par cœur | 1 (pas de multithreading simultané sur Apple Silicon) | `gdt-cpus` | `gdt-cpus` |
| caches par niveau, ligne de cache, page | clés par niveau, **jamais** les clés non qualifiées ; ligne et page lues une fois par `t3dd_alloc` | `gdt-cpus` | `gdt-cpus` |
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
`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3 ne lit que des **faits**, jamais d'autres réglages. Ses paramètres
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
acceptent un nombre ou `auto`. Si `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` permet un jour à une règle dérivée de lire
des réglages de son propre ensemble, ces constantes redeviendront des réglages (demande non
bloquante, §13).

Le conducteur de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` n'est compté nulle part : il ne calcule pas, il décide et dort.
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

**Aucun numéro de cœur sous macOS.** macOS n'expose aucun épinglage : ni le vol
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
| `Economy` | débit avec économie d'énergie : service, point d'entrée, travaux de fond (sous Windows, ces fils prennent `Prompt`, ci-dessous) | `Lowest` | utilitaire | 10 | `THREAD_PRIORITY_LOWEST` |
| `Idle` | travail que personne n'attend | `Background` | arrière-plan | 19 | `THREAD_PRIORITY_IDLE` |
| `RealtimeAudio` (seconde passe) | un bloc de son à l'heure, toujours : le fil de l'appareil | — (aucun niveau de `gdt-cpus` ne la porte) | groupe de travail de l'appareil (P6b) | rtkit ou FIFO (P6b) | MMCSS « Pro Audio » (P6b) ; en P1, partout : refusée et dite, repli `task.realtime_audio_fallback_class` (§3.23, point 7) |
| `FixedRealtime` | priorité fixe, sans décroissance | `TimeCritical` | tourniquet POSIX 47 : **sort le thread des classes pour de bon** | gentillesse −20 si permise (le tourniquet temps réel de Linux passe par `promote_thread_to_realtime`, non employé) | `THREAD_PRIORITY_TIME_CRITICAL` |

Sous Linux, une gentillesse n'oriente pas vers un type de cœur. Sous Windows, une priorité basse
peut le faire, sans garantie (« Les workers de service sous Windows », ci-dessous). L'orientation
voulue passe par l'**affinité** (ci-dessous).

**Rôles et défauts** (chaque défaut est un réglage, §9) :

| Rôle | Classe par défaut | Pourquoi |
|------|-------------------|----------|
| conducteur de frame (attaché, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | `Critical` | il décide et lance chaque étape ; un retard chez lui retarde toute la frame |
| worker de frame | `Critical` | travail de frame ; classe que la documentation d'Apple réserve au travail que l'utilisateur voit (§8) ; le mainteneur a choisi de garder cette classe du système (question 2, DEC-108) : `FixedRealtime` reste un réglage que l'auteur peut prendre, jamais le défaut, même si `prep-ordonnanceur` A la trouve meilleure |
| thread principal (attaché) | `Critical` (le système le lui donne déjà : relu « interactive » dans l'essai) | boucle d'événements (P2) |
| worker de service | `auto`, relevé au plancher `task.service_class_floor` (`064-un-plancher-pour-la-classe-des-ouvriers-de-service-sous` (archive)) : sous les systèmes d'Apple, la classe posée est au moins `Economy`, l'utilitaire du système. La règle, avant le plancher : sur une machine qui a des niveaux plus lents, **`Idle` sous macOS, défaut pris en attendant la remesure** (à trancher par la mesure, TM-1 ; §3.25 point 1, §13) : la règle commune le lit dans la mesure faite ; dans le bruit à la remesure, `Economy`, le repli (la combinaison `Idle` pendant qu'une image calcule et `Economy` sinon reste une candidate, seulement là où elle est mesurée) ; ailleurs, `Economy`, conçu, non mesuré ; `Standard` sur une machine d'un seul niveau, où ses workers aident la frame (§3.6) ; sous Windows, `Prompt` sur tout nombre de niveaux (« Les workers de service sous Windows », ci-dessous) | la documentation d'Apple : utilitaire = équilibre entre réactivité, vitesse et énergie ; arrière-plan = un thread qui peut ne pas tourner du tout pendant longtemps. Mesuré (partie A, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère) : un thread seul, de quelque classe, tourne aussi vite qu'un interactif tant que la machine n'est pas occupée ; à N = 4, l'utilitaire n'envoie que 7,3 % du service sur les cœurs efficacité, l'arrière-plan 74 % ; la classe exprime donc une intention, et le système place selon la charge. Sur un seul niveau, il n'y a pas de cœurs lents vers lesquels l'orienter, et une classe basse le ralentirait quand il aide la frame |
| thread dédié du point d'entrée (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | `Economy` ; `Prompt` sous Windows | demandé par `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §5 : il ne doit pas prendre un cœur performance au repos. Il dort au repos, donc `Prompt` ne coûte rien alors (« Les fils qu'une personne attend », ci-dessous) |
| worker de l'attente, gardien du temps | `Standard` ; `Prompt` sous Windows | une personne attend leur travail (« Les fils qu'une personne attend », ci-dessous) |
| thread des boîtes du système, alertes et boîtes de fichiers (`t3dd-os-dialog`, Windows seulement ; spec 405) | `system_ui.os_dialog_class`, `prompt` par défaut | une personne répond à la boîte ; l'appel du système garde ce fil jusqu'à la réponse ; le fil naît à la demande, puis finit |
| travail de fond très long et sans attente de l'utilisateur | reste sur les workers de service, à leur classe (`task.service_class`, relevée au plancher : au moins `Economy` sous les systèmes d'Apple ; `Prompt` sous Windows ; `Economy` ailleurs) ; aucun thread n'est posé `Idle` en dehors de cette règle | l'exposé technique d'Apple prévient qu'un thread en arrière-plan peut ne pas tourner du tout pendant longtemps (§8) : c'est pourquoi les workers de frame prennent les pas de fond entre deux exécutions (§3.13) et pourquoi TM-1 se tranche au calme, avec le repli `Economy` dans le bruit |

**Les fils qu'une personne attend, système par système.** Une personne attend le travail de trois
fils : le worker de l'attente (une écriture de réglage), le gardien du temps et le point d'entrée.
Aucun d'eux ne doit rester sans temps de calcul quand d'autres programmes chargent la machine.

| Système | Ce que fait le système sous charge | Classe posée |
|---------|-----------------------------------|--------------|
| Apple | La classe arrière-plan reste surtout sur les cœurs d'efficacité. Un fil y a attendu au moins 600 s. | Au moins l'utilitaire : le plancher couvre aussi les workers de service. |
| Windows | Priorité stricte : le système sert d'abord la plus haute priorité prête. Sous la priorité normale, un fil n'a plus que les relèvements contre la famine. | `Prompt` (`THREAD_PRIORITY_NORMAL`) : le fil prend son tour parmi les autres programmes. |
| Linux, Android | Partage selon un poids : 110 pour une gentillesse de 10, 335 pour 5, 1 024 pour 0. La part est petite, jamais nulle. | Inchangée : `Standard`, et `Economy` pour le point d'entrée. |

Les fils de l'image gardent `Critical`. Sous Windows, ils passent donc toujours avant `Prompt`.
Ces trois défauts viennent d'une règle qui lit le fait `os` : `task.waited_class`,
`task.timekeeper_class` et `task.dedicated_class.link`. Sans registre, l'ordonnanceur applique la même règle.
L'ordonnanceur ne pose jamais la politique `SCHED_IDLE` de Linux, plus basse qu'une gentillesse de 19.

**Les workers de service sous Windows.** Ils prennent aussi `Prompt`, sur tout nombre de niveaux.
L'arrêt attend la tâche de service en cours. Un travail attendu trop long revient aussi à ces workers.
Plus bas que la priorité normale, ce fil n'aurait que les relèvements du système. Il garderait aussi
les verrous du processus qu'il tient : Chromium remonte ses fils à la normale avant leur fin pour cette raison.

**Le prix.** Un long travail de fond prend son tour à égalité avec les autres programmes. L'image passe avant.
Il peut aussi coûter plus d'énergie. Windows donne à chaque fil un niveau de service, qui influe sur le
choix du cœur et sur la fréquence. Une priorité réduite peut faire baisser ce niveau. À la priorité
normale, ce signe manque : le travail de fond peut prendre un cœur performance et une fréquence plus haute.
Le gain perdu n'est pas mesuré. L'interface qui demande ce niveau sans baisser la priorité n'est pas
offerte par `gdt-cpus` (§10).
Un auteur garde le choix : `task.service_class = economy`.

**Le worker de l'attente à égalité.** La règle `service_class_not_below` ne crée pas de worker de l'attente
quand le service n'est pas plus bas que lui. Elle a une exception : le service à `Prompt`. Aucune classe plus
haute ne reste sous celle de l'image. Le worker de l'attente existe alors à toute valeur de
`task.waited_class` : au défaut de Windows, aucune valeur permise ne fait perdre ce fil. Si le système le
garde plus bas que la classe demandée, il part, et le service prend son travail. Le worker de l'attente
garde son rôle : il commence le travail qu'une personne attend pendant qu'un long travail occupe le service (`waited_worker_gains`).

**Les aides de l'écran de chargement.** Par défaut, elles suivent la classe du service, donc `Prompt`
sous Windows. C'est voulu : une personne regarde cet écran. Elles restent sous les fils de l'image.
Un auteur les baisse seules par `task.preparation.helper_class`. Les aides en jeu gardent leur classe.

**La durée d'une famine sous Windows.** Microsoft dit que le système relève un fil prêt, sans publier de délai.
*Windows Internals* donne environ quatre secondes d'attente avant chaque relèvement, pour un court tour de calcul.
Une tâche qui calcule une seconde pouvait donc durer des minutes. Windows est conçu, non mesuré.

Essais : `the_threads_of_service_of_a_game_read_a_class_that_keeps_a_core` (chaque fil lit sa propre
classe), `a_thread_a_person_waits_for_takes_its_turn_on_every_system` (la règle de chaque système),
`service_class_follows_system_and_levels`, `the_rules_of_each_system_keep_the_waited_worker` et
`a_waited_worker_at_prompt_runs_beside_a_service_at_prompt` (le worker de l'attente à égalité).
Sources, lues le 2026-12-20 :
[Windows, *Scheduling Priorities*](https://learn.microsoft.com/en-us/windows/win32/procthread/scheduling-priorities),
[Windows, *Priority Boosts*](https://learn.microsoft.com/en-us/windows/win32/procthread/priority-boosts),
[Windows, *Quality of Service*](https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service),
[Windows, *Priority Inversion*](https://learn.microsoft.com/en-us/windows/win32/procthread/priority-inversion),
[Chromium, `platform_thread_win.cc`](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/base/threading/platform_thread_win.cc),
[Linux, `sched(7)`](https://man7.org/linux/man-pages/man7/sched.7.html),
[Linux, table `sched_prio_to_weight`](https://github.com/torvalds/linux/blob/master/kernel/sched/core.c),
[Apple, classes de qualité de service](https://developer.apple.com/library/archive/documentation/Performance/Conceptual/power_efficiency_guidelines_osx/PrioritizeWorkAtTheTaskLevel.html).

**Poser.** Chaque thread créé par l'ordonnanceur pose sa classe **sur lui-même, en
premier**, avant tout autre code (pour les ouvriers, remplacé par l'ancien texte `053-un-ouvrier-fait-ce-qu-il-garde-avant-de-poser-sa-classe` (archive), point 2) (le système ne permet de la poser que sur le thread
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
| `off` | rien : la classe seule oriente le placement | — | macOS (seul choix : aucun épinglage n'existe) ; toute machine d'un seul niveau |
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
au repos, et la relit (`TSK-R18` évité).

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
| `Urgent` | ce qui est sur le chemin de la latence d'entrée à l'image (étapes que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` marque urgentes) | famille de frame, threads attachés qui y participent |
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
| file globale, une par bande | `BoundedQueue<u64>` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`crossbeam-queue` `ArrayQueue`) | `task.global_queue_slots` | selon qui pose et quelle bande (tableau suivant) : jamais d'attente, jamais de perte |
| emplacement de suite d'un participant | une `TaskRef`, non volable : la première tâche rendue prête par la fin d'un nœud (idée reprise de l'emplacement « tâche suivante » de Tokio, §8) | 1 | — |
| boîte de réception d'un thread attaché, une par bande servie | `BoundedQueue<u64>` | `task.attached_inbox_slots` (256) | pour un nœud de graphe : **ne peut pas déborder**, la place est réservée à l'installation (tableau suivant) ; pour une tâche à charge fixe : refus rendu à l'appelant |

**Quand la file globale est pleine : un comportement par poseur et par bande.**

| Qui pose | Quoi | Ce qui se passe | Test |
|----------|------|-----------------|------|
| un participant qui sert les bandes de frame (worker de frame, worker de service qui aide, thread `Participant`) | une tâche de bande `Urgent` ou `Frame` (lot, moitié de plage, enfant d'un nœud) | il l'exécute **tout de suite** : c'est le travail de frame qu'il ferait de toute façon ; compté `overflow_inline` | `frame_overflow_runs_inline` |
| un worker de frame | une tâche `Service` ou `Deferred`, bloquante ou non | **jamais exécutée sur place** : refus `task.queue_full` rendu à l'appelant (`spawn_*` rend l'erreur), compté ; l'appelant la garde et la repose à son cycle suivant | `background_never_runs_on_frame_worker` |
| un worker de service | une tâche `Service` ou `Deferred` | refus `task.queue_full` rendu à l'appelant, compté (même règle : une tâche bloquante exécutée sur place dépasserait `task.service.max_blocking`) | même test |
| un thread qui ne participe pas (conducteur, thread dédié, thread attaché d'un autre rôle) | toute tâche, départ d'une exécution compris | **jamais exécutée sur place** : refus `task.queue_full`, compté ; `run_graph_owned` rend alors l'entrée avec l'erreur (`RunRefused`), et le conducteur relance au cycle suivant (le lot est en retard, compté comme tout retard par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | `overflow_never_runs_on_conductor` |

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
dépend pas du nombre de files à parcourir (EX-15, `TSK-R8`).

**Le vol.** Le voleur tire un point de départ au hasard (générateur par participant) et
essaie les bits posés à partir de là ; une prise ratée par conflit se retente
`task.steal_retries` fois (défaut 1), puis il passe. Au plus la moitié des participants d'une famille cherchent en même temps
(`task.max_searching_ratio`) : les autres s'endorment au lieu de se disputer les mêmes
files (règle de Tokio, §8). Vol par groupe de cache : seulement avec
`task.pin_workers = core` (§3.4), où le participant épinglé connaît son groupe et y vole
d'abord ; conçu pour Linux et Windows, non mesuré, sans objet sous macOS.

