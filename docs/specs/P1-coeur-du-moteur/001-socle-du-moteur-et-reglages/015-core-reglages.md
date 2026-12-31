# core — 9. Surface de commande … Dans l'éditeur (partie 2/2)
Index : [core.md](001-core-sommaire-et-validation.md)

### Réglages

Forme de `163-reglages-sommaire-et-validation.md` §3.3 : chaque réglage dit s'il dépend du matériel. Son défaut est
**`machine = none`** (une valeur fixe, déclarée valable sur toute machine), ou **`derived(fonction,
reads = [faits])`** (une règle, fonction pure des faits lus au démarrage ou fournis : DEC-105),
éventuellement `by_host(...)` (selon le profil de lancement). Aucun budget qui dépend de la
cadence n'est une durée : il s'écrit en fraction du pas (tour d'accord final, point 8). La
portée « moteur » est le défaut que tout réglage a ; chaque réglage nomme au moins une autre
source ; un réglage « à clé » (`<canal>`, `<nom>`) se déclare une fois pour toutes ses clés.
Ces réglages forment l'ensemble `EngineCoreSettings` que la façade déclare pour les crates de
couche 0 (§3.7) ; c'est la façade qui leur passe des valeurs ordinaires.

**Les réglages de `t3dd_command`** (proposition de l'agent qui conduit, acceptée). `t3dd_settings`
dépend de `t3dd_command` : `t3dd_command` ne peut donc pas déclarer ses réglages par le
mécanisme de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` sans cycle. La façade (`t3dd_engine`, lot L7) les déclare — tels que
`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4 les définit : noms de leurs domaines (`command`, `job`, `event`, `session`,
`script`, `gesture`, `confirmation`, `history`, `persist`), défauts, bornes, portée, prise
d'effet — dans l'ensemble **`CommandCoreSettings`**, à côté d'`EngineCoreSettings`. Deux points
d'entrée dans `t3dd_command`, définis par `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §4 : la structure de valeurs
ordinaires **`CommandSettingsValues`**, passée à `RegistryBuilder::new` à la construction du
registre ; et **`Registry::apply_settings`**, que la façade appelle depuis son
`settings_changed`, au nœud S3 du lot de service, avec les valeurs de la nouvelle version et
l'ensemble des champs changés (la prise d'effet `next_boundary` vaut à la frontière suivante).
`t3dd_command` ne dépend jamais de `t3dd_settings` ; `t3dd_link` et l'outil `t3dd` déclarent
les leurs eux-mêmes (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4).

**La cadence du monde (DEC-116).** Le monde d'un nouveau jeu avance 120 fois par seconde
(défaut de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, réglable). Aucun défaut de ce design n'est exprimé à 60 Hz, en nombre
de pas par seconde ni en durée de pas : aucun ne change. Ce qui suit le pas le suit de
lui-même : le budget d'`install`, `settings_changed` et `stop` (le nœud S3) est un quart **du
budget du lot de service** (`module.install_budget_fraction`), lui-même au plus
1/`frame.service.budget_fraction` du pas (un entier diviseur, défaut 4, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8 et §9) ;
avec ces deux défauts (0,25 du lot, un lot d'un quart du pas), c'est 1/16 du pas, soit environ 0,52 ms à 120 pas par seconde au lieu de 1,04 ms à 60 (passe de
cohérence du 2026-11-19 : « un quart du pas », 2,1 ms, était le lot entier) — `bench/demarrage` dit
si les modules de `p1-simulation` y tiennent ; un module qui atteint la part s'arrête entre deux
modules et le reste reprend au service suivant, sauf au premier passage, qui installe tous les
modules du lancement et sert les services qu'ils ont demandés, avant le premier pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) ; et les
points de service, où le journal se vide et où le conducteur lit la pression publiée, sont
deux fois plus fréquents : les anneaux du journal se vident plus souvent, rien ne grossit.
La lecture de la pression garde son propre intervalle, en millisecondes, indépendant de la
cadence.

| Réglage | Type | Défaut, et d'où il vient (`origin`) | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|-------------------------------------|--------|-------|--------|:---:|----------------------------|
| `memory.arena.initial_bytes` | entier | `derived(arena_initial_rule, reads = [memory.page_bytes])` : **4 × la page lue** (64 Kio sur la machine de mesure, 16 Kio sur des pages de 4 Kio) ; `reasoning:` l'arène grandit ensuite d'elle-même, le départ n'évite que les premières croissances ; `to_measure:` le facteur, sur `p1-simulation` (`bench/alloc-frame`, taille de régime des arènes) | 1 page à 1 Gio, arrondi à la page | octets | projet, session | `reload(resource("arenas"))` : à la création de chaque worker | — |
| `memory.arena.retention` | choix : `keep`, `high_water` | `keep`, `machine = none` ; `reasoning:` EX-6, rien ne rétrécit sans demande | — | — | projet, session | immédiat | — |
| `memory.arena.high_water_window_s` | durée | 10 s, `machine = none` (une durée de jeu, pas un budget) ; `reasoning:` assez long pour couvrir les pics d'une scène qui alterne ; `to_measure:` `bench/alloc-frame` (mémoire gardée et régularité des frames avec un `memory.trim` par seconde) | 0,1 à 3 600 | s | projet, session | immédiat | — |
| `memory.pool.default_overflow` | choix : `refuse`, `grow_and_report` | `grow_and_report`, `machine = none` ; `reasoning:` un dépassement se voit (C-2, journal) sans casser le jeu, et ne déplace rien (§6.2) | — | — | projet, session ; à clé par module | immédiat | — |
| `memory.pool.layout` (à clé par pool) | choix : `blocks`, `flat` | `blocks`, `machine = none` ; `measure:` `bench/resultats/P1/prep-memoire.json` (Q-C2, §12 : les blocs grandissent sans pic, 9,5 à 11,0 µs pour la pire insertion qui fait grandir à 1 048 576 emplacements, contre 0,44 à 3,24 ms à plat) ; `flat` : 33 à 41 % de lecture en moins pour un pool qui tient dans le cache, capacité fixée au chargement ; `flat` exige `memory.pool.default_overflow = refuse` pour son module : avec `grow_and_report` (le défaut), l'écriture est refusée par le registre et `Pool::new` refuse le pool, code `memory.pool_layout_needs_refuse` avec les deux réglages et la valeur à poser (REG-6) ; jamais corrigé en silence (REG-14) | — | — | projet ; à clé par pool | `reload(resource("<pool>"))` : à la création du pool | — |
| `memory.pool.default_block_bytes` | entier | `derived(pool_block_rule, reads = [memory.page_bytes])` : **4 × la page lue** (64 Kio ici) ; `to_measure:` le facteur — `prep-memoire` Q-C2 n'a mesuré qu'une taille de bloc, 64 Kio ; à mesurer sur `p1-simulation` par `bench/alloc-frame` (L9 : tailles de bloc de 1, 4 et 16 pages, régularité des frames et mémoire gardée) | 1 page à 16 Mio, arrondi à la page | octets | projet ; à clé par pool | `reload(resource("<pool>"))` : à la création du pool | — |
| `memory.pool.min_slots_per_block` | entier | 16, `machine = none` ; `reasoning:` en dessous, un bloc ne sert que quelques insertions et la table des blocs grandit presque aussi vite que le pool | 1 à 65 536 | emplacements | projet, session | `reload(resource("<pool>"))` | — |
| `memory.pool.max_bytes` (à clé par pool) | entier | `derived(pool_max_rule, reads = [memory.budget_bytes])` : **le budget mémoire** (l'ancien texte `007-ce-que-core-l3-et-son-premier-tour-de-relecture-ont-trouve` (archive) point 3 ; égal à la mémoire permise sur un ordinateur, plafonné par la classe d'appareil ailleurs) ; `reasoning:` aucun plafond en dur ; au-delà, le processus serait de toute façon hors de ce qu'il a le droit d'utiliser | 1 bloc à 2⁴⁸ | octets | projet, session | immédiat : le propriétaire appelle `Pool::set_limits` à son `settings_changed` ; jamais en dessous des blocs vivants | — |
| `memory.trim.on_pressure` | choix : `never`, `warning`, `critical` | `warning`, `machine = none` ; `reasoning:` rendre avant l'alerte critique du système (MEM-R14) | — | — | projet, utilisateur, session | immédiat | — |
| `memory.trim.scope_on_pressure` | choix : `arenas`, `pools`, `buffers`, `all` | `all`, `machine = none` ; `reasoning:` sous pression, ce que le moteur garde au-delà de son plus haut niveau récent est ce qui coûte le moins à rendre ; aucune donnée n'est perdue, au pire une croissance plus tard | — | — | projet, session | immédiat | — |
| `memory.release.on` (selon la voie que retient le complément 2, question 11 (a), DEC-129) | choix : `never`, `trim`, `trim_and_rest` | `never`, `machine = none` ; `reasoning:` rien n'est forcé tant que le complément 2 n'a pas retenu une voie (§6.4, DEC-129) ; **à trancher par la mesure** (point C-M4 du §13) : si le coup de pouce est la voie retenue, le défaut passe à `trim`, un changement de valeur (L3 écrit la voie dès maintenant) ; `trim` : la portée `allocator` s'ajoute à chaque vidage, commandé ou déclenché par la pression (`memory.trim.on_pressure`) ; `trim_and_rest` : aussi quand la boucle passe au repos (le jeu « s'endort quand rien ne bouge », `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, DEC-108) ; refusé avec `memory.release_unavailable` si aucune voie n'est retenue | — | — | projet, session | immédiat | — |
| `memory.allocator.purge_delay_ms` (voie « délai à zéro » de la question 11 (a), DEC-129, selon le complément 2) | entier | 1 000, `machine = none` ; `reasoning:` le défaut de mimalloc 3 (`options.c`) ; 0 : purge à chaque page libérée ; **à trancher par la mesure** (point C-M4 du §13) : 0 si le délai à zéro est la voie retenue ; **posé avant le lancement** par ce qui lance le processus (variable `MIMALLOC_PURGE_DELAY`, §6.4) ; le moteur lit la valeur en marche et `memory.info` la dit | 0 à 60 000 | ms | projet | `reload(process)` : au lancement suivant | — |
| `memory.release.nudge_bytes` (voie « coup de pouce » de la question 11 (a), DEC-129, selon le complément 2) | entier | 64 Mio, `machine = none` ; `reasoning:` bien au-delà des classes de taille de mimalloc, pour que le bloc prenne et rende ses propres pages ; `to_measure:` complément 2 de `prep-memoire` | 1 Mio à 1 Gio | octets | projet, session | immédiat | — |
| `memory.release.nudge_delay_ms` (idem) | entier | `derived(nudge_delay_rule, reads = [memory.allocator.purge_delay_ms])` : **le délai de purge plus 100 ms** (1 100 ms par défaut) ; `reasoning:` la purge ne part que le délai passé ; `to_measure:` complément 2 | 0 à 60 000 | ms | projet, session | immédiat | — |
| `memory.pressure.poll_interval_ms` | entier | 1 000, `machine = none` (un délai de réaction, pas un budget de frame) ; `measure:` `bench/resultats/P1/prep-memoire.json` (Q-D2, §12) : une lecture coûte **1,66 µs** (médiane de 21 échantillons, 99e centile 2,44 µs), sous le seuil de 100 µs de la règle, donc 1 s reste ; une lecture par seconde prend 0,0002 % d'un cœur ; `reasoning:` l'intervalle de Chromium sous Windows (§6.4) ; 0 coupe le service | 0 ; 50 à 60 000 | ms | projet, session | immédiat | — |
| `memory.pressure.idle_poll_max_ms` | entier | 10 000, `machine = none` ; `reasoning:` au repos le moteur n'alloue rien, ses caches ne grossissent pas : 10 s ne retardent que le vidage de caches stables, pour 0,1 réveil par seconde (§6.4) | `poll_interval_ms` à 600 000 | ms | projet, session | immédiat | — |
| `memory.pressure.idle_backoff_factor` | nombre | 2, `machine = none` ; `reasoning:` de 1 s à 10 s en quatre lectures sans changement ; 1 garde l'intervalle constant | 1 à 16 | — | projet, session | immédiat | — |
| `memory.pressure.psi_warning_percent` (Linux) | nombre | 7, `machine = none` (une part du temps, pas une capacité) ; `reasoning:` le seuil de blocage partiel par défaut du démon qui libère la mémoire sous Android, 70 ms par seconde (§6.4) ; conçu, non mesuré | 0,1 à 100 | % | projet, session | immédiat | — |
| `memory.pressure.psi_critical_percent` (Linux) | nombre | 70, `machine = none` ; `reasoning:` son seuil de blocage complet, 700 ms par seconde (§6.4) ; conçu, non mesuré | 0,1 à 100 | % | projet, session | immédiat | — |
| `memory.pressure.available_warning_bytes` (Windows ; Linux sans PSI) | entier | `derived(pressure_warning_rule, reads = [memory.allowed_bytes])` : **le plus petit de 1 000 Mio et d'un huitième de la mémoire permise** ; `reasoning:` le seuil de Chromium sous Windows pour une grosse machine `[à vérifier]`, ramené à une part de la mémoire permise sur une petite (256 Mio sur 2 Gio) ; conçu, non mesuré | 0 à la mémoire permise | octets | projet, session | immédiat | — |
| `memory.pressure.available_critical_bytes` (idem) | entier | `derived(pressure_critical_rule, reads = [memory.allowed_bytes])` : **le plus petit de 400 Mio et d'un vingtième de la mémoire permise** ; même origine | 0 à `available_warning_bytes` | octets | projet, session | immédiat | — |
| `journal.thread_ring_records` | entier | 1 024 par worker ou thread dédié (128 Kio), `machine = none` : dépend de la charge, pas du matériel ; `to_measure:` aucune perte sur `p1-simulation` en régime établi (`bench/journal`) | 64 à 2²⁰ | enregistrements | projet, session | `reload(resource("journal.rings"))` : aux anneaux créés ensuite | — |
| `journal.other_thread_ring_records` | entier | 256 (32 Kio), `machine = none` ; `reasoning:` un thread hors de l'ordonnanceur (outil, bibliothèque) écrit rarement ; un quart d'un anneau de worker | 16 à 2²⁰ | enregistrements | projet, session | idem | — |
| `journal.min_ring_records` | entier | 64 (8 Kio), `machine = none` ; `reasoning:` l'anneau réduit, quand le budget est atteint, garde encore une rafale d'écritures entre deux vidages | 16 à `thread_ring_records` | enregistrements | projet, session | idem | — |
| `journal.rings_max_bytes` | entier | `derived(journal_budget_rule, reads = [memory.allowed_bytes, journal.rings_memory_fraction, journal.rings_derived_floor_bytes, journal.rings_derived_cap_bytes])` (l'ancien texte `023-l-audit-tout-est-reglable-du-socle-et-du-projet` (archive) points 2 et 36) : **0,1 % de la mémoire permise, entre 1 Mio et 256 Mio** (96 Mio sur la machine de mesure ; 4 Mio sur 4 Gio ; 1 Mio dans un conteneur de 512 Mio ; 256 Mio sur 512 Gio) ; `reasoning:` le journal ne doit jamais peser sur la mémoire de jeu | 256 Kio à 4 Gio | octets | projet, session | immédiat pour les anneaux suivants | — |
| `journal.history_records` | entier | 65 536 (8 Mio d'enregistrements, environ 8,5 Mio en mémoire), `machine = none` : dépend de ce qu'un lecteur veut relire ; `reasoning:` à 1 000 enregistrements par seconde, plus d'une minute d'historique pour un lecteur qui interroge toutes les secondes ; `to_measure:` débit du journal en développement sur `p1-simulation` (`bench/journal`, débit en régime établi) : le défaut doit en tenir au moins 10 s | 1 024 à 2²² | enregistrements | projet, session | `reload(host)` | — |
| `journal.level.<canal>` (à clé) | choix : `trace` … `error` | `by_host(development = info, shipped = warning)`, `machine = none` ; `reasoning:` tout en développement, les seuls problèmes dans un jeu livré | — | — | projet, utilisateur, session | immédiat | — |
| `journal.file` | chemin ou vide | vide, `machine = none` ; `reasoning:` pas de fichier sans demande | — | — | projet, utilisateur, session | immédiat | — |
| `name.max_bytes` | entier | 255, `machine = none` ; `reasoning:` un nom est un identifiant, jamais un chemin ; 255 octets est la plus longue composante de nom de fichier admise par les trois systèmes, si bien qu'un nom peut toujours devenir un nom de fichier | 1 à 4 096 | octets | projet, session | `reload(host)` | — |
| `name.intern_shards` | entier | `derived(intern_shards_rule, reads = [cpu.available_total])` : **la puissance de deux au-dessus des unités de calcul permises** (16 sur la machine de mesure, 2 sur deux cœurs) ; `reasoning:` les chargeurs tournent sur les workers, un fragment par worker les fait rarement se rencontrer | 1 à 256 | fragments | projet, session | `reload(host)` | — |
| `id.session_seed` | entier de 64 bits ou vide | vide, `machine = none` ; `reasoning:` tirée de l'entropie du système au démarrage (§3.3) | 0 à 2⁶³ − 1 (bit de poids fort à 0 : identité tirée) | — | **session seulement** (ligne de commande, script rejoué) | `reload(host)` : posée au lancement, elle vaut pour ce lancement | — |
| `module.<nom>.initial_state` (à clé) | choix : `on`, `off` | `by_host` : celui que le module déclare pour chaque profil de lancement (`initial-state`) ; `link` : allumé en développement, éteint dans un jeu livré ; `machine = none` | — | — | projet, session | `reload(host)` | — |
| `module.install_budget_fraction` | nombre | 0,25 **du budget du lot de service** (lui-même 1/`frame.service.budget_fraction` du pas, défaut 4, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8 : 1/16 du pas avec les deux défauts, 0,52 ms à 120 pas par seconde), `machine = none` (une fraction, pas une durée) ; `reasoning:` le reste du lot va aux nœuds suivants, comme `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8 les partage : S4 a `ecs.apply.batch_budget_fraction` du pas, borné par ce qui reste du lot, et S5 a ce qui reste ; au-delà, `install`, `settings_changed` ou `stop` sont signalés comme lents et le reste reprend au service suivant, sauf au premier passage, qui installe tout le lancement et sert les services demandés (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) ; `to_measure:` `bench/demarrage` | 0,01 à 1 | part du lot de service | projet, session | immédiat | — |
| `module.history_records` | entier | 1 024, `machine = none` ; `reasoning:` un changement d'état n'arrive qu'à un démarrage, une commande ou une scène : 1 024 en tient bien plus qu'une session | 64 à 2²⁰ | enregistrements | projet, session | `reload(host)` | — |
| `module.switch_requests_per_module` (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) points 265 et 267 ; remplace `module.switch_tickets_per_module`) | entier | 4, `machine = none` ; `reasoning:` c'est la borne des demandes qui attendent sur un même module (une demande attend au plus une préparation, ou sans borne derrière un module bloqué) ; 4 couvrent une commande, sa relance et un aller-retour des deux sens ; au-delà, la demande est refusée `module.switches_busy` par sa réponse, et le message dit de réessayer quand le module aura fini de basculer ; la réserve commune vaut deux fois ce réglage par module présent (une moitié pour les listes, l'autre pour les demandes entre leur dépôt et leur application et pour les issues répondues que leur attente n'a pas encore lues), plus une place par module pour la réouverture que l'hôte pose lui-même, si bien qu'un module lent ou bloqué ne prend jamais les places des autres ; une place vit du dépôt d'une demande à la fin de son attente (point 269, n6) | 2 à 64, et **la combinaison avec N, le nombre de modules présents, refusée à la validation** : 2 × N × ce réglage + N ne dépasse pas 65 536 places (le reçu tient le rang de la place sur 16 bits), soit au plus ⌊(65 536 − N) / (2N)⌋ ; jusqu'à 508 modules présents, toute la plage est admise. **Comment** (point 272, A) : la façade publie à l'étape 1, avant le gel, le fait `module.switch_requests_limit` = ⌊(65 536 − N) / (2N)⌋, N étant le nombre de modules présents de la liste générée (fixe pour la vie du processus), et le réglage déclare `fact_limit(max = "module.switch_requests_limit")` (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 13) : une valeur au-delà venue d'une commande est refusée `setting.beyond_device_limit`, avec la limite et son origine ; venue de la ligne de commande (`--set`), elle arrête le gel (l'hôte ne démarre pas) ; lue d'un fichier ou d'une session, elle est ramenée à la limite avec `setting.clamped` (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 13 (d) ; REG-6 ; point 273) ; la naissance de l'hôte garde un dernier filet (`module.reserve_too_large`) | demandes par module présent | projet, session | `reload(host)` | — |
| `module.blocked_reasons_kept` (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 269, n1) | entier | 1 024, `machine = none` ; `reasoning:` un processus voit peu de raisons de blocage distinctes (une capacité, un appareil, un fait qui manque) : 1 024 en tient bien plus ; la borne ne joue que si une raison porte une valeur mesurée qui change à chaque blocage ; au-delà, une raison neuve n'entre pas, la réponse le dit et renvoie au journal, `module.status` les compte ; au pire, 1 024 messages gardés pour la vie du processus ; la même valeur borne à part les noms des capacités qui bloquent (au-delà, un nom neuf n'entre pas, compté, et la réponse le dit), 24 Kio de plus au défaut, 1,5 Mio à la borne haute ; description : « The distinct reasons of a block, and the names of the capabilities that block, the host keeps whole for the life of the process » (point 278 (g), (k)) | 16 à 65 536 | raisons, et autant de noms de capacité | projet, session | `reload(host)` | — |
| `module.switch_outcomes_kept` (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) points 267 et 269) | entier | 1 024, `machine = none` ; `reasoning:` l'anneau ne sert qu'à relire une issue après la fin de son attente (`module.get_switch_outcome`), comme l'historique des changements sert `module.list_changes` (même défaut, `module.history_records`) ; la réponse finale lit l'issue dans sa place et n'en dépend jamais ; une issue y prend 1 + ⌈N/192⌉ enregistrements de cinq mots : 1 024 en gardent 512 jusqu'à 192 modules présents ; la capacité faite est la plus grande de ce réglage et de deux issues entières, si bien qu'aucune combinaison ne coupe une issue (REG-6) ; environ 40 Kio | 64 à 2²⁰ | enregistrements | projet, session | `reload(host)` | — |
| `engine.track_names` | entier | 4 096, `machine = none` ; les noms neufs pour le processus que `world.track.open` peut donner pendant la vie d'un hôte ; au-delà, la naissance est refusée (`world.track_names_full`) ; `reasoning:` la table des noms garde chaque nom jusqu'à la fin du processus : un appelant qui invente un nom à chaque naissance remplirait la mémoire | 1 à 1 048 576 | noms | projet, session | au prochain démarrage de l'hôte |
| `engine.module_prepare_warn_ms` | entier | 100, `machine = none` ; **un seuil d'avertissement, pas un budget** (comme `setting.freeze_warn_ms` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) : au-delà, le journal nomme le module et la durée de son `prepare` ; rien n'est arrêté ; `reasoning:` une attente plus longue que ce qu'une personne perçoit comme immédiat mérite d'être expliquée ; sur une petite machine il peut sonner, rien ne casse. Les 20 ms de `modules-et-build` Q-7 sont un critère du banc `bench/demarrage` sur la machine de mesure du moment (§2, Q-7 : sur une autre machine de mesure, sa première série publie la durée et son rapport propose son seuil), pas ce défaut | 1 à 60 000 | ms | projet, session | `reload(host)` | — |
| `memory.allocator` (seconde passe, DEC-153) | choix : `auto`, `mimalloc`, `mimalloc_v2`, `system` | `auto`, `machine = none` (une règle sur la cible, pas sur la machine) : l'allocateur du système sous iOS, iPadOS et Android, mimalloc (version 3) ailleurs ; `reasoning:` les protections matérielles de la mémoire sur téléphone (DEC-153, §6.7) ; `mimalloc_v2` (préparation de la validation, DEC-223) : la version 2, par l'option `v2` de la crate `mimalloc` ; **à trancher par la mesure** (point C-M3 du §13) : si la version 2 gagne selon la règle de DEC-129, `auto` donne `mimalloc_v2` hors des téléphones, un changement de valeur de la règle | — | — | projet, plateforme | `build` : `project.module.generate` écrit la ligne `install_engine_allocator!` de la cible | — |
| `memory.block.direct_min_bytes` (seconde passe, T-CPU-9) | entier | `derived(direct_block_rule, reads = [memory.page_bytes])` : **le plus grand de 2 Mio et de 128 pages** ; `reasoning:` au-dessus, un tampon `Pod` gagne à être rendu au système d'un coup ; en dessous, un appel au système par tampon coûterait plus que ce qu'il rend ; `to_measure:` B3 (§6.7) ; **à trancher par la mesure** (point C-M6 du §13) : la taille d'où le bloc direct gagne devient le défaut, ou `never` s'il ne gagne nulle part (préparation de la validation, DEC-223 : L3 écrit les deux dessous, le bloc direct et le `Vec`, et la valeur choisit) | 1 page à 1 Gio, arrondi à la page, ou `never` (tout `DirectBuffer` sur un `Vec`) | octets | projet, session | `reload(resource("direct_buffers"))` : aux tampons créés ensuite | — |
| `memory.prefault` (seconde passe, T-CPU-10, DEC-194) | choix : `off`, `arenas`, `arenas_and_pools` | `derived(prefault_rule, reads = [os])` : `arenas_and_pools` sur toute plateforme, tant que B2 n'a pas montré, sur celle-là, un gain dans le bruit ; `reasoning:` un défaut de page dans les premières frames est un pic ; toucher au chargement ne coûte qu'au chargement ; `to_measure:` B2 (`bench/alloc-frame`, §6.7), plateforme par plateforme (DEC-194) | — | — | projet, plateforme, session | `reload(resource("arenas"))` : à la création de chaque worker et de chaque pool | — |
| `memory.huge_pages` (seconde passe, T-CPU-7, DEC-154) | choix : `off`, `on` | `off`, `machine = none` ; `reasoning:` décision du mainteneur (DEC-154) : un réglage éteint par défaut ; refusé avec sa raison là où le système n'en a pas (§6.7) | — | — | projet, plateforme | `reload(process)` sous Windows (pages larges posées avant le lancement) ; `reload(resource("direct_buffers"))` sous Linux | — |
| `memory.budget_bytes` (troisième passe, DEC-211, DEC-215) | entier | `derived(memory_budget_rule, reads = [memory.allowed_bytes, device.class])` : **le plus petit de la mémoire permise et du plafond de la classe d'appareil** ; `reasoning:` un budget qui vaut partout, que les pools, les caches et les réserves de l'ECS lisent comme limite ; sur un ordinateur, la mémoire permise | 64 Mio à la mémoire permise | octets | projet, plateforme, session | immédiat | — |
| `memory.budget.class_cap_bytes` (troisième passe, à clé par `device.class`) | entier | `desktop`, `laptop`, `console` : aucun plafond (la mémoire permise) ; `handheld` 2 Gio, `tablet` 1 Gio, `phone` 768 Mio, `browser` 512 Mio, `machine = none` ; `reasoning:` seules quelques centaines de Mo sont fiables sur iOS dans un navigateur, et un téléphone tue d'abord le plus gros ; `to_measure:` bancs de mémoire de P7 (téléphones) et de P8b (navigateurs), valeurs à relire | 16 Mio à la mémoire permise | octets | projet, plateforme | immédiat | — |
| `project.vcs.prepare` (seconde passe, DEC-145 ; déclaré par l'outil `t3dd`, pas par la façade) | booléen | vrai, `machine = none` ; `reasoning:` décision du mainteneur : un projet est prêt pour l'équipe d'office ; faux pour un projet qui n'utilise pas git | — | — | utilisateur, session (ligne de commande) | immédiat : au prochain `project.create` | — |
| `project.vcs.program` (idem) | chemin | `git`, `machine = none` ; `reasoning:` le programme du système, trouvé par le chemin de recherche (DEC-145) | — | — | utilisateur, session ; **marqué `admin`** (2026-12-01, écrit par l'architecte, validé par DEC-233 après sa conformité : il choisit le programme que le moteur lance ; de même `project.cargo.program` et `project.rustc.program`, au tableau de l'ancien texte `023-l-audit-tout-est-reglable-du-socle-et-du-projet` (archive), et `journal.file`, plus haut dans cette table, qui choisit un fichier que le moteur écrit sans que la porte en voie le chemin ; leur écriture par une commande attend une personne pour qui n'a pas `admin`, ce que donne le lancement est appliqué tel qu'écrit ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`006-commandes-securite.md` §3.9.2](../007-commandes-et-pilotage/006-commandes-securite.md), `001-socle-du-moteur-et-reglages/202-reglages-decision-024-validation.md` point 2) | immédiat | — |
| `project.vcs.lfs_patterns` (idem) | liste de motifs | les formats lourds courants : images (`*.png`, `*.jpg`, `*.exr`, `*.hdr`, `*.tga`, `*.psd`, `*.ktx2`, `*.dds`), sons (`*.wav`, `*.flac`, `*.ogg`), vidéos (`*.mp4`, `*.mov`), maillages et scènes binaires d'autres outils (`*.fbx`, `*.glb`, `*.blend`, `*.usdc`, `*.usdz`), `machine = none` ; `reasoning:` ce qui ne se fusionne pas ligne à ligne ; jamais un texte (DEC-145) ; un module (P4) ajoute les siens | — | — | projet | immédiat : au prochain `project.vcs.generate` | — |
| `project.vcs.ignore_patterns` (idem) | liste de motifs | `.t3dd/` (l'état local de chaque personne), `target/`, le cache de cuisson (P4), le fichier d'utilisateur des réglages et l'état local de l'éditeur (`163-reglages-sommaire-et-validation.md` §3.11), les temporaires de l'écriture sans perte (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1), les caches de shaders et de pipelines (P2), `machine = none` ; `reasoning:` ce qui se recalcule ou n'appartient qu'à une personne | — | — | projet | immédiat : au prochain `project.vcs.generate` | — |
| `math.deterministic` | booléen | faux, `machine = none` ; `reasoning:` vitesse ; vrai : mêmes résultats d'une machine à l'autre ; **où il est exigé, ce qu'il garantit et ce qu'il ne garantit pas : §3.12** (DEC-136 le garde en option du projet) | — | — | projet | build : option `deterministic` de `t3dd_math` | — |
| `engine.role` | choix : `solo`, `local_pair`, `host`, `join`, `server`, `scripted_player` | `solo`, `machine = none` ; `reasoning:` un jeu démarre seul, le réseau s'ouvre par commande (P9) ; un rôle dont l'option ou le module manque est refusé au démarrage, avec la commande qui débloque (§3.12) | — | — | projet, plateforme, session (ligne de commande `--role`) | `reload(host)` : les pistes naissent avec le rôle | — |

Retiré à la quatrième passe : `memory.cache_line_check` (un contrôle qui ne coûte qu'une
comparaison au démarrage n'a pas à s'éteindre ; l'avertissement se tait, au besoin, par le
niveau du canal `memory`). Retirés depuis la seconde passe : `journal.max_writer_threads` (un plafond fixe d'écrivains
contredit DEC-105, §3.5), `journal.idle_drain_interval_ms` (plus de minuteur de vidage,
§3.5), `engine.module_start_budget_ms` (remplacé par la part du lot de service d'`install` et le
seuil d'avertissement de `prepare`).

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| alignement de `CacheAligned` | 128 sur `aarch64` et `x86_64` | un alignement se fixe à la compilation ; valeur imposée par le matériel, vérifiée au démarrage |
| découpage d'un handle | 32 bits d'index, 32 bits de génération | invariant de structure dont dépend la correction des pools |
| taille d'un enregistrement du journal | 128 octets | fixée par le format : 24 octets d'en-tête et 104 d'arguments (§3.5) ; multiple de toute ligne de cache connue (deux lignes de 64, une de 128) ; invariant du format binaire |
| découpage d'un `StableId` | 64 bits de session, 64 bits de rang | format d'identifiant |
| taille d'un `ContentHash` | 32 octets | sortie de BLAKE3 |
| version du format de l'annuaire des modules | `t3dd.modules.v1` | identifiant de format |
| version du format de la marque de construction | `t3dd.build_mark.v1` | identifiant de format (§3.6) |
| découpage d'un `MemoryAccount` | 16 bits | 65 536 étiquettes déclarées : format d'identifiant, bien au-delà d'une par module |
| `MAX_MARK_BYTES` (`t3dd_project`) | 64 Kio | limite du format de la marque de construction (l'ancien texte `016-la-conformite-de-core-l8` (archive) point 5) |
| `APART_NAME_HASH_BYTES` (`t3dd_project`) | 8 | longueur de l'empreinte dans le nom de la copie de travail (l'ancien texte `016-la-conformite-de-core-l8` (archive) point 5) |

### Dans l'éditeur

P1 précède le premier éditeur (P3b, DEC-063) : rien n'y est livré par ce design. Deux
choses y viendront, et n'appelleront que les commandes ci-dessus.

**La fenêtre des modules : exigence pour `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (P3b), DEC-110.** Le mainteneur veut
qu'un projet choisisse ses modules dans une fenêtre de l'éditeur, qui les liste avec un
interrupteur chacun. Ce que `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` doit tenir :

| Ce que fait la fenêtre | Commande derrière (règle n°3 : aussi depuis un terminal, par MCP et par UTCP) |
|------------------------|------------------------------------------------------------------------------|
| lister les modules du moteur, avec leur description, pris ou non, pris par défaut, requis par qui, hôtes, plateformes, chantier ; filtrer | `project.module.list` (et `project.module.describe` pour le détail d'un module) |
| **l'interrupteur** : prendre un module dans le projet | `project.module.add` (requis compris ; `dry_run` pour montrer avant le clic ce qui viendra avec lui) |
| **l'interrupteur** : retirer un module du projet | `project.module.remove` (refus qui nomme les modules qui le requièrent, ou `cascade` ; `dry_run` pour montrer ce qui partira) |
| la marque `all`, `test` ou `development`, qui décide de ce qui reste en « test » et en « production » (§3.2, DEC-113) | `project.module.add {name, only_in}` à la prise, `project.module.set` ensuite |
| l'état d'un module dans l'hôte en marche : absent, éteint, allumé ; l'allumer, l'éteindre sans le retirer du projet | `module.list`, `module.describe`, `module.enable`, `module.disable` |
| les conseils : modules pris qui ne servent pas, modules qui manquent à une scène, modules par défaut absents (§3.10) | `project.module.suggest` |
| se mettre à jour quand un autre outil change les modules | sujets `project.module.changed`, `module.started`, `module.stopped` |

Derrière la fenêtre, **la liste générée par l'outil** (§3.6) : un clic édite le manifeste du
jeu et régénère `engine_modules.rs`, **sans recompiler le moteur** ; seul le jeu (et
l'éditeur du projet, construit avec les modules du projet : `modules-et-build` Q-8) se
relie. La fenêtre dit qu'un nouveau lien est nécessaire pour qu'un module pris ou retiré
prenne effet dans l'éditeur en marche ; comment l'éditeur se relie et se relance, c'est
`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` qui le conçoit. La fenêtre a nos noms et suit le style de l'éditeur web
(DEC-081). Aucune action de la fenêtre n'existe sans sa commande.

**Le panneau « mémoire »** viendra avec P3c ; il appellera `memory.*` et `journal.*`.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Journal, console et rapports de panne

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Taille des fichiers de journal** `journal.file` | choisir la place et le nombre de fichiers gardés | 10 fichiers | projet | oui | code présent selon l'issue ; tout le réglage : pas de changement de fichier selon la taille | spec 205 (issue 336) |
| **Tableau des valeurs changées** | garder, comparer et importer un jeu de valeurs | aucun | personne, projet | oui | code présent selon l'issue ; tout le réglage : pas de tableau de comparaison | spec 101 (issue 336) |
| **Journal et pannes, valeurs avancées** `journal.history_records` | choisir délais, limites et contenu du rapport | livrées | projet, personne | oui | anneaux et historique réglables ; aucun rapport de panne | spec 205 (issue 336) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Nom du projet et titre de la fenêtre** | choisir les deux | nom du dossier | projet | oui | nom dans le manifeste du projet ; titre donné par `window.create` | spec 001, 023 (issue 338) |
| **Numéro de version** | choisir la version du jeu | 0.1.0 | projet | oui | version dans le manifeste du projet, sans réglage | spec 001, 023 (issue 338) |
| **Identifiant du projet** | créer un identifiant unique, ou le refaire après une copie | créé seul | projet | oui | tout | spec 001, 023 (issue 338) |
| **Version des choix du joueur** | remettre au défaut des choix devenus incompatibles | oui | projet | oui | code présent selon l'issue ; tout le réglage : pas de version des choix du joueur | spec 001 (issue 338) |
| **Contrôle des champs non remplis** | signaler un champ sans valeur au départ | avertir | projet | oui | code présent selon l'issue ; tout le réglage : pas de contrôle de champ vide | spec 001 (issue 338) |
| **Réglages propres à une plateforme** | hériter d'une famille de plateformes et changer une valeur | hérité | projet, plateforme | oui | code présent selon l'issue ; tout le réglage : les profils existent (`setting.max_profile_depth`), sans famille de plateformes | spec 001 (issue 338) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Aide des options** | lister toutes les options, avec leur valeur par défaut | à la demande | application | non : lu au lancement | aide présente ; la valeur par défaut se lit par les commandes des réglages | (issue 340) |
| **Option inconnue** | arrêter avec un message clair, ou continuer | arrêter | application | non : lu au lancement | arrêt sur une option inconnue, choix fixe | (issue 340) |
| **Options lues dans un fichier** | lire une liste d'options depuis un fichier | aucun | application | non : lu au lancement | tout | (issue 340) |
| **Lancement sans réponse humaine** | ne poser aucune question et échouer net | non | application | non : lu au lancement | code présent selon l'issue ; tout le réglage : pas de mode sans réponse | (issue 340) |
| **Dossier de la personne** `setting.dev_user_dir` `setting.user_file` | choisir le dossier des réglages, sauvegardes et journaux | celui du système | application | non : lu au lancement | les réglages seulement ; ni sauvegardes ni journaux | spec 001 (issue 340) |
| **Plusieurs copies en même temps** | donner un numéro à chaque copie ouverte | permis | application | non : lu au lancement | code présent selon l'issue ; tout le réglage : pas de numéro de copie | voir demande 328 (issue 340) |
| **Réglages non écrits** | empêcher l'écriture des réglages, ou les refaire | non | application | non : lu au lancement | code présent selon l'issue ; tout le réglage : pas d'interdiction d'écrire | spec 001 (issue 340) |
| **Fichier du journal** `journal.file` | choisir son nom, le fermer ou en écrire un par catégorie | dossier de la personne | personne | non : lu au lancement | un seul fichier ; aucun par défaut ; pas un par catégorie | spec 205 (issue 340) |
| **Journal dans la console** | montrer le journal, ses couleurs et ses niveaux | erreurs | personne | non : lu au lancement | affichage sur la console sans réglage propre ; niveaux par `journal.level.*` | spec 205 (issue 340) |
| **Journal pour une machine** | écrire le journal en données lisibles par un programme | non | personne | non : lu au lancement | code présent selon l'issue ; tout le réglage : une seule forme de ligne | spec 205 (issue 340) |
| **Heure des lignes au lancement** | choisir aucune heure, locale, universelle ou écoulée | locale | personne | non : lu au lancement | code présent selon l'issue ; tout le réglage : seul le temps écoulé existe | spec 205 (issue 340) |
| **Avertissements traités en erreurs** | rendre l'avertissement fatal, ou l'inverse | non | personne | non : lu au lancement | code présent selon l'issue ; tout le réglage : pas de changement de gravité | (issue 340) |
| **Fermeture automatique** `frame.run.stop_after_ms` `frame.run.stop_after_ticks` | quitter après un temps, une mesure ou une erreur | non | personne | non : lu au lancement | après un temps ; ni mesure ni erreur | (issue 340) |

### Contenus préparés et jeu livré

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Réglages retirés du jeu** | ne pas livrer certains réglages secrets | clés et adresses | projet | oui | code présent selon l'issue ; tout le réglage : pas de liste de réglages retirés | spec 001 (issue 358) |

## Règles de chaque réglage (issue 330)

**But (issue 330)** : L'éditeur et le moteur sont **configurables à 100 %**. La personne garde toujours le choix final. Nous le prévoyons maintenant, avant d'écrire la suite.

REG-1 à REG-14 sont dans `docs/regles/10-tout-reglable.md`. Un nom d'essai dit où la règle est prouvée.

| Ce que l'issue demande | Où c'est écrit, et l'essai | Ce qui reste |
|---|---|---|
| Il a un défaut sûr : tout marche sans rien toucher. | REG-3 ; `the_defaults_are_the_declared_ones` pour l'outillage, `every_line_has_a_name_of_its_own_and_its_default_fits_its_kind` pour l'éditeur | rien |
| Il a un nom clair et une phrase d'aide, en langage simple. | REG-2, REG-13 ; `every_setting_of_the_schema_has_its_texts`, `each_line_shows_its_description_under_its_name` | rien pour un script : l'essai voit une aide absente. Le relecteur juge si elle est simple |
| Il a un type, une unité et des bornes. Une valeur fausse est refusée avec sa raison. | REG-2, REG-6 ; `every_setting_of_the_schema_has_its_texts`, `out_of_range_refused_with_range` | rien |
| Il dit où il vit : application, personne, projet, scène ou plateforme. | les portées de la règle 10 ; `each_line_names_the_source_that_gives_its_value` | rien |
| Il s'écrit une seule fois dans le code. L'éditeur, la commande et l'IA lisent la même déclaration. | REG-2, REG-4, REG-9 ; `every_setting_of_the_registry_has_one_line_on_the_page_that_names_its_domain` | rien |
| Il se trouve par la recherche, dans la fenêtre des réglages. | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` ; `a_search_that_finds_nothing_says_so` | rien |
| Il se remet au défaut d'un geste, et l'éditeur montre ce qui a changé. | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` ; `the_button_of_the_default_plays_by_one_rule_for_every_line` : le bouton du défaut joue seulement sur une ligne changée | rien |
| Il s'applique tout de suite. Sinon, l'éditeur dit qu'il faut redémarrer. | REG-7 ; `a_value_waiting_for_a_reload_shows_both_values_and_its_target` | rien |
| Un réglage rare va sous « avancé » : la page reste simple. | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`, § 11 | non repris : la spec refuse un interrupteur « avancé ». La recherche et les filtres trouvent tout sans rien cacher |
| Une fonction éteinte ne coûte rien. | REG-8, DEC-101 ; `module_restart_leaves_nothing` : un module arrêté ne laisse rien | chaque lot prouve le module qu'il livre |
| **Code déjà écrit** : trouver chaque comportement sans réglage, puis l'ajouter. Priorité 1, pour ne pas laisser de dette. | les tables « Réglages obligatoires » des specs | les lignes « code présent selon l'issue » : elles se font avec la spec de leur fonction |
| **Contrôle automatique** : les contrôles du dépôt refusent une valeur de comportement écrite en dur, et un réglage absent de l'éditeur. | REG-1, REG-13 ; `dev.hardcoded.check`, `dev.settings_coverage.check` ; `every_set_a_crate_of_the_engine_declares_is_carried_or_left_out_by_the_editor` | rien |
| **Fonctions à venir** : une issue par domaine, avec une case par besoin. | les issues 331 à 365 ; leurs cases sont dans les specs, sous « Réglages obligatoires » | rien |
| **Couverture** : chaque réglage du relevé de référence mène à une case, à un réglage existant ou à une raison de ne pas le faire. Un script le vérifie. | deux scripts du mainteneur, hors du dépôt : l'un va du relevé aux cases, l'autre des cases aux specs | rien |
| Une case se coche quand le réglage marche dans le code, l'éditeur et les commandes, avec un essai. | l'en-tête de chaque partie « Réglages obligatoires » | une ligne quitte sa table quand son essai passe |
| Une spec qui écrit une fonction lit d'abord les cases de son domaine. | les cases sont dans la spec de leur fonction | rien |
| Nous pouvons avoir plus de réglages que le relevé, jamais moins. | REG-1, REG-12 ; les deux scripts de couverture | rien |
