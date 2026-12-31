# reglages — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 2/2)
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

### Réponses aux « Attendu de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` » des autres designs

| Design, point | Réponse |
|---------------|---------|
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` 1 : déclarer ses réglages par ce mécanisme ; `t3dd_settings` ne dépend pas de `t3dd_ecs` | **acceptée.** `t3dd_settings` ne dépend que de `t3dd_reflect`, `t3dd_command` et du socle ; la publication passe par le trait `SettingsPublisher`, que le monde implémente (§4). `t3dd_ecs` déclare ses réglages `ecs.*` par la macro ; `ecs.chunk.*` reçoit un défaut dérivé des caches (DEC-105) |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` 2 : le monde copie les réglages d'un module dans une ressource à chaque changement, au point de service ; la version de la ressource réveille les systèmes réactifs | **acceptée sur la forme, modifiée sur le moment, et accordée** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `dca7ceb` : une ressource des valeurs résolues par piste, écrite à la frontière ; le registre reste à la façade) : la copie se fait à l'**étape 1c** du pas, pour un numéro de pas exact par monde (§3.9). Le registre fournit la version, les valeurs typées et les bits des champs changés |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` 3 : bornes, unités et documentation viennent de `t3dd_reflect`, sans seconde description | **acceptée et accordée** : `#[reflect(range(..), unit = "…")]` ; le défaut s'écrit une fois dans `#[setting(default = …)]`, la réflexion le reprend par `TypeDesc::default_value` (rempli à partir du `Default` du type, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) ; les fichiers de réglages se lisent par `ReflectReader` de `t3dd_reflect`, sans `serde` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `5734fe3`, §3.14 et §4 ; §3.11) |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` 1 : réglages résolus mis à jour à l'étape 1c de chaque pas, après les commandes | **acceptée, avec une précision** : l'étape 1c **applique** une version déjà résolue (écritures de champs), elle ne résout rien ; la résolution se fait dans la tâche de réglages (§3.10). L'ordre « après les commandes de 1a et 1b » convient |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` 2 : ses réglages ; la portée « scène » pour `frame.sim.rate_hz` et `frame.time_scale` ; changement de cadence au point de service (nouvelle ancre) | **acceptée, et le pas est fixé ici.** Ces deux réglages sont `scope = track` ; `frame.sim.rate_hz` est `simulation` (rejeu). **`frame.sim.rate_hz` se déclare `takes_effect = reload(resource("track_clock"), reason = "the step duration changes only with a new anchor")`** : la nouvelle valeur est résolue tout de suite et se lit comme « en attente » ; le lot de service de la piste pose la nouvelle ancre et fait d'elle la valeur qui tourne ; elle vaut **à partir du premier pas qui suit ce lot de service**, et ce pas est relevé. Aucun pas ne voit donc une cadence que son horloge n'applique pas. `frame.time_scale` reste immédiat (étape 1c). La forme `auto` d'un défaut demandée par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` est le défaut `derived` (§3.3), qui peut lire d'autres réglages autant que des faits, et dont `setting.describe` affiche la règle et ce qu'elle lit ; les défauts `auto` dérivés de la cadence (`frame.sim.max_ticks_per_job`, et par lui `max_backlog_ticks`, `max_pending_ticks`) suivent le rechargement de `track_clock` (§3.10). Prise d'effet confirmée par l'agent qui conduit le chantier : `reload(resource("track_clock"))`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` s'aligne |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` 3 : réglage par piste, clé suffixée `frame.sim.rate_hz@apercu`, à défaut la piste principale | **acceptée comme adresse, refusée comme nom de réglage** : un réglage `scope = track` a une valeur par monde ; `nom@piste` adresse une entrée de session et une lecture ; sans piste, une écriture de session vaut pour tous les mondes, et une lecture rend une ligne par piste, pas seulement la principale (§3.4) |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` 1 : `task.*` déclarés par ce mécanisme ; la façade construit `SchedulerConfig` des valeurs résolues | **acceptée** |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` 2 : un changement `task.*` immédiat arrive, la façade le transmet à `Scheduler::apply` | **acceptée** : par `settings_changed` du module de l'ordonnanceur, au nœud S3 du lot de service (§3.10), y compris quand le changement vient d'un fait (topologie relue) |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` 3 : le test de couverture vérifie que la valeur déclarée est la valeur effective au démarrage | **acceptée** : `declared_default_is_running_value`, pour chaque ensemble, sur chaque machine synthétique |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` 4 : `t3dd_tasks` déclare-t-il lui-même, ou par une donnée que la façade inscrit ? | **lui-même** : `t3dd_tasks` est en couche 1 et peut dépendre de `t3dd_settings`, qui ne dépend pas de lui (§3.3). Seule `t3dd_topology` (couche 0) passe par la façade, et elle n'a pas de réglage : elle **fournit des faits** |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` 5 : faits de cœurs par niveau et caches, fournis par `CpuTopology`, défauts `auto` des `task.*` tirés par `from_fact` | **acceptée et étendue** : les faits suivent les niveaux de `CpuTopology`, quel qu'en soit le nombre, avec les cœurs **disponibles** ; `from_fact` s'appelle `derived(…, reads = […])` ; un défaut dérivé accepte la valeur `auto` dans toute source ; il est recalculé quand la topologie relue change (§3.6) |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (troisième passe) : la topologie relue en marche, avec unités permises et quota ; `t3dd_tasks` dépend de `t3dd_settings` (repli : la façade) ; droit « auteur » pour `task.topology.override` | **acceptée** pour la relecture (tâche du lot de service, chaque fait changé poussé au registre, défauts dérivés de `task.*` recalculés, §3.6) ; **acceptée** pour la dépendance (pas de repli) ; **tranchée** pour l'override (accord final, point 7) : un seul mécanisme, les faits donnés (`setting.facts_override`, `--fact`, `setting.fact.simulate`, `writer = author`), d'où la façade construit `CpuTopology::from_description` ; `task.topology.override` disparaît |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`13a337d`, §13) : le fait `cpu.occupied_units`, fourni par `t3dd_tasks` (unités qu'occupent les threads attachés ou dédiés), qui vaut 0 en P1 | **acceptée** : ligne ajoutée à la table des faits (§3.6), fournisseur `t3dd_tasks`, **change en marche** (un thread attaché qui arrive ou part, à partir de P2) ; poussé au registre comme les autres faits, il recalcule les défauts dérivés qui le lisent (le nombre de workers de frame en premier) |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (troisième passe) : défauts dérivés pour les arènes, les pools et les anneaux du journal ; table à la forme de ce design ; `EngineCoreSettings` ; `settings_changed`, `start`, `stop`, `trim` en tâches de service ; ordre de démarrage | **acceptée** ; l'ordre de démarrage de `001-core-sommaire-et-validation.md` §3.7 fixe la lecture des fichiers au démarrage sur le thread de la façade (§3.11) ; `settings_changed` en tâche de service avec son `ServiceContext` (§3.10) |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (troisième passe) : table refaite, `link.enabled` retiré, verbe `reload`, domaine `setting`, avertissements en codes `domaine.raison`, lecture pilotée par la réflexion, §3.15 « plusieurs pistes », `scope = track \| global` | **acceptée** : les écritures de réglages sont `scope = global`, acceptées à la frontière de la piste principale, exécutées par le nœud S1 du lot de service (§3.10) ; un système ne peut pas envoyer d'écriture de réglage : `SystemSendable` n'est implémenté que pour les commandes `scope = track`, donc `DeferredWriter::send` la refuse à la compilation, et `command.not_sendable_from_system` couvre les chemins sans type connu (décidé, question 6, DEC-108) |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` 6 : la portée « moteur » est le défaut, chaque réglage nomme une autre portée | **acceptée** ; à quoi s'ajoute DEC-105 : `task.service_workers_max` (« 4, les cœurs efficacité des puces Apple courantes ») devient une règle dérivée ou passe `machine = none` avec une raison qui ne tient pas à la machine ; de même `task.max_participants = auto` est dérivé, `task.service.max_blocking` (« la moitié des workers de service ici ») est dérivé du nombre de workers de service |
| `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.11 et §13 (« `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` : §3.11 ») | **acceptée** : domaine `setting`, commandes génériques, `unchanged`, avertissements dans `warnings`, `setting.changed` seulement sur changement effectif, classes d'effet, `module_absent` et `module_off` (§3.2, §3.8, §9) |
| `001-core-sommaire-et-validation.md` §3.9 (ligne `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) : sa table de réglages ; l'étape `declare` qui inscrit les réglages d'un module ; réglage d'un module absent inexistant, d'un module éteint lisible | **acceptée** (§3.2) ; ce que sa table doit changer est ci-dessous |
| `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §13 : déclarer le fait `os.user_data_dir` (dossier de données de l'utilisateur, jamais un cache), à côté de `os.user_cache_dir` et `os.user_runtime_dir` ; repli écrit chez lui en attendant | **acceptée** (2026-11-17, après la porte) : les quatre dossiers de l'utilisateur sont des faits du §3.6 (`os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir`), fournis par la façade, absents quand le système n'en donne pas ; `persist.backup_dir` dérive d'`os.user_data_dir` et `persist.no_data_dir` couvre le cas absent. Son repli (calcul dans `t3dd_command`) peut tomber dès que `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` les fournit |

### Attendu de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`

