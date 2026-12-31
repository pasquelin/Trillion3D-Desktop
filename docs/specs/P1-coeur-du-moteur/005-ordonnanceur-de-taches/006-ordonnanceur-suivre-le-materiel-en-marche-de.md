# ordonnanceur — 3.8 Le monde pendant une étape : une seule forme pour les trois designs … 3.22 Le multijoueur par défaut : rafales, troisième graphe, pistes des canaux (DEC-136) (partie 2/2)
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md)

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
- À la place, la **relecture est une tâche de service** (à charge fixe, bande `Service`) que
  le conducteur pose à un cycle qui a lieu de toute façon (le retour d'un lot), au plus une
  fois par `task.topology.reread_interval_ms` (défaut 2 000 ms, mesuré par
  `prep-ordonnanceur` partie E, §3.25 point 8 : une relecture complète coûte 2,96 µs au p99,
  sous les 50 µs de la règle, d'où la cadence de 2 000 ms) ; il ne la fait
  jamais lui-même (§3.12). Aucun réveil de plus ; quand tout dort, rien n'est relu, et la
  relecture se fait au premier lot qui suit le réveil. Sous
  Linux (quota et masque, par `available_parallelism` et `gdt-cpus`) et Windows (masque),
  même chemin ; conçu, non mesuré.
- Commande : `task.topology.reread` (classe `control` : elle peut changer les nombres de workers) ; `task.topology.get` ne fait que lire.

**Ce qui se passe quand les nombres changent** (sans redémarrer, `TSK-R18` évité) :

| Changement | Ce qui se passe | Délai avant effet |
|------------|-----------------|-------------------|
| des workers arrivent | une tâche de service crée les threads (création hors de la frame) ; ils posent leur classe, la relisent, et volent | une frontière, plus la création d'un thread |
| des workers partent | chacun est marqué « sur le départ » : il finit **la tâche en cours** (jamais interrompue), ne prend plus rien, rend ses emprunts, laisse voler ce qui reste dans ses files (au plus ⌈log₂ k⌉ moitiés de plage par nœud en cours) et sort à son prochain repos | la fin de sa tâche en cours : rien ne la borne d'office ; le budget de lot la rend observable et nomme le nœud qui le dépasse (§3.20) |
| un worker de frame devient de service (ou l'inverse) | il repose sa classe sur lui-même à son prochain repos, et la relit | son prochain repos |

**Le démarrage d'un worker, dans l'ordre** (demande 57). Un worker neuf de service regarde
l'arrêt d'abord. Puis tout worker neuf prend son nœud de lecture des commandes, son anneau
du journal et son arène, hors de la frame. Un worker de service né dans un arrêt sort donc
sans rien prendre : ni nœud, ni anneau, ni arène, ni classe posée. Il n'alloue rien dans un processus qui
continue, par exemple dans la frame d'un ordonnanceur démarré après. Raison de l'ordre :
sous charge, des fils encore vivants peuvent tenir tous les nœuds de lecture ; un nœud pris
alors naît d'une allocation. L'essai « worker de service né dans l'arrêt » (§12) le prouve.

**Un placement changé pendant une naissance** (demande 164). Le fil qui crée un worker lit le numéro des placements, puis
calcule les unités du worker, et lui donne les deux. Le worker compare ce numéro à celui du moment à chaque repos. Un
placement changé entre ce calcul et son premier tour est donc repris à son premier repos. Lu par le worker à sa naissance,
le numéro serait déjà le neuf avec les unités d'avant. Essai :
`a_placement_changed_during_a_birth_reaches_the_worker` (`t3dd_tasks`).

Ce qui en dérive suit seul : le nombre de lots d'un nœud se calcule à chaque exécution sur
le nombre de participants **du moment** ; les tâches bloquantes permises et le budget de pas
de fond se recalculent avec la règle. Les files et les emplacements de participants sont
réservés au démarrage pour le **maximum** (`task.max_participants`, défaut `auto` : le
maximum d'unités à vie du processus, `cores_max` de chaque niveau, plus
`task.attached_participants_max`), jamais pour les cœurs disponibles à l'instant : sinon
rien ne pourrait grandir à la sortie du mode basse consommation.

**Les faits pour les réglages** (accord avec `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.6). La topologie et l'état
d'énergie sont des **faits** (`cpu.levels`, `cpu.allowed_units`, `cpu.quota`,
`cpu.available_total`, `power.low_power_mode`, `power.thermal_state`), fournis par
`t3dd_topology`. Une relecture qui change un fait le pousse au registre comme un changement ;
le registre recalcule les seuls défauts `derived(…)` qui lisent ce fait (les `task.*` de §9)
et les rend à ce design par `settings_changed`, au lot de service suivant ; la façade les
passe à `Scheduler::apply`. `task.topology.changed` est émis avec les faits changés. Un fait
qui bat (mode d'énergie qui va et vient) est lissé par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (`0ccf7b2`, §3.6), pas
ici, avec la même règle des deux côtés : **une baisse de moyens s'applique tout de suite**
(des workers sont retirés au lot de service suivant), **seule une hausse attend**
`setting.fact_settle_ms` avant d'ajouter des workers. Le moteur ne garde donc jamais plus de
workers que la machine ne lui en laisse, et ne recrée pas de threads à chaque battement.

### 3.16 Le contrat de l'arène de tâche (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.1), honoré

| Niveau | Ce que fait ce design | Coût |
|--------|-----------------------|------|
| (a) une arène de tâche | chaque participant (worker, ou thread attaché qui participe) possède son `WorkerArena` dans sa boucle ; à chaque tâche, il lit le numéro d'étape (`stage_epoch`, une lecture atomique) ; s'il a changé, il appelle `end_stage` (accès exclusif, aucune tâche en cours) ; puis il prête `TaskScratch<'t>` à la tâche par `TaskContext::scratch()`. C'est la forme A de l'essai de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, refaite dans l'essai de §3.8 | une lecture atomique par tâche ; aucun verrou ; aucune opération atomique par allocation |
| (b) partage entre les tâches d'une étape | **non offert** : pas de portée (§3.8) | — |
| demande de vidage (`trim_requested_epoch`) | lue une fois par étape, à la remise à zéro | une lecture par étape |

Un thread dédié n'a pas d'arène : il n'exécute pas de tâche.

### 3.17 Compteurs, durées, profilage, sonde

- **Compteurs de base** (toujours compilés) par participant, sur sa propre ligne de 128
  octets, écrits par lui seul avec des écritures relâchées simples (lecture puis
  écriture, aucune opération de lecture-modification-écriture) : tâches exécutées par
  bande, vols réussis et ratés, recherches vides, sommeils, réveils reçus, temps de
  rotation, débordements, attentes bloquantes. Coût visé : moins de 1 ns par tâche
  `[à mesurer : banc annoncé]` ; coupables (`task.counters`).
- **Durée par nœud** (deux lectures d'horloge par lot) : `task.node_timing`, allumée en
  développement, coupée dans un jeu livré ; elle sert l'attribution du coût par système
  (EX-9 de `002-boucle-d-image/001-frame-sommaire-et-validation.md`) et `task.graph.get`.
- **Profileur** (build instrumenté seulement, DEC-093) : chaque participant nomme son
  thread (`t3dd_profiling`), chaque tâche ouvre une zone au nom de son nœud ou de sa
  `TaskKind`. Le premier passage par une zone alloue le nom de sa fonction :
  l'ordonnanceur fait donc les sites de ses trois zones à son démarrage, avant tout thread. Sinon
  la première tâche hors d'un graphe, comme un vidage du journal, allouerait 59 octets pendant le
  jeu, quand la machine chargée retarde le thread de service (demande 405 ;
  essai `the_first_task_of_a_process_allocates_nothing`).
  Coût nul sans la feature (`t3dd_profiling`, P0). Les threads du client du
  profileur restent hors de l'ordonnanceur et ses verrous restent admis, dans ce seul
  build ; aucun chiffre publié n'en vient.
- **Sonde d'allocation par tâche** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12) : feature `allocation-probe` de
  `t3dd_tasks`, compilée seulement dans le binaire de test de C-2. La boucle exécute
  chaque tâche de frame dans une portée de comptage par thread (`allocation-counter`,
  `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §10) et note, dans une table fixe, le nom de chaque tâche qui a alloué et
  combien. La table a 256 places, réservées à la compilation : noter ne demande rien au tas (demande 222).
  Table pleine, une tâche au nom nouveau est seulement comptée ; `task.probe.status` le dit (`full`,
  `left_out`). Essai : `the_table_of_the_tasks_keeps_its_size`. Sans la feature, rien n'est compilé. Le programme de test lie `allocation-counter` et donne sa
  mesure à l'ordonnanceur (`install_allocation_probe(measure: ThreadMeasure) -> bool` ; faux si une
  mesure est déjà donnée) : lier cette crate remplace l'allocateur global, donc `t3dd_tasks` ne la
  lie jamais. Le type public `ThreadMeasure` est `fn(&mut dyn FnMut()) -> u64` : la mesure joue le
  travail une fois et rend les octets que le fil appelant, et lui seul, a demandés. Les mesures
  s'imbriquent (une tâche jouée dans une autre) : `allocation-counter` en admet moins de 64 sur
  un fil. Une allocation d'un autre fil pendant une tâche n'est jamais comptée pour cette tâche (demande 168).
  Une allocation que la tâche fait faire à un autre fil ne l'est pas non plus : `task.probe.status` le
  dit. **Source de demande 168, prouvée le 2026-12-22.** L'ancienne sonde lisait le compte de tout le programme.
  Au dernier service, le fil de service des essais `alloc_per_task` et `world_demo` appelle
  `task.probe.status`. Cet appel alloue avant de lire la liste de la sonde. Une tâche de l'image en cours
  recevait ces octets. L'ordre forcé, sur les trois commits en échec, donne les totaux 640, 1632, 1640 puis
  1696 octets. Les trois premiers sont, à l'octet près, les tailles lues dans les échecs de macOS. Avant
  l'appel, le compte n'a pas bougé pendant 200 ms. L'ordre a été forcé sous Linux seulement.

### 3.18 Mêmes résultats à 1, 2 ou 8 workers : le contrat de `WorkerLocal` et des sorties rangées

Ce qu'un participant accumule dépend de qui a volé quoi, et le découpage en lots dépend du
nombre de participants. `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` promet un rejeu exact, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` le même monde à 1 et à 8
workers : d'où trois règles, écrites dans la documentation de chaque type.

| Ce qu'on veut produire | Par quoi | Ce qui est stable |
|------------------------|----------|-------------------|
| une réduction **exactement** commutative et associative : somme, minimum, maximum d'**entiers** ; ou, et, ou exclusif de bits ; compte ; minimum d'un couple (valeur, rang de bloc) pour départager les égalités | `WorkerLocal<T>` : une cellule par participant, réduite par un nœud suivant (exclusif, ou un nœud de réduction) | le résultat, quel que soit le nombre de participants et l'ordre (l'arithmétique entière est exacte) |
| tout le reste : somme de **flottants**, liste ordonnée, premier trouvé, tampon de sortie | **sortie rangée par bloc** (`BlockOutput<T>`) : une case par bloc du plan (le plan rend `k` blocs, la sortie a `k` cases), écrite par le lot qui traite ce bloc ; le nœud suivant parcourt les cases **dans l'ordre des blocs** | le résultat : les blocs ne dépendent pas du nombre de participants ; seul le regroupement des blocs en lots en dépend, et il ne change pas l'ordre de lecture |
| ce qui ne doit pas dépendre de l'exécution du tout (changements différés) | la clé d'ordre de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : rang du nœud, rang du bloc, rang dans la tâche | l'ordre d'application |

Ce que `WorkerLocal<T>` n'a **pas** le droit de porter : un flottant qu'on additionne, une
liste dont l'ordre compte, quoi que ce soit dont le nœud suivant lirait l'ordre des cellules.
Le type ne peut pas l'interdire au compilateur ; il le documente, le relecteur le vérifie,
et le test suivant l'attrape :

**Test « mêmes résultats »** (§12) : un graphe de trois systèmes qui produisent une
réduction entière par `WorkerLocal`, une somme de flottants par `BlockOutput` et des
changements différés ; joué à 1, 2, 3, 8, 64 et 256 participants forcés, et avec
`task.test.shuffle_seed` sur dix graines : l'empreinte du résultat est identique au bit
près dans tous les cas. Une réduction de flottants faite par erreur dans un `WorkerLocal`
fait échouer le test d'au moins une graine (exemple fautif gardé dans les tests).

**`BlockOutput<T>` : qui le construit, qui le possède, qui le remet à zéro.** C'est un
conteneur ordinaire, sans lien avec le `Scheduler` (contrairement à `WorkerLocal`, qui compte
les participants) : **n'importe qui le construit** (`BlockOutput::with_capacity(cases)`, hors
d'une frame : il alloue), et **celui qui le tient le possède** — un nœud depuis sa
construction, ou le monde, qui le range dans son stockage partagé pour que d'autres nœuds le lisent
(la sortie d'un `DeferredWriter`, lue par les nœuds d'application puis à la frontière du pas
suivant, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8). Une cellule par case, à capacité gardée ; ses règles :

| Opération | Par qui, quand | Coût |
|-----------|----------------|------|
| `begin(&self, cases)` : fixe le nombre de cases de ce tour et les marque vides, **sans allocation** sous la capacité | un nœud exclusif qui précède les écrivains (barrière : aucun lot ne tourne), ou le plan du nœud écrivain ; refusé (`task.output_busy`) si une case est encore empruntée, jamais une attente | une écriture par case marquée |
| au-delà de la capacité | `begin` rend `NeedsGrowth` ; celui qui a `&mut` le fait grandir (`grow`, une allocation comptée par C-2 comme un événement hors régime, comme un archétype neuf) ; dans le stockage partagé du monde, il le garde dans une cellule qu'un nœud exclusif prend en exclusif à la barrière | une allocation, hors régime établi |
| `write(&self, block, …)` | le lot qui traite ce bloc, seul à toucher cette case | deux opérations atomiques sur la ligne de la case |
| `read_in_order(&self)` | un nœud suivant (exclusif, ou parallèle s'il ne fait que lire) | lecture des cases dans l'ordre des blocs |
| remise à zéro | le `begin` du tour suivant ; le contenu des cases garde sa capacité | — |

Rien n'est lié à une exécution : la sortie peut être écrite à un pas et lue au pas suivant,
puisque seuls les nœuds qui la tiennent y touchent, et que chaque `begin` se fait à une
barrière.

### 3.19 Les threads qui occupent un cœur sans exécuter de tâches

En P2, le thread de soumission au GPU, et en P6b le thread audio, travailleront pendant la
frame sans prendre de tâches. Avec autant de workers `Critical` que de cœurs rapides, l'un
d'eux serait délogé, et la frame attendrait son lot. Dès maintenant, tout thread attaché ou
dédié déclare, à sa création, **s'il occupe un cœur pendant la frame** (`CoreOccupancy::
DuringFrame` ou `Sleeping`, champ de `DedicatedSpec` et de `attach_current_thread`), et la
règle de §3.3 le retire des unités disponibles pour la famille de frame (`occ`). Exemple de
la table : 8 + 4 avec un thread de soumission occupant → 7 workers de frame. Le thread qui se
déclare `Sleeping` (le point d'entrée de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, le conducteur de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) n'est
pas compté. La déclaration est lisible par `task.thread.list` ; une déclaration fausse se
voit sur le banc de l'étape concernée (temps de frame avec et sans le thread), pas par une
lecture en marche (lire le temps de processeur d'un thread demande un appel au système
qu'aucune dépendance retenue n'offre aujourd'hui). P2 et P6b n'ont donc pas à amender ce
design : ils déclarent.

### 3.20 Le budget d'un lot : rendre la borne observable

« Le retard d'une tâche urgente est borné par la durée d'un lot » ne vaut que si la durée
d'un lot est connue. Rien ne la borne d'office : c'est le système qui la fait. Ce design la
rend **observable et pilotable** :

- `task.batch_budget_fraction` (défaut un seizième **de la période d'image visée**, que le
  conducteur donne par `set_target_frame_period`, comme le pas de fond) : la durée qu'un lot
  ne devrait pas dépasser, une fraction de la cadence et jamais une durée fixe (0,52 ms à 120
  images par seconde, ou sans écran à 120 pas par seconde, la cadence par défaut de
  `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, DEC-116 ; 1,04 ms à 60) ;
- le découpage s'en sert : le plan d'un nœud peut donner son nombre de lignes (`WorkPlan {
  blocks, rows }`) ; avec le **coût par ligne appris** pour ce nœud (ci-dessous), le nombre
  de blocs par lot est réduit pour tenir le budget ; sans estimation, il reste celui de §3.7 ;
- chaque lot qui dépasse le budget est compté par nœud (`task.graph.get` : dépassements,
  durée la plus longue), et émet `task.batch_overran` avec le nom du nœud, la durée et le
  budget, au plus une fois par nœud et par `task.overflow_report_interval_ms` ;
- la mesure se fait avec les deux lectures d'horloge de `task.node_timing` : quand ce
  réglage est coupé (jeu livré), les dépassements ne sont pas vus, et `task.status` le dit.

La borne d'une tâche urgente devient : **au plus le budget de lot, et chaque fois qu'elle ne
tient pas, le nœud fautif est nommé**. Même règle pour les pas de fond (§3.13 :
`task.step_overran`).

**Le coût par ligne appris, et la règle « réveiller ou garder pour soi »** (réponse à
`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `15dd586`, qui a retiré son seuil `ecs.apply.parallel_min_moves` : un nœud de
magasin rend `WorkPlan { blocks: 1, rows: Some(déplacements) }`, et c'est l'ordonnanceur,
seul à découper, qui décide).

- **Apprendre.** Pour chaque nœud, l'ordonnanceur garde le coût d'une ligne : une moyenne
  glissante (poids `task.cost_learning_weight`, défaut 1/8) de la durée d'un lot divisée
  par ses lignes. Avec `task.node_timing` allumé, chaque lot est relevé ; coupé (jeu livré),
  un lot sur `task.cost_sample_period` (défaut 64) l'est, soit deux lectures d'horloge pour
  64 lots. Un lot plus court qu'un pas de l'horloge peut se lire comme nul : il apprend alors
  le plus petit coût possible, jamais « pas encore de coût appris ». Le coût appris
  se lit par `task.graph.get`. Il suit la machine où l'on tourne, par construction : aucun
  seuil n'y est supposé (DEC-105).
- **Décider.** Quand une fin de nœud rend prêts des nœuds qui ont du travail (étape 2 de
  §3.7), le worker en garde le premier dans son emplacement de suite ; pour les suivants, il
  calcule leur coût estimé (lignes × coût par ligne appris). Si la somme reste sous
  `task.wake_worth_ratio` fois le coût d'un réveil **étalonné sur cette machine** (§3.9 ;
  défaut 2 : un réveil ne vaut la peine que si le travail qu'il fait gagner dépasse ce qu'il
  coûte, aller et retour), il les pose dans sa file locale **sans réveiller personne** et les
  enchaîne lui-même ; sinon il réveille selon la politique de §3.9, et les autres volent.
  Un nœud sans estimation (pas de `rows`, ou pas encore de coût appris) compte comme « vaut
  un réveil » : c'est le comportement de §3.9, sans changement.
- **Un nœud d'un seul bloc** (`blocks: 1`, le cas d'un nœud de magasin) n'est jamais coupé ;
  la règle ne décide que de qui l'exécute. Plusieurs nœuds de magasin d'un même point
  d'application sont donc répartis quand ils sont lourds, enchaînés sur un worker quand ils
  sont légers, sur le seul critère de leur coût estimé face au réveil de la machine.
- Test : `light_nodes_stay_on_one_worker` (cent nœuds de magasin d'une ligne : aucun réveil ; l'essai
  pose lui-même le coût du réveil : il juge la règle, pas l'étalonnage de la machine, que §3.25 point 5 mesure),
  `heavy_nodes_spread` (huit nœuds de 10⁵ déplacements : au moins deux participants ; l'essai pose
  aussi le coût du réveil, qu'une machine chargée peut étalonner au-dessus des déplacements, demande 383).
  `[à mesurer : bench/ordonnanceur, « équilibrage », pour `task.wake_worth_ratio`]`.

### 3.21 Une topologie donnée, pour les tests et les autres machines

`read_topology` est remplaçable par une topologie **donnée** :

- en test : `CpuTopology::from_description(&TopologyDescription)` construit une topologie
  depuis une description (niveaux, cœurs, fils, capacités, quota, masque), sans lire le
  système ; `plan_workers` est une fonction pure, testée sur la table de §3.3 (essai
  `rule-essai`) ;
- pour jouer une autre machine sur celle-ci : **un seul mécanisme, celui des faits donnés**
  de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.6 — `setting.facts_override` (un fichier de faits au format des
  machines synthétiques, `writer = author`, rechargement de l'hôte), `--fact` au lancement,
  `setting.fact.simulate` en marche. La façade construit alors la topologie par
  `CpuTopology::from_description` à partir des faits donnés au lieu de la lire, et les défauts
  dérivés des `task.*` suivent ces faits comme ils suivraient la machine. Ce design n'a
  **plus** de réglage `task.topology.override` : deux façons de décrire une autre machine,
  dont l'une échapperait aux défauts dérivés, seraient une source d'écart. `task.topology.get`
  dit d'où vient la topologie (`read`, `given`) ; `task.topology.plan`, en lecture seule, dit
  ce que la règle donnerait pour une description passée en argument, sans rien changer ;
- les nombres de workers se forcent aussi directement (`task.frame_workers = 64`), pour la
  suite de tests jouée à 1, 2, 3, 64 et 256 participants (exactitude, pas vitesse : sur une
  machine de 12 cœurs, 256 participants s'y partagent le temps).

### 3.22 Le multijoueur par défaut : rafales, troisième graphe, pistes des canaux (DEC-136)

Tout est pensé pour le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du
serveur et ne paie rien pour eux (DEC-136 et sa précision du 2026-11-18). Ce que cela demande à
l'ordonnanceur se fait **avec ce qu'il a déjà** ; cette section le dit, et ce qu'il faut tester.

**Une rafale de resimulation est une exécution ordinaire** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15). Le lot de rafale
d'une piste qui prédit part par `run_graph_owned` sur son **graphe de resimulation**, en bande
`Urgent` (l'image suivante attend l'état corrigé, §3.6) ; son premier nœud exclusif ramène le
monde au pas visé ; le nœud final réarme le graphe n fois (`RepeatStep`, §3.7), sans repasser par
le conducteur, sur le même worker quand les pas rejoués ont peu à faire (l'enchaînement de §3.7).
Une rafale étalée sur deux lots s'arrête par `Finish` avec ses pas joués, et la suivante repart
de là. **La base de versions continue de croître** à travers une rafale, alors même que le
monde revient en arrière : les lignes remises sont marquées à des versions neuves (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
§3.17), jamais à d'anciennes, et aucune marque ne recule.

**Un troisième graphe par piste qui prédit.** Une piste qui prédit (rôle `predicting`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) a son graphe de pas, son graphe
de service et son graphe de resimulation (« deux graphes par piste », §3.7, devient « deux, et
un troisième pour une piste qui prédit »). Les trois ne tournent jamais en même temps : le monde
de la piste est dans l'entrée de l'un d'eux. Le troisième est compilé, lié et installé comme les
autres (trois temps, §3.7) : compilé hors de la frame par un travail de fond ; **lié et installé
par S6** du lot de service, comme le graphe de pas (aucune rafale n'est alors en vol), ou **lié
par S2** pour une piste qui naît `predicting`, et installé par le conducteur au retour du lot,
avec ses deux autres graphes ; `frame.resim.enable` attend le point de service suivant
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 ; amendement du 2026-11-19) ; la table des graphes grandit par segments, rien de
neuf. Une piste qui ne prédit pas n'en a pas : un jeu solo, un serveur et une piste d'autorité
n'en paient rien.

**La marche liée de pistes appariées** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) se règle **dans le conducteur, dans les
deux sens**, pas dans l'ordonnanceur : avant chaque lot de pas de l'une ou l'autre piste, le
crochet de la paire dit combien de pas lancer, ou « pas encore ». L'autorité ne joue que des pas
que le miroir a finis ; le miroir ne prend jamais plus de 2 × `frame.sim.max_ticks_per_job` pas
d'avance ; une piste qui attend est redemandée à la fin de chaque lot de pas de l'autre, et
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 montre que les deux ne peuvent pas attendre ensemble. L'ordonnanceur ne voit
que des lots ordinaires, lancés par `run_graph_owned` quand le conducteur les décide ; il n'a
ni attente entre lots à tenir ni `run_graph_after` à armer pour cela. Les actions copiées d'un
miroir vers son autorité passent par la `PairQueue` de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16 : une voie
`SpscRing` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) par commande de jeu, un seul producteur (le nœud 1 du miroir) et un seul
consommateur (le nœud 1 de l'autorité), sans verrou, sur des workers qui peuvent être
différents ; la règle (a) garantit que le consommateur ne lit un pas qu'après que le producteur
l'a fini. Rien à tenir pour l'ordonnanceur, et c'est voulu : la règle tient en un seul endroit.

**Beaucoup de pistes : les canaux d'un serveur** (P9b, plusieurs mondes par processus). Chaque
piste a au plus un lot en vol ; le conducteur lance les lots dans l'ordre de leurs échéances
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5) ; dans une bande, leurs tâches se volent comme les autres. Aucune piste n'en
affame une autre : un lot est borné (`frame.sim.max_ticks_per_job` pas), et un worker libre prend
la plus ancienne moitié de plage disponible, d'où qu'elle vienne (§3.6). Ce que ce design donne
de plus à P9b : la durée par nœud (§3.17) se lit par graphe, donc **par piste et par canal**
(`task.graph.get`). Cible, à mesurer : 64 pistes d'un petit monde à 120 pas par seconde, retard
p99 de chaque piste sur son échéance au plus un pas nominal tant que la charge totale reste sous
80 % des workers `[à mesurer : bench/ordonnanceur, partie « canaux »]`.

**Les travaux du réseau hors de la frame** (P9). Le transport tourne sur des **threads dédiés**
(`spawn_dedicated`, §3.11), classe `Economy` ou `Normal` selon sa mesure, reliés à la frontière
de chaque piste par des files bornées sans verrou (`BoundedQueue` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), réveillés comme
le point d'entrée de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`OutboundWaker`) : la même forme que `t3dd_link`, rien à
ajouter ici. Le travail « que dire à qui » est un nœud parallèle par destinataire, qui lit le
monde sans l'écrire et range ses sorties dans un `BlockOutput` (§3.18). Le simulateur de
conditions réseau de P9 est un décorateur du transport, sur le même thread.

**L'ordre reste indépendant des workers** pour tout ce qui entre dans le monde (§3.18) : il vaut
dans le graphe de resimulation comme dans le graphe du pas.

