# commandes — 9. Surface de commande … Dans l'éditeur (partie 1/5)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

## 9. Surface de commande

### 9.1 Commandes de ce design

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `command.list` | `domain?`, `module?`, `effect?`, `available_only?`, `cursor?`, `limit?` (défaut `command.list_limit`, au plus `command.list_limit_max`) | page de l'index : nom, `summary`, classe, phase, module, disponibilité (lue par `Registry::refusal_of`, la règle de la porte, sans rien construire pour le filtre `available_only` ; la raison n'est faite que pour une ligne gardée) | `observe` | non | — |
| `command.search` | `query`, `limit?` | noms classés, avec `summary` | `observe` | non | — |
| `command.describe` | `name` | descripteur complet : schémas, détails, exemples, erreurs, classe, phase, annulation, capacités, module, disponibilité | `observe` | non | — |
| `command.get_catalog` | `format: index\|full`, `fingerprint_only?` | catalogue et empreinte, niveau d'API, modules présents, niveau des textes (`present` ou `absent`, §3.2.3) | `observe` | non | — |
| `command.call` | `name`, `args`, `dry_run?`, `wait_ms?`, `request_key?` | l'enveloppe de la commande appelée (méta-outil du mode `search`) | celui de la commande appelée | selon elle | ceux de la commande |
| `command.run_batch` | `steps` (au plus `command.batch_max_steps`), `atomic?`, `stop_on_error?`, `dry_run?`, `return?` | enveloppe par pas demandé, statut d'ensemble | la plus forte des classes des pas | selon les pas | ceux des pas |
| `command.status` | `track?` | par piste : occupation des files d'entrée et de la table d'attente des enveloppes, commandes reportées par le budget (`deferred_by_budget`) ou faute de place en sortie (`deferred_by_room`) (total et dernier pas), commandes lentes (nombre, dernières : nom, durée) ; occupation de la file de sortie, des demandes en attente, des journaux d'arguments ; `local_sources` : pour chaque source locale ouverte, son numéro, son origine, `reserve_kept`, `reserve_hits`, `reserve_misses`, `reserve_dropped`, `answers_in_flight` et `answers_unplaced` (lus par l'index des places, sans rien tenir ailleurs) ; événements perdus par sujet ; `catalog_builds` ; confirmations en attente | `observe` (`immediate`, lit des compteurs atomiques) | non | — |
| `job.list` | `state?`, `cursor?` | travaux en cours et fins gardées | `observe` | non | — |
| `job.status` | `id` | état, progression, résultat si fini | `observe` | non | — |
| `job.wait` | `id`, `wait_ms?` | comme `job.status`, après attente bornée | `observe` | non | — |
| `job.cancel` | `id` | `stopped` vrai ou faux, ce qui reste écrit | `control` | **oui** : le travail coupé se relance par la commande qui l'a lancé, d'un point de reprise s'il en a un ; ce qu'il a déjà écrit reste et est rendu | `job.finished` |
| `event.list_topics` | — | sujets, schémas des charges, abonnés | `observe` | non | — |
| `event.read` | `topics`, `after?`, `limit?` (défaut `event.read_limit`, au plus `event.read_limit_max`), `wait_ms?` (au plus `event.read_wait_max_ms`) | événements, dernier numéro, trous signalés | `observe` | non | — |
| `event.subscribe` / `event.unsubscribe` | `topics` (un sujet au moins) / `subscription` | identifiant d'abonnement (lié à la connexion) | `observe` (DEC-244 ; marque `connection_state`, §3.3) | non | — |
| `session.info` | — | hôte (genre, projet — marqué non fiable —, version, build, sortie de la préparation : `development`, `test` ou `production`, mode, capacités), transport, portées, versions de protocole, niveau d'API, empreinte du catalogue | `observe` | non | — |
| `session.list_calls` | `from?`, `limit?`, `track?` (refusé avec `scope = global`), `scope?` (`track`, `global` ou `started` : les départs de travaux de la source de l'appelant, §3.8.3) | appels appliqués, chacun avec sa passe (ou son départ) | `observe` | non | — |
| `session.export_script` | `track?`, `from?`, `to?`, `path?`, `other_players?` | script, ou chemin écrit ; `lost_calls`, `global_calls_left`, `other_actions_left` | `observe` sans `path`, `persist` avec ; `control` en plus avec `other_players` (choix du mainteneur, 2026-12-27) | **oui** avec un `path` qui existe : la version remplacée est gardée dans la réserve, `backup.restore` ; non sinon ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : un `path` vers un fichier gardé attend une personne pour qui n'a pas `admin` (§3.9.2) | — |
| `script.validate` | `path` ou `script` | erreurs par ligne : nom, module absent, arguments | `observe` | non | — |
| `script.run` | `path` ou `script`, `stop_on_error?`, `timing: recorded\|asap`, `dry_run?` | rapport : résultats, écarts aux attendus, statut | la plus forte des classes du script ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : un script qui tient une écriture marquée (un réglage marqué, un fichier gardé, la reprise d'un lot interrompu) est refusé à qui n'a pas `admin`, avant de rien jouer : on appelle cette écriture seule | selon le script | ceux des appels, `job.*` |
| `gesture.list` (troisième passe, §3.18.6) | `document?`, `track?` | gestes en cours : identifiant, document, connexion, auteur, commande de geste, âge | `observe`, `immediate` | non | — |
| `gesture.open` / `gesture.close` | `label`, `document` / `id` | identifiant de geste ; au plus `gesture.max_open` par piste, fermé seul après `gesture.max_duration_ms` | `control` | non | `gesture.closed` |
| `history.list` | `document`, `cursor?`, `limit?` (défaut `command.list_limit`, au plus `command.list_limit_max`) | pas : numéro, commande, auteur, révision, octets, objets touchés, appliqué ou défait (donc refaisable) ; bornes et pas retirés par la borne | `observe` | non | — |
| `history.get` (passe de cohérence ; demandée par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §9) | `document`, `step` | détail d'un pas : numéro, commande et arguments relevés, auteur, révision, groupe, clés (`UndoEntry::keys`), objets touchés et les changements tels que le module du document les décrit (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.14) ; `history.unknown_step` si le pas n'existe plus (retiré par la borne ou mis en réserve) | `observe` | non | — |
| `history.undo` | `document`, `step?` ou `group?`, `cascade?`, `author?`, `dry_run?` (troisième passe : `step` sans `cascade` sur un pas qui n'est pas le dernier, et `author`, rendent `history.selective_undo_blocked`, T-NON-55, §3.8.2) | pas défaits (tous ceux du groupe, dans chaque document), révision | `edit` | **oui** : il retire ou remet du contenu ; `history.redo` le refait | `history.changed` |
| `history.redo` | `document`, `dry_run?` | pas refait, révision | `edit` | **oui** : il refait un pas, `scene.changes.clear` compris ; `history.undo` le défait | `history.changed` |
| `history.clear` | `document`, `dry_run?` | nombre de pas mis en réserve, octets | `control`, annulation `recoverable` | **oui** : les pas vont dans la réserve, `history.restore` les remet | `history.changed` |
| `history.restore` | `document`, `dry_run?` | pas remis sous les pas faits depuis | `control` | non | `history.changed` |
| `backup.list` | `path?`, `group?`, `cursor?` | copies gardées par chemin : rang, date, taille, empreinte, **origine** (`replaced`, `removed`, `discarded` ; un nom de chiffres seuls se lit `replaced`), **groupe** (l'identité du lot qui l'a gardée et son ordre) et, pour un groupe, ses fichiers et s'il est **incomplet** (une copie partie sous la borne, nommée) ; avec `group`, les seules copies de ce groupe | `observe` | non | — |
| `backup.restore` | `path` et `copy?` (1 = la plus récente), ou `group` (toutes les copies d'un groupe, en un seul lot de `replace_files`) ; `dry_run?` | fichiers remis ; les versions remplacées gardées à leur tour, en un groupe ; un groupe incomplet rend `backup.unknown_copy` avec le fichier qui manque, sans rien remettre | `persist` ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : la remise d'un fichier gardé attend une personne pour qui n'a pas `admin` (§3.9.2) ; un `group`, que la porte ne lit pas, attend toujours une personne pour qui n'a pas `admin` | **oui** : les versions remplacées sont gardées à leur tour, `backup.restore {group}` de nouveau | — |
| `persist.pending.list` | — | écritures coupées (fiches de reprise : lot, fichiers, état de chacun, ce que la reprise ferait) et temporaires orphelins | `observe` | non | — |
| `persist.pending.resume` | `batch?` (toutes si absent), `accept?`, `dry_run?` | pour chaque lot : terminé, revenu, ou laissé (`persist.write_torn`) ; `accept: true` garde le disque tel qu'il est et retire la fiche | `persist` ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : attend une personne pour qui n'a pas `admin` (§3.9.2) | **oui** : terminer ou revenir remplace des fichiers, dont la version d'avant est dans la réserve (`backup.restore`) ; `accept: true` retire la fiche, les copies gardées restent | `persist.write_resumed` |
| `backup.place.list` | `root?` | **promis, pas encore dans le code** (§3.4.1) : places de copies gardées (marque, dossier, existe encore, ici) ; `backup.list` et `backup.restore` gagnent `place` | `observe` | non | — |
| `command.provider.enable`, `command.provider.disable`, `command.provider.list` | `provider` (`list` : aucun) | état de la fédération d'un fournisseur externe (§3.14.1, option `federation`) | `control`, `control`, `observe` | non | `command.catalog_changed` |
| `confirmation.list` | — | confirmations en attente : jeton, commande, plan, et `work` : un nombre qui change avec le travail non enregistré que l'appel perdrait (0 : rien n'est perdu) | `observe` | non | — |
| `confirmation.approve` / `confirmation.reject` | `token` ; pour `approve`, `session?` et `work?` : le travail dont la personne est informée ; un autre travail rend `command.conflict`, et rien n'est fait | résultat de la commande confirmée, ou refus ; pour `reject`, la commande rejetée et ses arguments | portée `approve` (jamais MCP ni HTTP) | `approve` : selon la commande ; `reject` : **oui** : la demande en attente est retirée ; `undone_by = result` : l'appelant rappelle la commande que le résultat nomme, qui redemande une confirmation | `confirmation.resolved` |
| `link.status` | — | point d'entrée allumé ou non (`serving`, `ended`, `off`), forme, transport, socket, connexions saluées et en attente du salut, places, portées d'une connexion neuve par genre (agent, terminal), compteurs de la vie en cours (`accepted`, `peers_refused`, `tokens_refused`, `busy_refused`, `malformed`, `cut_slow`, `unclaimed`, `greetings_late`, `greetings_displaced`) ; résultat `link.status_result` : `state`, `form`, `transport` (`unix`, `tcp`), `socket`, `connections`, `greeting`, `places`, `grants`, `terminal_grants`, `confirm_classes`, les compteurs ; `ended` : la boucle s'est arrêtée sur une erreur du système, que le journal dit, et éteindre puis rallumer le module la rouvre ; `off` : tous les autres champs vides ou à zéro, sans refus | `observe`, globale, `when_module_off = allow` | non | — |
| `link.connection.list` | — | connexions saluées, par numéro de source croissant : numéro, genre, transport, pair, portées, `approve`, appels en cours ; et le compte de celles qui n'ont pas salué | `observe`, globale | non | — |
| `link.connection.close` | `connection` (le numéro de la source de la connexion) | la connexion et ses appels en cours ; refus : `link.unknown_connection`, et la connexion de l'appelant (`invalid_arguments`) | `control`, globale, déclarée `admin` | **oui** : le client se reconnecte et reprend sa source et ses clés ; ses appels en cours sont rendus coupés (`link.interrupted`) ; marque sans retour, sans `loses_work` (§9.1) | `link.disconnected` |
| `link.connection.set_grants` | `connection`, `grants`, `confirm_classes?` | portées effectives de la connexion, et celles d'avant ; `approve` refusé (`permission_denied`), jamais donné ni retiré ; des portées égales : `unchanged` (§9.1) | `control`, globale, déclarée `admin` | **oui** : la même commande avec les portées d'avant, que le résultat rend | `link.grants_changed` |
| `host.list` | — | hôtes annoncés dans le dossier privé : genre, projet, dossier du projet (`project_folder`, que `--attach` prend), processus, version du fil, joignable ou non | `observe` | non | — |
| `host.launch` | `program`, `headless?`, `grant?`, `args?` | hôte lancé en enfant de l'outil : processus, annonce ; `grant` borné par les portées de l'appelant | `control`, déclarée `admin` | non | — |
| `http.enable` / `http.disable` | `port?` / — | serveur HTTP de l'outil allumé (adresse, port écrit dans l'annonce) ou éteint ; `disable` rend les connexions HTTP coupées et le port d'avant | `control`, déclarée `admin` | `enable` : non ; `disable` : **oui** : il coupe les connexions HTTP, comme `link.connection.close` ; `undone_by = "http.enable"` avec le port d'avant, que le résultat rend ; les clients se reconnectent ; leurs appels en cours reçoivent leur réponse dans `command.stop_wait_max_ms`, coupés passé cette borne | — |
| `http.status` | — | allumé ou non, adresse, port, connexions, origines admises | `observe` | non | — |
| `utcp.get_manual` | `templates?` | manuel UTCP 1.1 | `observe` | non | — |
| `utcp.export_manual` | `path`, `templates?` | chemin écrit | `persist` | **oui** sur un fichier qui existe : version remplacée gardée, `backup.restore` ; non sinon | — |
| `mcp.get_client_config` | `client?`, `launch?` | ligne de configuration à donner à un client MCP (commande `t3dd mcp --attach` ou `--launch`) | `observe` | non | — |
| `play.player.list` | `track?` | joueurs du monde de la piste : identifiant, local ou non, sources liées, dernier `seq`, actions acceptées, doublons, refus par quota, retards | `observe` | non | — |
| `play.player.add` | `track?`, `dry_run?` | identifiant du joueur ajouté (le suivant de la table du monde, donc le même au rejeu) ; dans une paire, la réponse reste `pending` jusqu'au pas où le joueur entre dans les deux mondes, puis rend l'identifiant (les deux tables, égales, donnent le même) ; un joueur local de plus (écran partagé, joueur factice d'un test) ; refusé d'une origine distante ; table pleine (`command.play.max_players`) : `play.too_many_players` | `control`, `frame_boundary` | non | `play.player.added` |
| `play.player.remove` | `player`, `track?`, `dry_run?` | joueur retiré ; ses liaisons tombent ; ses actions encore datées dans la file sont refusées (`play.unknown_player`) | `control`, `frame_boundary` | **oui**, sans retour par nature : un joueur retiré d'une partie en cours ne revient pas tel quel (`play.player.add` en ajoute un neuf) ; marque `no_way_back` (partie en cours, sans `loses_work` : droits de sa classe), DEC-270 | `play.player.removed` |
| `play.binding.set` | `player`, `track?`, `dry_run?` | liaison de la source appelante (cette connexion, l'interface, ce script) au joueur, pour les commandes `input` qu'elle enverra ensuite ; refusée tout de suite si la liste publiée des joueurs ne le connaît pas (§3.16) ; un agent qui teste un jeu à deux joueurs ouvre deux connexions et lie chacune à un joueur (DEC-132) | `control`, `immediate` | **oui** quand la source était liée à un autre joueur : `play.binding.set` à ce joueur, que `play.binding.get` rend avant ; non sinon | — |
| `play.binding.get` | `track?` | joueur lié à la source appelante, et « joueur retiré » si la liste publiée ne le connaît plus | `observe`, `immediate` | non | — |
| `job.pause` / `job.resume` (seconde passe, §3.7.1) | `id` | état du travail ; `resume` reprend aussi d'un point de reprise après relance (`resumable = checkpoint`) | `control` | non | `job.paused`, `job.resumed` |
| `job.list` : argument `resumable?` (seconde passe) | — | travaux reprenables, points de reprise trouvés et leur empreinte | `observe` | non | — |
| `http.get_openapi` / `http.export_openapi` (seconde passe, T-PIL-7) | — / `path` | catalogue en OpenAPI 3.1 ; chemin écrit | `observe` / `persist` | non / **oui** sur un fichier qui existe : version remplacée gardée, `backup.restore` | — |
| `cli.get_completions` (seconde passe, T-PIL-7) | `shell` | script de complétion du shell | `observe` | non | — |
| `command.time_base.list` (seconde passe, §3.16) | — | bases de temps inscrites (séquences, horloges audio, codes temporels), leur module et leur état | `observe` | non | — |

Les commandes `link.*` appartiennent au module `link` (`link.status` se déclare
`when_module_off = allow` : un point d'entrée éteint se lit par l'appel interne) ; elles
sont globales, jouées au nœud S2 sur le tableau des connexions que la boucle publie sans
verrou dans la ressource d'état du module ;
`utcp.*`, `mcp.*`, `host.*`, `http.*` et les commandes du terminal sont servies par l'outil
`t3dd`, hors de tout hôte ; les autres sont du socle (`backup.*` et `history.*` par
`t3dd_command`). Allumer ou éteindre le module `link` lui-même (`module.enable`,
`module.disable`) coupe ou ouvre le point d'entrée : `link` le déclare réservé à `admin`
dans ses métadonnées (demande à `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §13), vérifié à l'étape 4 de la porte (§3.5.1).

Codes du domaine `history` : `history.selective_undo_blocked` (troisième passe : annulation sélective par clés bloquée jusqu'à la lecture des brevets, T-NON-55), `history.step_conflict` (réservé au chemin sélectif, levé en P8), `history.nothing_to_undo` (rendu en
`unchanged` avec ce code en avertissement, pas en échec), `history.unknown_step`,
`history.nothing_to_restore`. Codes du domaine `persist` : `persist.write_interrupted` (avertissement), `persist.write_torn`, `persist.no_data_dir`. Codes du module `link` : `link.interrupted`,
`link.unsafe_dir`, `link.no_private_dir`, `link.socket_path_too_long`, `link.local_transport_unavailable`, `link.waker_taken`, `link.unknown_connection` (un numéro qu'aucune connexion saluée ne porte ; `hint_command = "link.connection.list"`), `link.answer_too_large` (retiré par le [`006-commandes-securite.md` §3.9.3](006-commandes-securite.md) : `command.answer_too_large`), `link.waker_taken`, `link.unknown_connection`. Code du domaine
`backup` : `backup.unknown_copy`. Codes des commandes de jeu (§3.16), possédés par
`t3dd_command`, au domaine `play` : `play.rate_limited`, `play.too_early`, `play.too_late`, `play.too_many_held`,
`play.too_many_pending`, `play.duplicate` (avertissement d'un `unchanged`),
`play.unknown_player`, `play.too_many_sources`, `play.too_many_players`, `play.pair_queue_full`, `play.not_an_input` ; et, à la porte, `command.not_from_remote`. Troisième passe : `command.subdomain_ceded`, `command.ref_dangling`, `command.refused_by_host` (§3.18), `script.checkpoint_mismatch` (§3.18.5), `history.step_failed` (une entrée à tuiles qui n'a pu tout remettre, §3.18.6). Seconde passe : `command.no_time_base` (une date sur une base non inscrite, §3.16), `command.sample_rate_mismatch` (une date en échantillons à une autre cadence que celle de son horloge, §3.16), `command.timecode_format_mismatch` (un code temporel dont le format donné n'est pas celui de sa source, §3.16), `command.path_in_play_input` (refus à l'inscription, §3.16), `job.checkpoint_stale` (§3.7.1). Les commandes `play.*` sont du socle (`t3dd_command`) ; leurs
sujets : `play.player.added {track, player}`, `play.player.removed {track, player}`.

Sujets d'événements de ce design : `history.changed {document, step, revision}`,
`history.trimmed {document, removed_steps, bytes}`, `command.catalog_changed {fingerprint}`,
`command.applied {invocation, name, status, track, tick}` (sur abonnement explicite, volume
élevé), `job.progress`, `job.finished`, `confirmation.requested`, `confirmation.resolved {token, outcome}` (son issue : 1 approuvée, 0 refusée, 2 échue à son heure, seul 1 vaut une approbation),
`gesture.closed {gesture, reason}`, `persist.write_resumed {batch, files, outcome}`, `link.connected`, `link.disconnected`,
`link.grants_changed` (charge `event.words` ; mots et causes au §3.1.2), `event.gap`.

### 9.2 Commandes que d'autres designs déclarent avec ce mécanisme

Ce design n'en est pas le propriétaire ; il les cite pour que rien ne manque (`EX-2`,
surface minimale du brief), dans leur **forme définitive** selon §9.3. Les noms de la
colonne de gauche remplacent ceux, provisoires, de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §9 (correspondance en §13).

| Commandes et sujets | Qui les déclare | Remarque |
|---------------------|-----------------|----------|
| `module.list`, `module.describe` (état, raison, mémoire de ses étiquettes, systèmes, `requires`), `module.enable` (attente sur un événement : `done = module.started`, `failed = module.start_failed`), `module.disable` (`done = module.stopped`, `failed = module.stop_cancelled` ; ce qui reste après un arrêt est dit par `module.stop_left_over`) (portée `admin` en plus pour un module qui la déclare, comme `link` ; à l'échéance, `pending` porte l'invocation), `module.list_changes` (ce qui l'a allumé ou éteint : défaut du projet, commande et son invocation, besoin d'une scène), `module.get_switch_outcome {invocation}` (`observe`, `immediate` : l'issue d'une demande d'allumage ou d'extinction après `pending`, quatre réponses : « pas encore appliquée » (`not_applied` : la demande est déposée, l'hôte ne l'a pas encore prise), « en attente » (`waiting`, le module nommé), la réponse (la même que la réponse finale), ou « introuvable » (`not_found`, avec le compte des enregistrements perdus) ; c'est la commande que nomme l'aide de `pending` de `module.enable`, `module.disable` et `module.reopen`, §3.7.3) ; sujets `module.started`, `module.stopped` | `t3dd_module` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), à son étape `declare` | `enable` : `control` ; `disable` : `control`, **destructrice** : elle rend des données d'exécution qui se reconstruisent, aucune donnée du projet perdue ; `undone_by = "module.enable"` ; un module qui ne peut pas changer d'état à chaud le dit (`unavailable`, raison) ; la fin de `enable`, `disable` et `reopen` est un événement (`WaitOn::Ending`, 005 §3.7.3) |
| `journal.read`, `journal.clear`, `journal.channel.list` ; sujets `journal.record`, `journal.cleared` | la façade `t3dd_engine` (`t3dd_journal` est en couche 0 et ne peut pas dépendre de ce registre) | `journal.clear` : **demandé à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` en `control`** : il pose une marque de lecture et n'efface rien, les enregistrements partent par la rotation normale de l'anneau ; `journal.read {from_start: true}` relit ce qui reste (§3.4.1) ; l'abonnement passe par `event.subscribe {topics: ["journal.record"]}`, pas par une commande à part ; le niveau d'un canal est un réglage (`journal.level.<canal>`), donc `setting.set` |
| `memory.status`, `memory.info` (allocateur), `memory.trim`, `memory.tag.list`, `memory.arena.list`, `memory.pool.list`, `memory.pressure.get`, `memory.pressure.simulate` (alias déclaré de `setting.fact.simulate`, §3.5.3) ; sujets `memory.trimmed`, `memory.pressure.changed` | la façade `t3dd_engine` | `trim` : `control` ; `pressure.simulate` : `control` |
| `error.list`, `name.status`, `name.get` (lire un nom sans l'interner) | la façade `t3dd_engine` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §9) | — |
| `engine.info`, `engine.stop` ; sujet `engine.stopping` | la façade `t3dd_engine` | `stop` : `control` (arrêt propre, ordre inverse) ; **devant des changements non enregistrés, l'arrêt ne les perd pas** (`006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` A22) : il en garde d'abord une copie dans la réserve commune, et refuse s'il ne peut pas la garder ; `engine.stop {discard_unsaved}` est la seule voie qui les perd, marquée `no_way_back(loses_work)` : l'accord d'une personne d'abord (§3.9.2) ; demande à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` |
| `profiling.status` | la façade `t3dd_engine` (`t3dd_profiling`, couche 0) | reçu de P0 |
| `project.create`, `project.module.add` (avec `only_in`), `project.module.remove`, `project.module.set` (changer la marque `only_in` d'un module pris, §3.2.3), `project.module.list` et `project.module.describe` (tous les modules du moteur, pris ou non, marque, défaut, requis : la fenêtre des modules, §3.2.2), ajoutées par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (DEC-110, DEC-113), `project.module.suggest` (modules pris inutiles, modules manquants), `project.module.generate` (écrit la liste des modules du jeu), `project.module.check` (la liste correspond au manifeste ; l'annuaire n'est pas périmé ; un domaine par module), `project.module.export_catalog`, `project.module.check_presence` (un exécutable ne contient que les modules choisis ; il dit aussi si les textes y sont, §3.2.3) ; sujets `project.created`, `project.module.changed` | **l'outil `t3dd`** : ces commandes travaillent sur les fichiers d'un projet, avec ou sans hôte, dans le dépôt d'un jeu comme dans celui du moteur ; leur logique est spécifiée par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; l'éditeur les fédère (§3.2.2) | `add`, `remove`, `set`, `generate`, `create`, `export_catalog` : `persist`, par `replace_file` (§3.4.1) ; `list`, `describe` : `observe` (elles lisent le catalogue des modules et le manifeste, sans lancer `cargo`) ; `check`, `check_presence`, `suggest` : `control`, parce qu'elles lancent `cargo` (§3.4) ; logique dans `t3dd_project` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, lot L8) |
| `project.validate {deny?}` (seconde passe, DEC-143, DEC-188 ; demandé par `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.15 et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19) : vérifie les fichiers que le pilote de fusion couvre (`*.scene.toml`, `*.scene/**/*.toml`, `settings/**/*.toml`, la liste que `project.vcs.generate` écrit dans `.gitattributes`) et **refuse un projet qui garde une table `[[merge_conflict]]`** (`project.merge_conflict_left`, avec le fichier, le nombre d'entrées et la première ligne) ; il refuse aussi les marques de conflit textuelles laissées par le repli sur `git merge-file` (`project.text_conflict_marks`) et un fichier illisible (`project.file_unreadable`) ; `deny` choisit parmi ces trois vérifications, toutes par défaut ; statut de sortie non nul en cas de refus, pour la CI d'un jeu et un crochet de git ; sujet aucun | **l'outil `t3dd`**, sans hôte : la lecture passe par la syntaxe de `t3dd_scene` sans son option `engine` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19) et par le lecteur de fichiers de `t3dd_settings`, fichier par fichier, sans projeter de monde ; la liste des fichiers vient de `t3dd_project` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, lot L8) | `observe` (il lit et ne change rien) ; logique dans `t3dd_cli` (`commandes-L6`), qui lie déjà ces deux lecteurs pour le pilote de fusion |
| `task.*` (`task.thread.list`, `task.worker.list`, `task.topology.get`, `task.topology.reread` en `control`…) et les codes du domaine `task` (`task.access_conflict`, `task.graph_cycle`…) | `t3dd_tasks` lui-même (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) : il dépend de `t3dd_command` et de ses macros, sans cycle puisque `t3dd_command` ne dépend pas de lui | ses codes entrent dans la liste fermée par sa déclaration |
| `entity.*`, `component.*`, `world.*` (dont `world.event.list`, `world.event.read`, `world.event.add`), `system.*` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`15dd586`) | noms vérifiés contre §9.3 : conformes (`list`, `read`, `add` sont dans la liste ; `event` est un sous-domaine de `world`) |
| `scene.*` (dont `scene.reload`, `scene.document.set`, `scene.projection.set` : verbes `reload` et `set` de §9.3, conformes) | le **module** `scene` (`t3dd_scene`), module au choix pris par défaut : réponse du mainteneur à la question 1 de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (DEC-108) | ses pas d'annulation passent par l'historique générique (§3.8.2) |
| `frame.status`, `frame.pause`, `frame.resume`, `frame.step`, `frame.wait`, `frame.history.read`, `frame.track.list`, `frame.track.describe`, `frame.idle.check` | `t3dd_frame` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9) | la cadence du pas n'est pas une commande : c'est le réglage `frame.sim.rate_hz` (`setting.set`) |
| `setting.*` (dont `setting.file.reload`, `setting.file.list`, `setting.profile.create`, `set`, `clear`, `remove`, `setting.platform.create`, `remove`, `setting.platform.match.set`, `setting.platform.match.clear`, `setting.platform.order.set`), `scene.setting.*` ; sujet `setting.changed` | `t3dd_settings` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` `0ccf7b2`), domaine `setting` du socle ; `scene.setting.*` dans le domaine `scene` | §3.11 ; les réglages globaux ont `scope = global` ; noms vérifiés contre §9.3 : conformes (le verbe `restore` est ajouté à la liste, deux sous-domaines sont admis) |
| `dev.*` | `xtask`, par le lot d'outillage de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`) | §3.14 ; propres au dépôt du moteur |

### 9.3 Grammaire des noms (pour tous les designs)

- `domaine.verbe`, `domaine.verbe_objet`, `domaine.sous_domaine.verbe[_objet]`, ou, au plus
  profond, deux sous-domaines (`setting.platform.match.set`) ; minuscules ASCII, chiffres,
  `_` ; segments séparés par `.` ; 64 caractères au plus.
- **Domaine au singulier**, pour les commandes, les réglages, les sujets et les codes
  d'erreur : un seul espace de domaines (passe de cohérence du 2026-11-19 : `tasks.*` et
  `settings.*` deviennent `task.*` et `setting.*`, dans `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`). Un
  domaine appartient à un seul module ou au socle (§3.2). Le domaine d'un module est son nom.
  Domaines du socle : `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`,
  `module`, `journal`, `memory`, `error`, `name`, `engine`, `profiling`, `base` (les codes
  d'erreur de `t3dd_base`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13), `math` (le réglage `math.deterministic`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
  §9), `id` (au singulier : le réglage de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` est `id.session_seed`), `task` (possédé par
  `t3dd_tasks`), `ecs` (réglages et codes d'erreur de l'ECS, `ecs.chunk.*`, `ecs.apply.*`,
  `ecs.family_name_invalid`…, possédés par `t3dd_ecs` ; ses commandes sont dans `entity`,
  `component`, `world` et `system`), `entity`, `component`, `world`, `system`, `history`, `backup`, `persist` et
  `play` (possédés par `t3dd_command` ; `play` porte les joueurs et les liaisons des commandes de
  jeu, §3.16), `frame`, `setting` (possédé par `t3dd_settings`). Un domaine peut n'avoir que des
  réglages ou des codes, sans commande (`base`, `math`, `ecs`). Le domaine `scene`
  appartient au module `scene` (DEC-108, ci-dessus).
  Domaines de l'outil `t3dd` : `project`, `host`, `mcp`, `utcp`, `http`, `shader_build` (la
  construction des shaders, spec 013), `cli` (`cli` ne
  porte que des réglages : un domaine peut n'avoir que des réglages). Domaine de
  l'outillage du dépôt : `dev`. **Ces listes sont publiées par `t3dd_command`** comme
  constantes (`CORE_DOMAINS`, `TOOL_DOMAINS` : `&'static [&'static str]`, plus `DEV_DOMAIN`),
  la seule copie : le gel du registre et `project.module.check` s'en servent, et
  `dev.crate_graph.check` les lit pour refuser qu'un module prenne un domaine du socle ou de
  l'outil (demande D4 de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.16 ; lot `commandes-L1`).
- **Sous-domaine ou verbe et objet** : un sous-domaine quand l'objet est une collection
  ou une chose qui a plusieurs verbes (`memory.pressure.get`, `memory.pressure.simulate` ;
  `project.module.add`, `project.module.remove`) ; sinon le verbe et l'objet en un segment
  (`event.list_topics`, `session.export_script`).
- **Verbes admis**, chacun avec un seul sens : `get` (un élément), `list` (énumérer,
  paginé), `search`, `describe` (métadonnées et schéma), `read` (contenu ou flux), `set`
  (poser une valeur), `create`, `destroy`, `add`, `remove` (appartenance à une
  collection), `open`, `close`, `save`, `save_as`, `run`, `stop`, `pause`, `resume`,
  `step`, `wait`, `cancel`, `enable`, `disable`, `export`, `import`, `generate` (écrire un
  fichier dérivé), `reload` (relire depuis le disque et appliquer), `undo` (défaire un pas
  d'annulation), `redo` (le refaire), `reread` (relire un fait du système qui n'est pas un
  fichier, comme la topologie des cœurs : `task.topology.reread`), `restore` (remettre ce
  qui a été gardé : une copie,
  une réserve), `call` (exécuter une commande désignée par son nom : la méta-commande
  `command.call`), `launch` (lancer un processus), `diff`, `migrate`,
  `validate`, `check`, `measure`, `trim` (rendre de la
  mémoire gardée), `clear` (vider), `simulate`, `suggest`, `subscribe`, `unsubscribe`,
  `approve`, `reject`, `status`, `info`. La liste ne s'allonge que par amendement de ce
  design. Une forme au pluriel n'existe pas : une commande prend un ou plusieurs éléments.
  **Ajouté pour `editor.capture`** (`009-editeur`, fiche 011) : `capture` (rendre une image de ce qui est
  montré, sans rien y changer) ; plusieurs specs nomment déjà une commande ainsi.
  **Ajouté pour `frame.rollback.replay`** (§3.4.1, spec 094) : `replay` (jouer de nouveau, à l'identique, ce
  qui a été gardé). Pas `redo` : il refait un geste annulé de l'historique.
  **Ajoutés par la troisième passe** : `load` (faire entrer dans la mémoire d'une piste une donnée qui a
  déjà une identité : une cellule, un écart de cellule) et `unload` (l'en faire sortir sans la détruire
  ni l'écrire), §3.18.1. **Ajoutés par la seconde passe** : `merge` (fusionner trois versions d'un document en une :
  `scene.merge`, DEC-143) et `move` (faire passer des éléments d'un endroit à un autre : des
  entités d'un monde à un autre, `entity.move`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19 ; plus tard un asset d'un dossier à
  un autre, P4). `capture` et `dump` ne sont **pas** ajoutés :
  `export` et `read` disent la même chose. **Ajouté** (DEC-315) : `copy`
  (mettre une donnée sur le presse-papiers du système, sans rien changer à ce qu'elle désigne ; sa première commande est `editor.setting.copy_name {name}`, « Copier le nom » du menu d'une ligne de la fenêtre des réglages). Pas `export` : il fait sortir une donnée vers un fichier ou un autre outil, dans le format de celui-ci. Pas `read` : il rend une donnée à l'appelant sans la poser nulle part. L'éditeur de code de Microsoft (`editor.action.clipboardCopyAction`) nomme ainsi le même geste. **Choix du conducteur (2026-12-21)** : `request` (demander une chose qu'une autre partie fera à son heure ; sa première commande est `frame.output.request_image`, qui demande une image que la boucle dessine à son cycle suivant). Aucun autre verbe de la liste ne le dit : `run` et `generate` font la chose eux-mêmes. Le code tient la liste dans `crates/t3dd_command/src/grammar.rs` (`VERBS`).
- **Domaines réservés** (seconde passe ; DEC-144, DEC-170, DEC-180, DEC-181).
  Un domaine réservé n'appartient encore à personne : le registre refuse au gel qu'un autre module
  que celui nommé le prenne (`command.domain_reserved`, avec son propriétaire prévu), et
  `dev.crate_graph.check` le lit dans la constante `RESERVED_DOMAINS` (publiée par `t3dd_command`
  avec `CORE_DOMAINS`, chaque domaine avec le module qui le possède). La liste est **mot pour mot**
  celle des modules de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2, dans le même ordre : `anim` (l'animation, P6b), `audio` (le
  son, P6b), `npc`, `nav`, `crowd` (P6d ; jamais `pnj` ni `foule` : un nom de
  commande est un identifiant, donc en anglais, `07-conventions-rust.md`), `debug` (avec `inspect`,
  `trace`, `replay` : les quatre au module `debug`, DEC-144, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.15, son domaine et trois
  `extra-domains` de son manifeste ; marque `test`, absent d'une sortie « production »), `console`
  (DEC-144), `render` (le rendu, P2 et P3, dont `render.job.*` de P6e), `net` (le réseau, pris par
  défaut, DEC-147, P9) ; depuis la troisième passe (§3.18.1), `ui`, `effects`, `input`, `water`, `traffic` et `editor` ; `world`
  reste au socle, et ses cinq sous-domaines cédés au module `world` sont dans `CEDED_SUBDOMAINS` (DEC-218). Chaque domaine appartient au module de même nom ; seuls `inspect`, `trace`
  et `replay` sont des domaines en plus, tous trois au module `debug`. Un domaine qu'un module prend
  en plus du sien (`extra-domains`) doit être réservé à **ce** module, sinon le gel le refuse
  (`command.domain_reserved`). Un module qui veut un autre domaine le demande par amendement.
  **Les domaines des chantiers à venir qui ne sont pas encore réservés** prennent le nom de leur
  module, en mot anglais courant : la végétation de P6c sera `vegetation` (module et crate
  `t3dd_vegetation`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/003-chantier-terrain-vegetation.md`) (nos noms, T3D-10) ;
  le terrain sera `terrain`. Un domaine réservé s'écrit sous sa forme courte de la liste ci-dessus
  (`anim`, `nav`, `net`, `ui`, `npc`), jamais sous une forme longue. Le banc
  `prep-commandes-recherche` le suit déjà : sa grammaire synthétique a reçu `vegetation` et ces
  formes courtes à sa relecture de conformité, avant toute mesure.
- **Sujets d'événements** : `domaine[.sous_domaine].evenement`, l'événement étant un
  participe passé (`module.started`, `memory.trimmed`) ou un nom (`job.progress`,
  `journal.record`).
- **Codes d'erreur** : `domaine.raison` (§3.5.3).
- Tous les noms sont à nous (T3D-10) ; le contrôle du vocabulaire s'applique aux noms de commandes.