1. **Ordre de démarrage** (accordé, `001-core-sommaire-et-validation.md` §3.7) : faits de la machine,
   `EngineCoreSettings`, `declare` des modules, lecture des fichiers et gel, ordonnanceur,
   valeurs passées aux crates de couche 0, `start` des modules, conducteur. Avant le gel,
   le socle tourne sur les défauts déclarés et les règles dérivées.
2. **Réglages de couche 0.** La façade déclare un ensemble (`EngineCoreSettings`, domaines
   `memory`, `journal`, `name`, `id`, `module`, `engine`) pour `t3dd_alloc`,
   `t3dd_journal`, `t3dd_collections` et `t3dd_base` ; à côté, `CommandCoreSettings`, les
   réglages de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` pour `t3dd_command` (accordé, `001-core-sommaire-et-validation.md` §3.7 et §9 ;
   `CommandSettingsValues` à sa construction, puis `Registry::apply_settings` depuis
   `settings_changed`, §3.3) ; elle leur passe des valeurs ordinaires
   au démarrage et à chaque version.
3. **`settings_changed`.** Un appel facultatif de `RunningModule`, au nœud S3 (modules) du
   lot de service, avec son `ServiceContext`, quand le nœud S1 a produit une version
   (accordé : `001-core-sommaire-et-validation.md` §3.7 et §4) :
   `fn settings_changed(&mut self, set: &'static SettingSetDecl, changed: &FieldBits,
   values: &dyn SettingSetValue)`, appelé seulement pour les ensembles changés, et au
   `start` avec tous les champs marqués (§3.10).
4. **Le registre est tenu par la façade**, passé au conducteur ; la façade fournit la
   tâche de réglages (le nœud S1 du lot de service de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) et la file des
   réglages.
5. **Copies publiées.** Au `start` d'un module et à la naissance d'un monde, au point de
   service de la piste, la façade insère dans le monde les copies publiées des ensembles
   du module ; elle les retire au `stop` et à la mort du monde.
6. **Faits du socle** (§3.6) — **accepté en entier** par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`ee9006c`, §6.3, §6.4,
   §13), avec un écart qu'il dit : sous Windows, la limite d'objet de tâche n'est pas lue en
   P1 (aucune interface sûre), la mémoire permise y vaut la physique. Le contrat : `os`, `os.version`, `arch`, `memory.total_bytes`,
   `memory.page_bytes`, `cpu.cache_line_bytes`, `host.*` ; les niveaux de cœurs et
   l'énergie viennent de `t3dd_topology`. La façade pousse un fait qui change.
   **Quatre faits de plus, ajoutés après la porte (2026-11-17)** : `os.user_config_dir`,
   `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir` (§3.6), que la façade lit
   au démarrage avec les autres faits `os.*` ; demandés par `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §13 pour
   `persist.backup_dir`, `link.socket_dir` et `cli.catalog_cache_dir`, et lus ici par
   `setting.user_file`. Acceptés par `001-core-sommaire-et-validation.md` (§3.7, étape 1 ; sa table des attentes de
   `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` au §13 ; son lot L7).
   **Deux faits mémoire de plus, demandés à `t3dd_alloc`** (DEC-105 : la mémoire comme le
   processeur, ce que le processus a le droit d'utiliser, pas ce que l'hôte possède) :
   (a) `memory.allowed_bytes`, la plus petite de la mémoire physique et de la limite posée
   au processus (Linux : limite de mémoire du groupe de contrôle du processus ; Windows :
   limite de l'objet de tâche ; macOS : aucune limite par processus exposée, donc la
   mémoire physique), lue avec `read_machine_memory_facts` puis **relue à l'intervalle de la
   pression**, dans la même tâche de service ; (b) `memory.pressure`, le niveau que
   `001-core-sommaire-et-validation.md` §6.4 publie déjà (`pressure()`, `memory.pressure.changed`) : la façade le pousse
   au registre quand il change, sans seconde lecture. La source d'événements que pose la
   question 8 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ne change rien à ce contrat : lue par interrogation ou par
   événement, la pression arrive au registre comme un fait. `t3dd_alloc` fournit ces faits
   comme `t3dd_topology` fournit ceux du processeur ; le journal (`journal.rings_max_bytes`,
   0,1 % de la mémoire) et toute règle « par Gio » lisent `memory.allowed_bytes`, pas la
   mémoire physique. Enfin, la commande `memory.pressure.simulate` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et le fait
   simulé `memory.pressure` (`setting.fact.simulate`) doivent être une seule chose (l'une
   alias de l'autre, au choix de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : un seul moyen de mentir au moteur sur la
   machine (§3.6), et une pression simulée que voient à la fois le vidage des caches et
   les réglages qui lisent le fait.
7. **Profil de lancement.** `HostProfile` et `HostKind` passés au `SettingsBuilder` : défauts
   `by_host`, droits du jeu livré.
8. **Ta table « Réglages » (§9)** : (a) la portée « moteur » n'est pas une source où l'on
   écrit ; chaque réglage nomme au moins une autre source ; (b) les prises d'effet
   « démarrage » et « création du pool » deviennent `reload(host)` et
   `reload(resource("<pool>"))`, avec leur raison ; (c) `module.<nom>.initial_state` et
   `journal.level.<canal>` sont des réglages à clé (§3.3) ; (d) `id.session_seed` :
   source session seulement, `reload(host)`, `simulation` ; (e) `math.deterministic` :
   réglage de build, option `deterministic` de `t3dd_math` (§3.13) ; (f) un `writer` pour
   chacun ; (g) **DEC-105** : `memory.arena.initial_bytes` (« 1 Mio par worker »),
   `memory.pool.default_block_bytes` (« 4 pages »), `journal.thread_ring_records`
   et `journal.max_writer_threads` (« 64 ») reçoivent soit une
   règle dérivée (de la page, des caches, du nombre de cœurs disponibles), soit
   `machine = none` avec une raison qui ne tient pas à la machine de mesure.
9. **Annuaire des modules** : le même que pour les commandes, pour répondre
   `command.module_absent` à un réglage d'un module absent.
10. **Le lot d'outillage LT** (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` `ee9006c` §14), seul propriétaire de `xtask/**` et de
    `tools/check.sh`, porte ce qui était le lot L5 de ce design (§14) : `dev.hardcoded.check`
    et les étapes `hardcoded` et `settings-coverage` (accordé : il les a inscrites).
11. **Allocateur de comptage par thread** : déjà demandé par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; ce design
    s'en sert pour `step_1c_allocates_nothing` et `settings_task_allocates_nothing_in_steady_state`.

### Attendu de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`

1. **Domaine `setting`** du socle, possédé par `t3dd_settings` ; `scene.setting.*` dans le
   domaine `scene`.
2. **Les écritures de réglages en `scope = global`** (§3.15 de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, accordé) ;
   l'enveloppe d'une écriture de réglage porte le numéro de version du registre ; un système
   ne peut pas envoyer d'écriture de réglage (accordé, `391a616` §3.15 et §4 : `SystemSendable`
   implémenté par la macro pour les seules commandes `scope = track`, d'où un refus à la
   compilation par `DeferredWriter::send`, et `command.not_sendable_from_system` sur les
   chemins sans type connu). Appliqué ici ; décidé par le mainteneur (question 6, DEC-108).
3. **Le verbe `reload`** ajouté à la liste de §9.3 : « relire depuis le disque et
   appliquer ».
4. **Avertissements typés** dans l'enveloppe (§9).
5. **Le rédacteur de schémas** accepte des mots-clés d'annotation propres aux réglages
   (`x-t3dd-*`, §3.14) et la valeur réservée `auto` d'un défaut dérivé ; le schéma des
   réglages est construit une fois et mis en cache par empreinte, comme le catalogue.
6. **La lecture des arguments par la réflexion** (voie (a) de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) : le même
   lecteur de valeurs lit le JSON des commandes et le TOML des réglages (§3.11).
7. **Le banc de parité** expose un moyen d'appeler une commande par chacune des trois
   surfaces dans un test, pour l'aller-retour de C-9.
8. **Le relevé des appels** note, pour une écriture de réglage, son pas et son rang dans
   l'ordre du conducteur, sa version, et le pas d'application de chaque piste (§3.10).
9. **Ta table « Réglages » (§9.4)** : (a) la portée « moteur » seule ne suffit pas ; (b)
   prises d'effet : « rechargement (redémarrage du point d'entrée) » → `reload(module)` du
   module `link` ; « au prochain abonnement », « nouvelles connexions », « à la prochaine
   liste » → immédiat ; « à la génération », « au lancement de `t3dd serve --http` » →
   `reload(host)` de l'outil ; (c) **`link.enabled`** fait double emploi avec
   `module.link.initial_state` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : un seul réglage ; (d) le domaine `surface`
   n'est pas dans la liste des domaines de §9.3 ; (e) un `writer` et `machine = none` (ou
   une règle) pour chacun : `link.thread_stack_bytes` est le seul qui pourrait dépendre de
   la machine.
10. **Les réglages de l'outil `t3dd`** (`http.*`, `mcp.*`, `utcp.*`, `cli.*`) : l'outil lie
    `t3dd_settings` et a ses propres sources (défaut, fichier utilisateur, session).

### Attendu de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`

1. **Ressources** : une copie publiée par ensemble et par monde, lue en lecture partagée
   dans les systèmes, écrite seulement à l'étape 1c par `SettingsPublisher` (que le monde
   implémente) ; marque de version qui réveille les systèmes réactifs ; coût d'obtention de
   la ressource par exécution d'un système.
2. **Réflexion** : les attributs `range`, `length`, `pattern`, `unit` et la documentation ;
   `#[reflect(default)]` qui reprend le `Default` du type au lieu d'un second défaut ; les
   types admis d'un réglage (§3.3) ; le lecteur de valeurs piloté par les descripteurs
   (voie (a)), qui accepte un arbre de valeurs avec leurs positions, refuse toute
   conversion entre genres et rend la position de chaque erreur.
3. Un **test de compilation** : une structure de réglages qui contient un type à mutabilité
   intérieure est refusée.

### Attendu de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`

1. **L'étape 1c** applique la version déposée pour ce pas (§3.9) ; la file datée de chaque
   piste accepte une entrée « version v », datée au premier pas non commencé ; le rejeu la
   force au pas relevé.
2. **Le lot de service** qui suit un lot de la piste principale (accordé, `b388049` §3.8) :
   le conducteur décide seulement de le lancer, quand des entrées attendent et que le
   registre est rentré ; le **nœud S1** écrit le registre et dépose la version dans la file
   datée de chaque piste ; le **nœud S3** (modules), après S1, appelle `settings_changed` des
   modules dont un ensemble a changé. Le conducteur n'écrit pas le registre et n'appelle
   aucun module.
3. **La préparation du rendu** copie, à l'extraction, les ensembles de réglages qu'elle lit
   dont la marque de version a avancé (§3.9).
4. **Réglages par monde** : `frame.sim.rate_hz` et `frame.time_scale` déclarés
   `scope = track` ; l'adresse `nom@piste` ; `frame.sim.rate_hz` en
   `reload(resource("track_clock"))` : la nouvelle cadence vaut à partir du premier pas qui
   suit le lot de service de la piste, qui pose la nouvelle ancre (réponse « `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` 2 »
   ci-dessus).
5. **Commandes doublons** : une commande `frame.set_fixed_step` doublerait `setting.set` :
   la supprimer, ou n'en faire qu'un alias qui écrit la source session par `setting.set`.
6. **Les nœuds du lot de service** où passent la naissance et le retrait d'un monde et le
   démarrage, l'arrêt et le rechargement d'un module (accordé, `f7c95d5` §3.8) : S2, après
   avoir créé le monde, appelle `track_born(track, scene)` sur le registre et insère les
   copies publiées qu'il rend, avant le pas 0 ; au retrait, S2 appelle `track_removed(track)` ;
   S3 insère et retire les copies d'un module qui démarre ou s'arrête. Le second argument de
   `track_born` est la table de réglages de la scène, préparée par le chargement et portée
   par la commande qui crée la piste.

### Attendu de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`

1. **Le lot de service** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8), dont le nœud S1 reçoit le registre
   possédé (un à la fois, garanti par la
   propriété), et des tâches de fond pour lire, analyser, comparer et écrire les fichiers,
   et pour libérer les anciennes valeurs.
2. **Faits** : `CpuTopology` par niveaux, quel qu'en soit le nombre, avec cœurs
   disponibles et maximum, caches par niveau, mode d'énergie et état thermique ; la
   relecture qui change un fait le pousse au registre (§3.6).
3. **Ses réglages** déclarés par `t3dd_tasks` lui-même, avec les défauts dérivés de §3.3 et
   la liste DEC-105 de la réponse au point 6 ci-dessus ; les règles de §3.3 de
   `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` deviennent les fonctions `derived`.

### Attendu de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`

1. **Source « scène », par monde** : le document de scène **racine de chaque monde** porte
   une table de valeurs de réglages `scope = track` (nom, valeur typée) ; les documents
   inclus n'en portent pas (ou la règle que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` choisit, écrite) ; au chargement, la
   table est lue par le lecteur de valeurs, validée, et échangée par la tâche de réglages.
2. **Commandes** `scene.setting.set`, `scene.setting.clear`, `scene.setting.list`, classe
   `edit`, un pas d'annulation par appel ; un réglage global y est refusé
   (`setting.source_not_allowed`).
3. **Rien de perdu** : la valeur d'un réglage d'un module absent est gardée dans le
   document et signalée.
4. **Un lecteur commun et le même analyseur de base** (accordé, accord final point 6) :
   `ReflectReader` de `t3dd_reflect` (sans `serde`) ; TOML 1.1 des deux côtés ; `toml_edit` ici, `toml_parser`
   en flux pour la scène, sur la même `toml_parser` (épinglée) et la même `winnow` (tenue par
   `Cargo.lock`), montées ensemble (§3.11, la décision 2 (`177-reglages-decision-002-epinglee-dans-workspace-dependencies.md`)).
5. **Le moment où la table d'une scène vaut** : dès le pas 0 d'un monde qui naît de son
   document ; sinon à l'étape 1c du premier pas de sa piste qui suit le lot de service qui
   l'a échangée (§3.11).

### Ce que ce design laisse à `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3)

Le nombre, les noms, les groupes et les valeurs des niveaux ; le sélecteur global et sa
**règle dérivée** pour une machine inconnue ; la mesure de la machine et son fait ;
l'adaptation en cours de jeu ; les profils livrés avec le moteur ; leur correspondance à
l'export.

### Points ouverts, à traiter par amendement après la porte

Besoins apparus au tour de clôture ; ils ne sont pas demandés aux autres designs avant la
porte. Pour chacun, le repli que ce design applique en attendant.

| Point | Envers | Repli appliqué en attendant |
|-------|--------|-----------------------------|
| Le registre doit apprendre qu'un fichier de réglages qu'il a lu vient d'être remis par `backup.restore` (§9) : un événement `backup.restored {path}`, ou un appel au domaine propriétaire du chemin | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 (aucun événement à la remise dans `1a9ad54`) | la remise ne relit rien côté réglages : `setting.file.list` et `setting.file.check` montrent que le fichier a changé sur le disque (empreinte) ; `setting.file.reload {path}` le relit et applique ; d'ici là, toute écriture par commande sur ce fichier est refusée par `command.conflict`, avec la commande qui le relit (§3.11). Rien n'est écrasé ni perdu en silence ; l'effet de la remise attend seulement un appel de plus |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`f7c95d5` §3.8) écrit `track_born(track)` ; ce design a besoin du second argument, la table de réglages de la scène préparée par le chargement, portée par la commande qui crée la piste | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | l'API de ce design garde `track_born(track, scene: Option<PreparedSource>)` ; si la commande de S2 ne porte pas la table, S2 appelle `track_born(track, None)` et la scène remet sa table comme source préparée dans la file des réglages : elle vaut alors à l'étape 1c du premier pas de la piste qui suit le lot de service suivant, au lieu du pas 0 ; la piste naît en pause (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8), donc aucun pas de jeu ne tourne sans elle |

### Questions pour le mainteneur

Formulées comme des choix, la recommandation en premier, avec ce que chacun change pour
l'auteur d'un jeu. **Les huit sont tranchées** (DEC-108, DEC-127) ; elles restent ici avec leur
réponse, pour la trace. La question 9, née de la préparation de la validation, est au début du
§13 (« Préparation de la validation ») ; elle est tranchée en (a) par DEC-224.

1. **Le choix du joueur face aux valeurs d'une scène** :
   (a) **recommandé** — pour un réglage que l'auteur laisse au joueur, le choix du joueur
   l'emporte sur la scène et sur le projet ; ce qui fait l'ambiance d'une scène, l'auteur
   le marque « réservé à l'auteur » et le joueur ne peut pas le changer ;
   (b) la scène l'emporte toujours sur le joueur.
   *Pour l'auteur d'un jeu :* avec (a), un joueur qui baisse la qualité voit toujours
   l'effet, et l'auteur protège ce qui compte pour lui en un mot ; avec (b), une scène peut
   annuler sans le dire un choix du joueur.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le choix du joueur
   l'emporte sur la scène et le projet, sauf pour ce que l'auteur marque « réservé à l'auteur ».
2. **Une préférence du joueur égale au réglage par défaut** :
   (a) **recommandé** — tout choix du joueur est gardé, même égal au défaut du moment ;
   (b) seules les différences avec le défaut sont gardées.
   *Pour l'auteur d'un jeu :* avec (a), une mise à jour du jeu qui change un réglage par
   défaut ne change pas ce que le joueur avait choisi ; avec (b), le fichier est plus
   court, mais le joueur peut voir ses choix changer après une mise à jour.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Tout choix du joueur
   est gardé, même égal au défaut du moment.
3. **Le fichier de réglages du joueur dans un jeu livré** :
   (a) **recommandé** — un fichier texte lisible, que le joueur peut ouvrir et modifier ;
   chaque ligne est vérifiée, une ligne fausse est signalée et ignorée, jamais de
   plantage ;
   (b) un fichier illisible pour le joueur.
   *Pour l'auteur d'un jeu :* avec (a), ses joueurs peuvent régler à la main ce que le menu
   ne propose pas, dans les limites qu'il a fixées ; avec (b), seul le menu du jeu change
   les réglages.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le fichier du joueur
   est un texte lisible ; une ligne fausse est signalée et ignorée, jamais un plantage.
4. **Ce qu'un joueur peut changer dans un jeu livré, y compris par la ligne de commande** :
   (a) **recommandé** — seulement les réglages que l'auteur marque « au joueur », par le
   menu, par son fichier et par la ligne de commande ;
   (b) les mêmes, mais pas par la ligne de commande ;
   (c) tout réglage.
   *Pour l'auteur d'un jeu :* avec (a), il décide réglage par réglage de ce qui est ouvert,
   et un lanceur ou un outil de test peut passer ces réglages au lancement ; avec (c), un
   joueur peut changer des réglages qui touchent le jeu lui-même.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Dans un jeu livré,
   seuls les réglages marqués « au joueur » se changent, par le menu, le fichier et la ligne
   de commande.
5. **Le contrôle automatique des valeurs écrites en dur dans le moteur** :
   (a) **recommandé** — il bloque la fusion d'un lot, avec une courte liste de valeurs
   admises (0 et 1) et les constantes nommées et justifiées ;
   (b) il avertit seulement, et la relecture de conformité tranche.
   *Pour l'auteur d'un jeu :* avec (a), tout ce que le moteur fait se règle, garanti par la
   CI ; avec (b), une valeur figée peut passer et ne se découvrir que quand il voudra la
   changer.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le contrôle bloque la
   fusion d'un lot ; il entre au lot d'outillage LT de `001-core-sommaire-et-validation.md` (§3.15, §14 ligne L5).
6. **Le code du jeu peut-il changer un réglage en pleine partie, depuis la simulation ?**
   (a) **recommandé** — non : un réglage change par le menu, l'éditeur, un outil ou la ligne
   de commande, et prend effet au pas suivant de chaque monde ; ce qui doit changer pendant
   la partie sous le contrôle du jeu (une difficulté qui s'adapte, une vitesse de ralenti)
   est une donnée du jeu, pas un réglage ;
   (b) oui, avec un délai : le changement demandé par la simulation prend effet quelques
   pas plus tard, et le rejeu le refait au même pas grâce au relevé.
   *Pour l'auteur d'un jeu :* avec (a), une partie rejouée donne exactement la même chose,
   et un réglage ne change jamais au milieu d'un calcul ; avec (b), son code de jeu peut
   piloter ses propres options, au prix d'un effet qui n'arrive pas tout de suite.
   *En attendant la réponse*, le design applique (a), comme `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` :
   le code de la simulation qui tente d'écrire un réglage ne compile pas (§3.10). Choisir (b)
   se ferait par amendement de ces trois designs.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le code du jeu ne
   change pas un réglage en pleine partie ; ce qui doit varier sous son contrôle est une donnée
   du jeu. Ce que le design appliquait en attendant est donc la règle (§3.10).

**Après la mesure de `prep-reglages-formats`** (§12, « Résultats »). Deux questions, tranchées par le
mainteneur le 2026-11-18 (DEC-127) : conseil suivi, (a) aux deux ; aucune ne change un chiffre.

7. **Le fichier de réglages du joueur, dans un jeu livré : quel format ?** Mesuré : la
   bibliothèque qui lit les fichiers de l'auteur (TOML) ajouterait 161,8 Kio dans un programme
   d'essai minimal ; la règle écrite avant la mesure fixait 150 Kio au plus, et vous avez décidé
   de la lire à la lettre (DEC-126). Comptée en retirant ce qu'un jeu contient probablement déjà
   (non mesuré : la lecture et l'écriture des nombres à virgule, une table de recherche), elle
   n'ajouterait que 129,4 Kio.
   (a) **recommandé** — appliquer la règle : le fichier du joueur est en JSON, un format texte que
   le moteur lira avec un petit lecteur à lui (question 8) ; les fichiers de l'auteur restent en
   TOML ; le jeu livré n'embarque pas la bibliothèque TOML ;
   (b) garder TOML aussi pour le fichier du joueur, en changeant la règle pour compter « ce qu'un
   jeu contient déjà » : un seul format partout, 129 à 162 Kio de plus dans chaque jeu livré.
   *Pour l'auteur d'un jeu :* avec (a), son jeu est attendu plus léger (ce que gagne le jeu, lecteur
   JSON compris, sera mesuré par le banc des réglages), et le fichier du joueur reste un texte
   lisible et modifiable à la main, mais sans commentaires ; les fichiers qu'il écrit lui-même ne
   changent pas. Avec (b), un seul format à connaître, même pour le joueur, et des commentaires
   possibles dans son fichier ; le jeu pèse un peu plus.

   **Réponse du mainteneur (2026-11-18, DEC-127)** : conseil suivi, (a). Le fichier du joueur est en
   JSON ; les fichiers de l'auteur restent en TOML par `toml_edit` ; le jeu livré n'embarque pas la
   bibliothèque TOML (`setting.author_files` éteint). Ce que le jeu y gagne, lecteur JSON compris,
   reste à mesurer (`bench/reglages`, scénario « fichier du joueur », §12).
8. **Si le fichier du joueur est en JSON : qui le lit ?** La règle demande un lecteur qui sache dire
   à quelle ligne est une erreur.
   (a) **recommandé** — un petit lecteur écrit pour le moteur : il donne la ligne et la colonne de
   chaque erreur, les signale toutes d'un coup, refuse un réglage écrit deux fois, et n'ajoute
   aucune bibliothèque ; son poids et sa vitesse seront mesurés par le banc des réglages ;
   (b) la bibliothèque JSON déjà présente dans le moteur (`serde_json`), seule : rien à écrire, rien
   de plus dans le jeu, mais une erreur nomme le réglage fautif sans sa ligne (sauf une faute de
   syntaxe), un réglage écrit deux fois est gardé en silence (le dernier l'emporte, mesuré par
   F7), et la lecture repasserait par `serde`, que ce design avait écarté : cela s'écarte de la
   règle.
   *Pour l'auteur d'un jeu :* avec (a), un joueur qui a mal modifié son fichier voit « ligne 12,
   colonne 20 : un nombre entier est attendu » pour chaque faute ; avec (b), il voit le nom du
   réglage fautif, sans la ligne, et une ligne recopiée deux fois par erreur passe sans message.
   Une bibliothèque existante qui donne aussi les lignes n'est pas proposée ici : la licence de
   tous les paquets qu'elle tire n'a pas encore pu être vérifiée (§11).

   **Réponse du mainteneur (2026-11-18, DEC-127)** : conseil suivi, (a). Le fichier du joueur est lu
   par un petit lecteur JSON écrit pour le moteur (§3.11) : ligne et colonne de chaque faute, toutes
   signalées d'un coup, réglage écrit deux fois refusé, aucune bibliothèque de plus. Son poids et sa
   vitesse restent à mesurer (`bench/reglages`, scénario « fichier du joueur » : au plus 150 Kio
   ajoutés, écriture de 200 clés en 1 ms au plus, lecture publiée, §12).

### Ce qui n'a pas pu être vérifié

- La vitesse et le poids des formats : **mesurés** par `prep-reglages-formats` (§12,
  « Résultats »), sur une machine qui n'était pas au repos ; aucune décision n'en dépend, mais F5
  (temps de build) serait à refaire sur une machine calme pour être cité comme chiffre sûr.
- `kdl` 6.7.1 garde la forme si l'on réécrit nous-mêmes le texte gardé de la valeur, et rend la
  position de chaque valeur avec `span` : vérifié par F4 et F7 ; sans objet depuis la règle 1.
- Le poids et la vitesse de notre lecteur et de notre écrivain JSON : non mesurés (`bench/reglages`,
  scénario « fichier du joueur »). Une bibliothèque JSON à positions trouvée par recherche
  (`struson`, §11) : ni essayée, ni pesée, licences de sa chaîne non résolues, donc non proposée.
- Le coût d'accès à une ressource de l'ECS, sa marque de version et le coût d'une étape 1c :
  `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` sont des brouillons ; rien n'est mesuré.
- Le délai entre une écriture et son application dans chaque monde : banc annoncé.
- Ce que la machine fait réellement du mode basse consommation (cœurs disponibles qui
  baissent) : `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` le laisse à `prep-ordonnanceur` E ; les machines
  synthétiques de §3.6 le simulent, sans preuve sur du matériel.
- La date exacte de publication de TOML 1.1 (fin décembre 2025) ; les pages de
  Visual Studio Code citées en §8 n'ont été lues que par des résumés de recherche.
- Le dossier de configuration de l'utilisateur sous macOS (`Application Support`) est la
  convention du système ; sa documentation Apple n'a pas été relue pour ce design.
- Les faits du GPU et de l'écran viendront de P2 ; aucun n'a été lu ici.
- Le nombre réel de réglages du moteur à la fin de P3, sur lequel reposent les budgets de
  §6 : estimé, pas compté.
- `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` est en seconde passe (`26b08a8` committé, la suite dans l'arbre de travail) :
  l'accord sur le format, le lecteur commun et la source « scène » (§3.11) repose sur
  `26b08a8` et sur l'accord final ; ce que la seconde passe changerait se reprend par
  amendement.

