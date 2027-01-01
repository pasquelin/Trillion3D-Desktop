# commandes — 3.12 Les trois surfaces … 3.18 Troisième passe : interface, grands mondes, son, effets, code de jeu, éditeur (DEC-185 à DEC-210) (partie 1/3)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

### 3.12 Les trois surfaces

Toutes trois lisent le **même catalogue**, transmis une fois par l'hôte à l'outil `t3dd`
avec son empreinte, et gardé sur disque par empreinte : sans hôte, la liste s'affiche et
un appel répond comment lancer ou rejoindre un hôte.

#### 3.12.1 Terminal (`t3dd_cli`, programme `t3dd`)

- Arbre de sous-commandes construit à l'exécution depuis le catalogue avec l'interface de
  construction de `clap` : `t3dd frame step --steps 4`, `t3dd call frame.step --args
  '{"steps":4}'`. Aucune seconde définition des arguments : un champ est une option
  `--champ`, un champ composé se donne en JSON ou par `--args`.
- Sortie JSON (l'enveloppe) quand la sortie n'est pas un terminal, ou avec `--json` ;
  rendu humain sinon (tableaux pour les listes, clé : valeur pour les objets).
- **Chaque sous-commande du terminal est une commande du catalogue**, sauf les points
  d'entrée de processus déclarés plus bas :

| Terminal | Commande du catalogue |
|----------|-----------------------|
| `t3dd <domaine> <verbe> …`, `t3dd call <nom> --args …` | la commande nommée ; `command.call` |
| `t3dd script run <fichier>` | `script.run` |
| `t3dd events follow --topics …` (une ligne JSON par événement) | `event.read`, rappelée avec `after` |
| `t3dd confirm <jeton>` | `confirmation.approve` |
| `t3dd hosts` | `host.list` |
| `t3dd launch <hôte> …` (et l'option `--launch`) | `host.launch` |
| `t3dd http on`, `t3dd http off`, `t3dd http status` | `http.enable`, `http.disable`, `http.status` |
| `t3dd utcp manual` | `utcp.get_manual` |

  Les **points d'entrée de processus** ne peuvent pas être des commandes ; leur liste est
  déclarée dans `t3dd_cli` et lue par le test `parity_terminal_to_catalog`, chacun avec sa
  raison :

| Point d'entrée | Pourquoi ce n'est pas une commande |
|----------------|------------------------------------|
| `t3dd mcp [--attach \| --launch …]` | il fait de l'entrée et de la sortie standard **du processus lui-même** le canal MCP ; une commande s'appelle par un canal qui existe déjà, elle ne peut pas devenir ce canal. Une fois lancé, tout ce qu'il fait passe par des commandes (`host.*`, `mcp.*`, le catalogue) |
| `t3dd serve [--http]` | il garde l'outil en vie comme serveur, sans terminal ; une commande rend une réponse et finit. `--http` n'est qu'un raccourci : il appelle `http.enable` au démarrage |
| `--help`, `--version` | l'aide est tirée de `command.describe`, la version de `session.info` ; aucune action |
| `t3dd merge-driver %O %A %B %P` (seconde passe, DEC-143) | git l'appelle comme un programme, avec trois chemins de fichiers, et lit son statut de sortie (0 sans conflit, 1 avec) ; il tourne sans hôte, sur une machine où le jeu n'est pas construit. Son travail est celui de `scene.merge` (et, pour un fichier de réglages, de la fusion de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.11), par la **même fonction** : l'outil lie `t3dd_scene` sans son option `engine` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19) et `t3dd_settings` ; il choisit d'après la clé `format` du fichier, et laisse à `git merge-file` ce qu'il ne sait pas lire |

**Complétion des noms** (seconde passe, T-PIL-7). `cli.get_completions {shell}` (commande de
l'outil, `observe` ; `zsh`, `bash`, `fish`, `powershell`) rend le script de complétion du shell,
tiré du catalogue (`t3dd cli get-completions zsh > …`) ; la complétion **dynamique** (les noms de
commandes, de réglages, de pistes et d'objets) passe par le mécanisme `unstable-dynamic` de
`clap_complete` 4.6.12 (MIT OR Apache-2.0 ; dépendances optionnelles de cette option : `clap_lex`,
`completest`, `completest-pty`, `is_executable`, `shlex`, chaîne à contrôler par `cargo deny` au lot),
**épinglé** à sa version exacte parce que l'option est déclarée instable. Test
`completions_cover_catalog` (L6, zsh, bash et fish).

- Statut de sortie stable :

| Statut | Sens |
|:---:|------|
| 0 | `done` ou `unchanged` (pour un script : tous les appels) |
| 1 | `failed` : la commande a échoué |
| 2 | ligne de commande non comprise : `unknown_command`, `invalid_arguments` |
| 3 | refusé : `permission_denied`, `needs_confirmation`, `confirmation_expired` (personne n'a répondu à temps), `unavailable`, `unsupported_in_mode`, `module_off`, `module.blocked`, `module.starting`, `module_absent` |
| 4 | lien : aucun hôte, `link.interrupted`, `timeout` du transport |
| 5 | partiel : lot ou script sans arrêt sur erreur, au moins un appel en échec |

Les statuts 0, 1 et 2 gardent le sens qu'ils avaient dans l'outillage de P0
(`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §9). Le statut 5 se lit au champ `status` du résultat (`partial` de
`command.run_batch`).

**Les statuts s'écrivent une fois.** Les valeurs vivent dans `t3dd_base::exit_status`
(`DONE`, `USAGE`, `REFUSED`, `FAILED`, …) ; `t3dd_cli` ne les redéfinit pas. La règle commune
d'un échec est `t3dd_command::codes::failure_exit_status(code)` : commande inconnue ou
arguments refusés → `USAGE` ; `permission_denied`, `needs_confirmation`, `unavailable`,
`unsupported_in_mode`, `module_off`, `module_absent` → `REFUSED` ; le reste → `FAILED`.
`t3dd_cli` y ajoute `LINK` pour les codes du lien ; `xtask` la prend telle quelle. Les
fonctions qui donnent le statut d'une enveloppe s'appellent `envelope_status`. Différence
voulue : une réponse `pending` termine le terminal sur `DONE` (un travail accepté) et
l'outillage sur `FAILED` (un appel de l'outil va à son terme avant de répondre).

**Le nom de l'outil s'écrit une fois** : `t3dd_command::grammar::TOOL_NAME` (`t3dd`), dans la
plus basse crate que les surfaces partagent. `t3dd_cli`, `t3dd_mcp` (`SERVER_NAME`, clé du
serveur dans la configuration d'un client) et `t3dd_utcp` (`PROGRAM`, `PROVIDER_NAME`) le
prennent, comme le titre du document OpenAPI. Le programme vérifie à la compilation que son
nom de binaire (`env!("CARGO_BIN_NAME")`) est `TOOL_NAME` (`t3dd_base::named_below!`). Restent
écrits à part : le `[[bin]] name` du manifeste, les exemples d'arguments d'un attribut, les
noms internes préfixés (`t3dd:launch`, `t3dd-cli-…`), le dossier du moteur chez la personne
(`t3dd_user_folders::ENGINE_USER_FOLDER`, un autre sens) et la table de métadonnées de Cargo
de l'outillage. `grammar::domain_of` est une fonction constante.

##### Le programme `t3dd` tel que livré

- **Hôte.** `t3dd_engine::start` (genre `tool`, profil `headless`, option `federation`) donne
  le registre gelé (`CORE_SET`, `FEDERATION_SET`, `command.provider.*`), le registre de
  réglages et ses sources, la lecture de `--project`, `--set`, `--settings-file`, `--fact` et
  `--grant`, et la boucle de service. Le programme passe ses ensembles (`tool_sets` : `cli.*`,
  `cli.provider.*`, `http.*`, `mcp.*`, `utcp.*`, `link.*`, puis `project.*` tels que
  `t3dd_project_settings::SETTING_SETS` les liste) et ses commandes (`ProgramCommands`). L'état
  que lisent ses commandes (dossier privé, attente d'un lancement, porte servie, valeurs
  `utcp.*`) est un `OnceLock` du processus (`ToolContext`). Un argument non UTF-8 est refusé
  (statut 2). Un démarrage refusé sort en 2 pour un argument, un fait ou un fichier de réglages
  refusés (`ARGUMENT_INVALID`, `FACT_INVALID`, `FILE_REFUSED` de `t3dd_engine`), en 1 sinon.
- **Coût.** Un démarrage d'hôte par appel du terminal : environ 0,3 s sur la machine de mesure
  chargée, non mesuré au calme. Budget : §6, ligne « gel du registre et construction du
  catalogue, 1 000 commandes », ≤ 20 ms `[à mesurer]` ; l'outil le dépasse sans doute.
  `bench/commandes-latence` (`commandes-L9`) tranche : au-delà, l'outil garde un processus
  vivant (`t3dd serve`) que le terminal rejoint.
- **Arbre et mode.** Le mode (`mcp`, `serve`, terminal) se lit à la sous-commande que rend
  `clap`, jamais à un mot de la ligne. `t3dd mcp --help` et `t3dd serve --help` sortent en 0 ;
  `serve --htpp` sort en 2. Les options propres à l'outil ont des identifiants à part
  (`t3dd:args`, `t3dd:attach`…) : un champ de schéma nommé `name`, `args`, `attach` ou `file`
  ne s'y confond pas. `clap` est construit sans son option `string` : le catalogue est gardé
  pour la vie du processus (`leak_catalog`, une fois par appel du terminal ; le serveur MCP n'en
  construit pas). Seuls `run`, `cli_tree` et `leak_catalog` sont publics dans `t3dd_cli`.
  `cli.color` : erreur en rouge, clés et têtes de colonnes en gras (ECMA-48) ; `auto` colore
  vers un terminal seulement, jamais si `NO_COLOR` est posée.
- **Partage des appels.** Une commande des domaines de l'outil (`TOOL_DOMAINS` et `dev`) va au
  registre de l'outil ; une commande `setting.*` dont chaque nom et chaque début (`name`,
  `names`, `prefix`) sont des réglages `cli.*`, `http.*`, `utcp.*` ou `mcp.*` aussi. Toute autre
  va à l'hôte attaché ; sans hôte, elle répond `host.none`. `command.call` suit le nom qu'il
  appelle. Le catalogue des surfaces est celui de l'hôte, ses commandes des domaines de l'outil
  remplacées par celles de l'outil ; il est refait à chaque nouvelle paire de générations, et
  relu une fois quand un appel nomme une commande qu'il n'a pas, au plus une fois par
  `cli.catalog_retry_ms`. Un catalogue de l'hôte illisible est gardé, avec une marque, et relu
  après ce même délai.
- **Codes `host` (statut 4).** `host.none` (aucun hôte ne répond ; l'aide dit `t3dd launch` et
  `host.list`), `host.unreachable` (l'hôte nommé n'est pas atteint, ou le programme lancé ne
  s'annonce pas), `host.ambiguous` (plusieurs répondent et l'appel n'en nomme aucun :
  `--attach <dossier du projet>`, `--attach <pid>` ou `--attach <fichier>`).
  **Deux projets du même nom** (demande 376) : l'annonce dit aussi le dossier absolu du projet
  (`project_folder`), son nom durable et unique. Le nom commun rend `host.ambiguous` tant que
  les deux répondent : aucun n'est pris pour l'autre. Un fichier d'annonce laissé par un hôte tué est
  listé par `host.list` avec `reachable: false`.
- **Attente d'un travail.** Un appel du registre de l'outil qui lance un travail est répondu
  par la fin du travail. Une réponse `pending` d'un hôte qui porte un travail est suivie par
  `job.wait`, envoyé à l'hôte et rappelé jusqu'à la fin du travail ou un signal d'arrêt. La
  dernière réponse de `job.wait` est la réponse ; un travail fini en échec ou annulé sort en 1 ;
  une attente coupée par un signal répond `link.interrupted` (statut 4), jamais 0. L'attente
  demandée à un hôte est `cli.call_timeout_ms` moins `cli.timeout_margin_ms`, jamais sous
  `TIMEOUT_MARGIN_MS_LEAST` (100 ms). Une commande `persist` est toujours un travail : sans
  cette attente, elle rendrait la main avant d'avoir écrit.
- **Événements, scripts, manuel.** `t3dd events follow --topics …` rappelle `event.read` après
  le dernier numéro lu, avec la même attente ; il écrit les événements lot par lot (une
  écriture, un verrou de sortie par lot). Sans hôte, la source locale du terminal suit les
  sujets lus (`event.subscribe` avant la première lecture, un abonnement refusé est dit sur la
  sortie d'erreur) et le tri d'un événement de ces sujets la réveille : l'événement arrive dès
  qu'il est trié, non au bout de la pause. `t3dd script run <fichier>` remplit le champ `script`
  (table `FILE_FIELDS`) ; un script que l'outil ne lit pas est refusé
  (`command.invalid_arguments`), jamais relayé sans être jugé. `utcp.export_manual` écrit par
  `PersistCtx::replace_file` à un chemin logique `racine:relatif`, la version d'avant gardée.
  `t3dd utcp manual` est un alias sous son domaine (table `ALIASES`, avec `t3dd http on` et
  `t3dd http off`), non un raccourci de premier niveau (`SHORTCUTS`).
- **Pause du terminal.** Il lit le compte des réveils du registre avant l'appel
  (`LocalGate::wakes_seen`), puis les files des sources, puis pause : un réveil venu entre
  l'appel et la pause la finit aussitôt.
- **Question à une personne** (`confirm? [y/N]`). La réponse se lit sur un fil à part
  (`t3dd-cli-answer`) ; un signal d'arrêt abandonne la question (refus) ; Ctrl-D vaut un refus.
  Le conseil d'un appel qui attend une personne est « personne à qui demander » pour le registre
  de l'outil ; pour un hôte, il dit de relancer l'appel depuis un terminal, qui pose la question
  (demande 398). La demande finit avec l'outil : la réponse écrite, en JSON ou en clair, n'a plus son
  jeton (`token`) ni la commande qui l'approuve (`hint_command`). Son conseil (`hint`) est celui de
  l'outil. Son plan reste. Essai : `a_call_no_one_can_confirm_gives_no_dead_token`.
- **Attente de la réponse d'une personne** (demande 384, spec 356). Quand l'hôte montre ses demandes à
  une personne, `t3dd call` attend sa réponse, au plus `confirmation.ttl_ms` : parti avant, il
  emporterait la demande. Il le dit avant l'appel sur la sortie d'erreur, avec la durée la plus
  longue. Sans réponse à temps, il finit avec le statut 3.
- **Lancer un hôte.** `host.launch` est un travail de fond (`phase = background`) : chaque pas
  regarde une fois l'annonce, puis le travail dort (`JobCtx::sleep`) ; `Registry::resume_job` le
  reprend toutes les `cli.launch_look_ms`, jamais sur un fil du planificateur. Un travail
  annulé arrête le programme lancé et rend `Continue`. `grant` : classes d'effet et `admin`,
  séparées par des virgules (`Grants::launch_scopes`, `LAUNCH_SCOPE_SEPARATOR`, `with`, `holds`),
  passées à l'hôte en `--grant` ; chacune doit être accordée sans confirmation à l'appelant
  (`JobCtx::caller_grants`), sinon `command.permission_denied` ; un mot qui n'est pas une
  portée : `command.invalid_arguments`. `t3dd --launch <hôte> … -- <arguments>` lance l'hôte,
  s'y attache, lui donne l'appel, écrit la réponse, puis l'arrête ; `--launch` vaut pour tout
  l'arbre et exclut `--attach`. Sous Unix, le programme lancé mène un groupe à lui
  (`process_group(0)`) : l'hôte qu'un lanceur (`cargo run …`) lance à son tour est dans ce
  groupe, et une annonce dont le processus est de ce groupe (`getpgid`) est celle de l'hôte
  lancé. Un hôte qui ne s'annonce pas à temps, ou dont le client MCP part sans qu'il réponde à
  `engine.stop`, est arrêté avec tout son groupe (`kill_process_group`), puis le lanceur est
  attendu. La fin d'un lanceur se lit sans le ramasser (`waitid` avec `WNOWAIT`) : un hôte
  annoncé juste avant est pris. `t3dd mcp --launch` arrête l'hôte dans le temps que le processus
  attend son serveur : `engine.stop` par une connexion neuve, la fin du lanceur attendue en
  regardant toutes les `cli.launch_look_ms`, puis tout le groupe. Windows : seul le fils est
  arrêté (voir « Promis »).
- **Arrêt.** La façade demande l'arrêt de l'hôte sur ses signaux (`SIGTERM`, et `SIGINT` et
  `SIGHUP` sauf si le lanceur les ignore : `t3dd_engine::stop_signals_listened`). Sous Unix,
  l'outil lit les mêmes (`signal-hook`) : il ferme ses portes, coupe ses appels relayés
  (`RemoteHost::cut`, `t3dd_link::LinkCutter`), arrête l'exécuteur de `t3dd mcp`
  (`shutdown_background`), puis prie l'hôte lancé par `--launch` de s'arrêter par une connexion
  neuve, ou le tue. Sur tous les systèmes, `ToolContext::stop` tient une seule liste d'actions
  d'arrêt que le signal et la fin de la façade déclenchent : un arrêt non entendu
  (`engine.stop`) finit aussi `t3dd serve`. Le processus attend au plus `cli.call_timeout_ms` le
  statut de son serveur, puis rend celui de l'arrêt de la façade. Il ferme les fournisseurs
  (§3.14.1). Le serveur HTTP est retiré de son verrou, puis lâché une fois le verrou rendu : un
  arrêt et un appel qui lit `http.status` ne s'attendent jamais. Sous Windows, la façade lit la
  console par `ctrlc` (un gestionnaire par processus) : l'outil n'y lit rien.
- **HTTP.** `http.enable` fait la porte et démarre le serveur sans tenir le verrou du serveur ;
  il est refusé (`command.unavailable`) une fois l'outil arrêté ; un hôte disparu : la porte se
  fait sans hôte. Le serveur s'annonce une fois tenu par l'outil. La porte tient jusqu'à
  `http.local_sources` sources locales, ouvertes à la demande ; un appel prend une source
  qu'aucun autre ne tient, son verrou tenu le temps que la porte fait l'appel, jamais pendant
  l'attente d'une réponse : un appel lent ne bloque pas les autres. Chaque refus du serveur
  porte une enveloppe d'erreur d'un code stable : `http.unauthorized` (401), `http.forbidden`
  (403), `http.too_many_requests` (429), `http.bad_request` (400), `http.body_timeout` (408),
  `http.body_too_large` (413), `http.route_unknown` (404). `t3dd serve --http --json` écrit
  l'enveloppe en JSON. `http.disable` déclare `undo = none` : sa réponse rend le port d'avant,
  que `http.enable` reprend.
- **Réglages suivis.** `cli.*`, `cli.provider.*`, `http.*`, `utcp.*` et `mcp.*` sont suivis
  (`ServedBy::follow`) : chaque copie publiée remplace celle que lit l'outil à l'appel suivant.
  `http.port` et `http.local_sources` sont lus à chaque `http.enable`. `http.grants` et
  `http.confirm_classes` restent `next_boundary` : un rétrécissement prend effet à l'appel
  suivant, sans `http on` (`LocalSource::set_grants`, les portées de `--grant` posées par-dessus,
  `ServedBy::launch_grants`). `utcp.cli.program`, `utcp.cli.inherited_variables` et les gabarits
  sont vérifiés à l'écriture par la vérification de l'ensemble (`check`) de `UtcpSettings`.
- **`mcp.get_client_config {client?, launch?}`** rend le programme (`utcp.cli.program`), ses
  arguments (`mcp`, puis `--attach <dossier du projet>` quand l'outil sert un hôte, ou `--launch <programme>`
  avec `launch`) et l'entrée `mcpServers` d'un serveur `stdio`. `client` vide : `t3dd`. `args`
  reporte `--project`, `--fact os.user_runtime_dir=…` et `--fact os.user_config_dir=…`, chaque
  dossier rendu absolu.
- **Annulation d'un appel MCP relayé.** Un appel annulé avant son envoi n'est jamais envoyé ;
  envoyé, son travail est annulé par `job.cancel`, relayé comme tout appel. Un appel en vol qui
  n'est pas un travail ne s'annule pas chez l'hôte : le fil n'a pas de message d'annulation.
- **Point « jeu » de `dev.settings_coverage.check`.** Il construit l'outil, puis chaque jeu pour
  le développement (`cargo build --locked --message-format=json`, marque `t3dd-development`),
  lance le jeu sans fenêtre dans un dossier à lui sous le dossier temporaire du système
  (`t3dd-coverage-<processus>-<rang>`), l'appelle par l'outil (`t3dd --attach <processus> call
  setting.coverage.check --json`) toutes les `dev.settings_coverage.game_look_ms` (100 ms, au
  moins 1) jusqu'à une réponse autre que `host.unreachable`, au plus
  `dev.settings_coverage.game_wait_ms` (60 000 ms, au moins 1), puis arrête le jeu et efface son
  dossier quoi qu'il arrive. Il échoue si le jeu finit ou ne répond pas à temps, si une
  déclaration est incomplète, si un champ ou une constante nommée manque, si un dossier de
  lancement reste, ou si le résultat ne nomme aucune constante. `parity_terminal` et
  `parity_terminal_to_catalog` sont jouées par l'étape `command-parity` de `tools/check.sh`.

**Promis, pas encore dans le code** (suivi dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`) :
- `ProgramCommands` publie les états du programme avec son registre ; l'outil y passe
  (`commandes-etats-programme`).
- `host.launch` prend `headless` et le terminal `--headless`, lus par la façade avant
  l'initialisation des systèmes et refusés par un programme qui ne tourne pas sans fenêtre
  (`core-lancement-sans-fenetre`).
- `ServedBy` dit au serveur d'un programme que son hôte s'arrête ; Ctrl-C sous Windows
  (`commandes-arret-serveur`). Un hôte lancé par un lanceur sous Windows, arrêté par un objet de
  travail (`lanceur-windows`).
- `t3dd_link` publie le dossier privé qu'un hôte prend, réglé ou de repli, et dit qu'un chemin de
  socket trop long ne s'annonce pas (`lien-dossier-prive`). Annulation d'un appel en vol qui n'est
  pas un travail, portées et confirmation demandées par le client (`lien-portees-confirmation`).
- Le gabarit `sse` (`http-gabarit-sse`) ; `job.wait` et `event.read` du registre de l'outil par
  HTTP répondent tout de suite (`http-attente-longue`) ; la confirmation par une personne d'une
  commande de l'outil appelée par MCP ou HTTP (`commandes-confirmation-outil`).
- Un réveil minuté d'un travail, qui retire le fil de reprise des travaux de l'outil
  (`commandes-reveil-minute`). Un foyer commun des mots du terminal, à côté de
  `t3dd_command::grammar` (`commandes-mots-du-terminal`). La copie typée de `resolved` rendue par
  `ServedBy` (`facade-copie-typee`).
- Les treize commandes `project.*` branchées sur `t3dd_project`, et la seconde passe
  (`cli.get_completions` dynamique, `http.get_openapi`, `http.export_openapi`,
  `GET /openapi.json`, `t3dd merge-driver`, `project.validate`, `mcp.approve_new_tools`) :
  `commandes-L6-projet`. `parity_absent_modules`, `parity_ui_bindings` et les commandes `dev.*`
  fédérées : `commandes-L7`.
- La jointure des constantes de réglage échoue seulement quand la couverture lit les
  déclarations de tous les ensembles (`core-LT6`) ; jusque-là les constantes non jointes restent
  dans `unverified_setting_constants`, sans échec.

#### 3.12.2 MCP (`t3dd_mcp`, sur `rmcp`)

- **Version visée : `2026-07-28`**, la révision courante de la spécification (sans session,
  sans poignée de main d'initialisation, `server/discover`, en-têtes `Mcp-Method` et
  `Mcp-Name`, listes avec `ttlMs` et `cacheScope`, `subscriptions/listen`, requêtes à
  plusieurs allers-retours). `2025-11-25` reste acceptée pour les clients qui ne l'ont pas
  encore. `rmcp` passe les suites de conformité des deux versions, serveur et client, à 100 %
  (feuille de route du SDK, lue le 2026-11-17, sur 3.10.0) ; la version retenue est **`=3.12.0`**
  (point suivant), et la suite officielle est rejouée sur elle à la fin de `commandes-L4`.
- **`rmcp` épinglé derrière un trait à nous, avec un plan B prêt** (seconde passe, DEC-154,
  T-PIL-4). Correction : l'annonce officielle de la révision `2026-07-28` range le SDK Rust
  hors du premier rang (il prend la révision en bêta), alors que son dépôt dit implémenter la
  révision stable ; le rang actuel n'est pas lu
  (non vérifié). Et `rmcp` publie une version mineure par semaine (3.6.0 le 2026-10-20 …
  **3.11.0 le 2026-11-17**, Apache-2.0, relu sur crates.io le 2026-11-18). D'où : `rmcp` est
  épinglé à une version **exacte** (`=3.12.0`, recopiée par `core-L0` ; montée seulement par un
  correctif de `core-L0` relu) ; aucun de ses types ne traverse notre code : `t3dd_mcp` définit le
  trait **`McpHost`** (lister les outils d'une page, décrire, appeler, notifier, suivre un travail)
  que la porte implémente, et un adaptateur mince le branche sur `rmcp` ; **le plan B**, un serveur
  minimal à nous (JSON-RPC 2.0 sur l'entrée-sortie standard et sur HTTP, les seules méthodes que la
  révision `2026-07-28` exige d'un serveur d'outils), est écrit derrière le même trait et passe la
  même parité. Le test de parité tourne avec les deux (`parity_mcp_schemas` sur `rmcp` et sur le
  plan B) ; la suite de conformité officielle se lance **à la fin du lot** `commandes-L4`, pas
  seulement du chantier. On ne bâtit rien sur Roots, Sampling ni Logging (dépréciés). Le
  contexte de trace de `_meta` (`traceparent`, `tracestate`) est accepté et recopié dans la zone de
  profilage de l'appel (test `trace_context_reaches_profiler_zone`).
- **La qualité de la recherche d'outils se mesure** (seconde passe, T-PIL-6). Le mode `search`
  n'a de sens que si la bonne commande sort : `command.search` classe par un score lexical (BM25)
  sur le nom, `summary`, `details`, les exemples et une table de synonymes en anglais déclarée dans
  le registre. Banc `prep-commandes-recherche` (`commandes-L9`) : 50 intentions écrites en mots
  courants (« move the crate », « raise shadow quality »), sur le catalogue réel de P1 et sur un
  catalogue synthétique de 2 000 commandes ; la bonne commande doit être dans les trois premiers
  dans au moins 95 % des cas, sinon **le classement** est amendé (jamais le mode).
- **Le classement, écrit avant que la mesure le juge** (réponse à la question 4 du banc
  `prep-commandes-recherche`, 2026-11-19). Un essai à blanc du banc (pas une mesure) laisse BM25
  seul, sur un champ, sans racine ni mot écarté, bien sous 48 intentions sur 50 : le défaut ajoute
  donc les quatre moyens ordinaires d'un moteur de recherche lexical, chacun réglable (§9.4) :
  (1) **découpage** : suites de lettres et de chiffres, en minuscules ; un nom de commande donne
  ses segments (`scene.object.set` : `scene`, `object`, `set` ; `save_as` : `save`, `as`) ;
  (2) **racine légère** (`command.search.stemming = plural`) : le pluriel anglais ramené au
  singulier (`entities` → `entity`, `settings` → `setting`). La recherche compare des formes candidates : un mot donne lui-même, puis sans son `s` final (sauf `ss`), sans son `es` final après `s`, `x`, `ch`, `sh`, et `-ies` donne aussi `-y`. Un mot de trois lettres ou moins n'a que lui-même. Deux mots se rejoignent s'ils partagent une forme (`pauses`/`pause`, `aliases`/`alias`, `cameras`/`camera`, `statuses`/`status`, `cases`/`case`). Cela tient parce que les domaines sont au
  singulier (§9.3) et qu'une personne écrit au pluriel ; pas de racinisation complète, qui
  confond des verbes distincts du §9.3 (`reload`, `reread`) ; (3) **mots écartés**
  (`command.search.stop_words`) : une courte liste anglaise (articles, prépositions, pronoms), à
  la requête comme à l'index ; (4) **poids par champ, BM25F** (Robertson, Zaragoza et Taylor,
  « Simple BM25 extension to multiple weighted fields », CIKM 2004,
  https://ir.webis.de/anthology/2004.cikm_conference-2004.6 : les fréquences sont pondérées par
  champ **avant** la saturation, lu le 2026-11-19) : `command.search.field_weights`
  = nom 2, `summary` 1,5, `details` 1, exemples 1 ; `k1` et `b` aux valeurs usuelles, 1,2 et 0,75
  (`command.search.bm25_k1`, `command.search.bm25_b`). La **table de synonymes élargit la
  requête**, pas les commandes : les mots de gauche trouvés dans la requête y ajoutent ceux de
  droite, chacun compté une fois ; changer la table ne refait aucun index. **À trancher par la
  mesure** (point M5, §13) : chacun de ces choix contre son autre option, sur le second jeu
  d'intentions, après `commandes-L9` ; les rangs sont déterministes, donc l'option qui met plus
  d'intentions dans les trois premiers l'emporte, sans seuil (DEC-130), et l'égalité garde le
  défaut. Changer d'option est un changement de valeur.
- Transports : entrée-sortie standard (`t3dd mcp`), HTTP en flux sur la boucle locale
  (`http.enable`, chemin `/mcp`).
- **Exposition** (réglage `mcp.exposure`) : `search` par défaut : trois méta-outils
  (`command.search`, `command.describe`, `command.call`) et une **liste épinglée** courte
  (`session.info`, `command.list`, `event.read`, `job.wait`, et les commandes que le
  projet épingle), soit un appel initial de moins de 8 Kio quel que soit le catalogue ;
  `domains` : les outils natifs des domaines choisis ; `all` : tout le catalogue en outils
  natifs, paginé (`mcp.list_page_size` outils par page), ordre déterministe (le nom),
  `ttlMs` long et `cacheScope: private`. Le serveur ne rend jamais le catalogue entier en
  une réponse.
- Nom d'outil = nom de commande (le point est admis par `2026-07-28`) ; `title` ;
  description = `summary`, `details`, classe d'effet et annulation ; `inputSchema` et
  `outputSchema` du catalogue. `outputSchema` décrit l'enveloppe entière, de sorte que
  `structuredContent` s'y conforme même en échec.
- Résultat : `structuredContent` = l'enveloppe ; un bloc texte qui la recopie en JSON
  (recommandation de compatibilité de la spécification ; réglage `mcp.text_mirror`) ; une
  image typée devient un bloc image. Erreur de commande : `isError: true` avec le code et
  le message ; seuls un outil inconnu et une requête malformée sont des erreurs JSON-RPC
  (`-32602`), comme la spécification le demande.
- Travaux de fond : jeton de progression → `notifications/progress` ; extension
  `io.modelcontextprotocol/tasks` quand le client la déclare, sinon ticket `job` et
  `job.wait`. Annulation MCP → `job.cancel`, ou retrait de la file si la commande n'est
  pas encore appliquée.
- Consignes du serveur : « commencez par `session.info` puis `command.search` ; vérifiez
  l'effet par une lecture ; une commande `destroy` demande une personne ».
- **Pages pré-sérialisées, retenues** (banc `prep-commandes-mcp-liste`,
  `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`). Règle : dans un catalogue de 2 000
  outils, les pages pré-sérialisées sont prises si `rmcp` dépasse, en temps serveur au p99 sur
  l'un des transports, 2 ms pour une page de 100 outils ou 20 ms pour le parcours complet par
  curseur, et si elles font mieux au-delà du bruit. L'outil sert tous ses agents sur un seul
  thread : une page ou un parcours trop longs retiennent les autres. **Mesuré**
  (`bench/resultats/P1/prep-commandes-mcp-liste.json`, commit `4979a19`, 2026-11-18, machine de
  mesure pas au repos ; `rmcp` 3.10.0) : en entrée-sortie standard, le parcours par curseur (21
  pages) prend à `rmcp` **20,01 ms au p99** de temps serveur, au-delà des 20 ms, quand les pages
  pré-sérialisées le servent en 0,41 ms au p99 (`plan_b_pre_serialized_pages: true`) ; une page de
  100 outils prend 0,91 ms au p99 (stdio) et 0,53 ms (HTTP), le parcours en HTTP 10,5 ms, sous
  leurs limites. Le dépassement est mince et la machine était chargée, mais DEC-130 le rend sans
  importance : dans les **quatre** cas lus (page et parcours, deux transports), les pages
  pré-sérialisées sont plus rapides que `rmcp` au-delà du bruit, donc prises quelle que soit la
  taille du gain. **Ce que cela fait** : au gel du catalogue reçu de l'hôte, `t3dd_mcp` construit
  une fois les octets de chaque page de `tools/list` (`mcp.list_page_size` outils, ordre du nom,
  curseur opaque), pour chaque mode d'exposition et chaque jeu de portées servis ; `tools/list`
  rend ces octets sans rien sérialiser, sous `rmcp` (son adaptateur, derrière `McpHost`) comme sous
  le serveur minimal du plan B ci-dessus, qui partagent ce code ; les pages sont refaites à un
  changement de catalogue (rechargement, outil nouveau). Les allocations sont publiées sans
  seuil (`rmcp` : 8 139 allocations pour le parcours de 2 000 outils ; les pages pré-sérialisées :
  62) : le serveur vit dans l'outil, jamais dans la frame.

- Synonymes, mots écartés, racine et poids de la recherche (`command.search.synonyms` compris) sont pris au gel suivant.

- **Mode `search`** : les outils épinglés ne portent pas d'`outputSchema` ; l'appel initial reste sous 8 Kio (test `mcp_search_mode_under_8k`). Un outil trouvé par la recherche porte le sien.
- **Confirmation par saisie** (elicitation) : elle montre le plan et le jeton de confirmation, sans confirmer elle-même. Une personne confirme par `t3dd confirm` ou par l'interface ; MCP n'a jamais la portée `approve` (DEC-210). Un `requestState` renvoyé par le client ne garde que le jeton et le nom de la commande : la réponse vient de l'hôte, qui dit l'état de la confirmation. Un état forgé ne passe jamais tel quel.
- **Appels en parallèle** : tout `tools/call` est servi hors de la boucle de lecture, sans liste de noms (une commande qui enveloppe une attente, comme `command.call` autour de `job.wait`, est couverte). Les appels servis en même temps sont bornés par `mcp.concurrent_calls` (entier, défaut 16, bornes 1 à 256) : un petit groupe de fils à nous dans le plan B (jamais un fil par appel), `spawn_blocking` sous `rmcp`. Au-delà, une attente est servie tout de suite avec une attente nulle, et un autre appel attend sa place. Une attente ne bloque jamais les autres requêtes.
- **Annulation** : `notifications/cancelled` d'un appel qui a lancé un travail envoie `job.cancel`. La connexion suit au plus `mcp.followed_jobs` travaux (entier, défaut 64, bornes 1 à 4 096) ; un de plus oublie le plus ancien suivi, sans l'annuler. Une annulation n'est inscrite qu'une fois par identifiant, et tout est retiré quand l'appel rend. Une annulation qui arrive pendant l'appel de l'hôte annule le travail qu'il a lancé (relue après la fin de l'appel). `job.cancel` est appelé hors du verrou du serveur. Un identifiant repris annule le travail le plus récent qui le porte. Un fil d'appel qui panique rend quand même une réponse d'erreur.
- **Bornes** : `mcp.max_message_bytes` (entier, défaut 64 Mio, bornes 64 Kio à 1 Gio) : une ligne ou un corps plus long est refusé (`-32600`) sans être lu en entier, sur les deux serveurs. La progression rendue est bornée à 1 000. Un `tracestate` trop long est coupé par membres, pas jeté. La taille du tuyau interne et le nombre de lignes de sortie en attente sous `rmcp` sont des constantes nommées, justifiées par le protocole.
- **Transports** : `rmcp` sert l'entrée-sortie standard. HTTP (`/mcp`) est servi par notre serveur (`answer_http`), sans dépendance `http` ni `http-body-util`, et sans verrou tenu pendant une attente. Si la sortie casse, le serveur s'arrête quand l'entrée se ferme (le fil de lecture ne s'interrompt pas sans `unsafe`).
- **Texte non fiable** : le schéma de l'enveloppe marque `error.message` et `error.hint` non fiables quand ils citent des données, comme le bloc texte MCP. Un message d'erreur qui cite un texte venu de données (une ligne de fichier) l'est aussi. Un texte marqué non fiable ne sort pas de sa marque : `«` et `»` du texte sont échappés avant le marquage, par une seule fonction que la saisie et les messages d'erreur appellent. La recherche des champs à marquer descend dans `anyOf` et `oneOf` (une option d'énumération à données est marquée).
- **Contexte de trace** : `CpuZone::attach_text(&self, &str)` attache un court texte à une zone ouverte (`ZONE_TEXT_MAX_BYTES` : 1 024 octets, coupé au dernier bord de caractère). Profileur éteint, la fonction est vide, prouvé par `zero_cost`.

*Promis, pas encore dans le code* : l'extension `io.modelcontextprotocol/tasks`, servie avec le lien de l'hôte. Jusque-là, et pour un client qui ne la connaît pas, le repli est le ticket de travail puis `job.wait`.

- **Parité** : le test `parity_mcp_schemas` (C-8) tourne à l'étape `command-parity` de `tools/check.sh`. Il compare aussi les indications (`annotations`) au champ `hints` du catalogue.
- **Table de synonymes livrée** : elle est le défaut de `command.search.synonyms` (`SHIPPED_SYNONYMS`). Un agent neuf l'écrit d'après le seul catalogue réel, jamais réglée sur un jeu d'intentions. Une paire qui met une mauvaise commande en tête sur une requête de sonde est retirée. Un chantier qui déclare des commandes complète la table dans un lot à lui ; ce lot retire ou redirige une paire qu'une commande nouvelle rend trompeuse. Un test de `xtask` construit l'index réel du noyau et de l'outil, et vérifie que chaque mot de droite y figure. Seules exceptions : les paires de `synonyms_of_the_editor.tsv`, dont le mot de droite manque à cet index. Un test de `t3dd_editor` vérifie que chacune trouve une commande dans le catalogue de l'éditeur.
- **Index** : la table se range une fois, à la construction de l'index, par mot de gauche, ses mots de droite déjà découpés (DEC-080). Un mot de gauche se compare aux seuls mots de la requête et à leurs formes, figés avant l'élargissement : le résultat ne dépend pas de l'ordre des lignes, et une paire ne s'enchaîne pas à une autre. Un mot de gauche se reconnaît sous toutes les formes que la recherche ramène à lui : la table n'écrit que la forme de base. Un mot n'entre dans les termes que si aucune de ses formes n'est déjà portée par un terme présent (« view lists » avec `view → list`, « step steps » ne comptent jamais deux fois les mêmes commandes).
- Les bornes des arguments des commandes de `t3dd_command` sont des constantes nommées et commentées, pas des nombres nus.

- **Texte non fiable, suite** : le bloc texte d'une réponse marque ses textes d'après le schéma de résultat de la commande vraiment appelée (pour `command.call`, celui de `args.name` ; pour `command.run_batch`, celui de chaque étape, dont le résultat est marqué en entier). Toute chaîne que le schéma ne décrit pas (schéma absent, catalogue illisible) est marquée par défaut. Le marquage se fait au fil de la sérialisation, sans copie (DEC-080).
- **Fin de l'entrée** : à la fin de l'entrée d'un client, le serveur ne ferme rien avant d'avoir rendu une réponse, ou reçu une annulation, pour chaque requête déjà lue. Un travail n'est annulé que sur une annulation reçue du client, jamais parce que le serveur s'arrête. Sous `rmcp`, un appel n'entre dans la table des appels en cours que lorsque `rmcp` le remet au serveur, et n'en sort qu'à la fin de son service, annulation de son travail comprise. La fin de l'entrée attend ces appels avant d'arrêter quoi que ce soit. L'adaptateur ne remet à `rmcp` ni notification ni réponse avant sa première requête : il traite lui-même ce qui le concerne (`tools/list`, l'annulation d'une requête qu'il a servie seul) et jette le reste. L'arrêt de `rmcp` n'arrête jamais tout le serveur sans réponse. Le `ping` interne de la fin de l'entrée prend un identifiant qu'aucune requête en cours ne porte.
- **Table des appels en cours** : une seule, dans le serveur, avec leur drapeau d'annulation ; les trois chemins (plan B, `rmcp`, HTTP) s'en servent. `finish` rend le travail suivi : l'annulation porte sur lui seul, et la réponse d'un appel annulé ne se construit pas. Un appel annulé avant d'avoir son fil ou sa place ne part jamais chez l'hôte. Une confirmation en attente se retrouve par son jeton ; la commande qu'elle nomme peut être `call.name` ou la commande qu'enveloppe `command.call`.
- **Places de `mcp.concurrent_calls`** : une seule façon de les attribuer (prise immédiate, attente bloquante, attente asynchrone), partagée par les trois chemins, dans l'ordre d'arrivée ; une place rendue ne réveille qu'un appel qui attend. Sur HTTP, un appel qui n'attend pas attend sa place avant d'appeler l'hôte. Au-delà de la borne, l'appel dont l'attente est mise à zéro part au groupe de fils comme une tâche ordinaire, jamais dans la boucle de lecture. Une attente se reconnaît à la clé `wait_ms` des arguments de la commande et des arguments imbriqués connus (`args` de `command.call`, `steps[].args` de `command.run_batch`), jamais à une clé de même nom dans des données.
- **Bornes de message** : `mcp.max_message_bytes` compte le message sans son saut de ligne, comme le corps HTTP. Sous `rmcp`, la borne effective est la plus petite de `mcp.max_message_bytes` et de la borne de ligne de `rmcp` ; le manuel le dit. L'erreur d'un catalogue illisible reste dite par `tools/list` tant qu'il n'y a pas de catalogue.
- **Exécuteur de l'outil** : il reste `current_thread` (§10) : la garantie de la fin de l'entrée en dépend, et la documentation de `serve_rmcp` le dit. Son nombre de fils de blocage vaut `mcp.concurrent_calls` + 3 (lecture de l'entrée standard, écriture de la sortie standard, un fil pour la lecture du catalogue, les `job.cancel` et les appels dont l'attente est mise à zéro) : `max_blocking_threads(McpSettings::blocking_threads())`. Les tests construisent leur exécuteur avec la même règle.

- **Événements offerts comme ressources** (§3.7.3) : chaque sujet est une ressource `t3dd://events/<sujet>`, listée et lue (une page d'`event.read`). À la révision `2026-07-28`, un client s'y abonne par `subscriptions/listen` (filtre `resourceSubscriptions`) et reçoit `notifications/resources/updated` sur ce flux. À `2025-11-25`, il passe par `resources/subscribe` et `resources/unsubscribe` (une URI ; un second abonnement à la même URI ne change rien). Les deux transports `rmcp` et notre serveur la tiennent ; l'hôte n'a pas de méthode neuve. Test `events_listed_as_resources`, `resource_update_notified_on_both_revisions`.
  - Le premier message d'un `subscriptions/listen` est `notifications/subscriptions/acknowledged`, qui rend le sous-ensemble accepté (une URI inconnue en est omise). Chaque message du flux porte dans `_meta` la clé `io.modelcontextprotocol/subscriptionId`, l'`id` de la requête `listen` rendu tel quel.
  - Le serveur n'envoie que ce qui est demandé : `resources/updated` pour les seules URI de `resourceSubscriptions`, `resources/list_changed` seulement si `resourcesListChanged` est vrai. `notifications/resources/updated` ne porte que l'URI : le client relit par `resources/read`. Plusieurs publications d'un sujet entre deux lectures ne font qu'une notification en attente par abonnement et par sujet.
  - Une ressource inconnue rend `-32602` à `2026-07-28`, `-32002` à `2025-11-25`, jamais un `contents` vide.
  - La forme d'un résultat suit la révision de la requête, sans état de connexion : `resultType`, `ttlMs` et `cacheScope` à `2026-07-28` ; aucun des trois à `2025-11-25`, pour toute réponse, `tools/list` compris. Les listes portent `mcp.list_ttl_ms` ; la lecture d'un sujet porte `mcp.event_read_ttl_ms` (défaut 0 : une page d'événements ne se garde pas en cache).
  - Fin d'un abonnement : le client ferme le flux (HTTP) ou envoie `notifications/cancelled` (stdio) ; le serveur qui ferme répond d'abord au `listen` par un résultat `complete`. Rien n'est gardé d'un abonnement fermé.
  - Bornes, à chaud (au prochain abonnement) : `mcp.open_subscriptions` (défaut 16, 1 à 256 ; ceux de `resources/subscribe` comptent ensemble pour un) et `mcp.subscription_uris` (défaut 64, 1 à 4 096). Au-delà : refus `-32602` avec `data.code = command.limit_exceeded`, le nom du réglage et sa valeur. `mcp.event_watch_ms` (défaut 1 000 ms, 10 à 60 000) est la durée d'une lecture qui surveille avant d'être refaite ; il borne aussi le délai avant qu'un abonnement ouvert pendant une attente soit surveillé, et l'attente de la fin du serveur. Le fil qui surveille appelle l'hôte : `McpSettings::call_threads()` le compte.
  - **Un abonnement du moteur par sujet suivi** : à la première souscription d'un de ses clients à `t3dd://events/<sujet>`, le serveur appelle `event.subscribe` pour ce sujet ; il le rend par `event.unsubscribe` quand plus aucune souscription ne nomme ce sujet, et à sa fin. Il compte dans `event.max_subscriptions` ; cette borne atteinte, la souscription du client est refusée par le refus de `mcp.open_subscriptions` (`-32602`, `data.code = command.limit_exceeded`, le réglage nommé `event.max_subscriptions`). La lecture reste celle d'`event.read` : aucun second chemin. Une lecture seule (`resources/read`) ne prend pas d'abonnement : la ressource d'un sujet que rien ne suit reste vide, et le manuel le dit. Dès qu'un client s'y est abonné, le sujet garde ses événements, sans qu'une personne confirme rien (classe `observe`, DEC-244).
    - **Ouverture.** À `subscriptions/listen` et à `resources/subscribe`, le serveur note la souscription « en ouverture » (ses sujets, sous une clé) et dresse la liste des sujets sans abonnement du moteur. La première lecture (hors de la boucle de lecture et de tout verrou) appelle d'abord `event.subscribe {topics: [<sujet>]}` pour chacun, un abonnement par sujet, puis lit le niveau des sujets : l'anneau est ouvert avant que la souscription prenne son niveau, rien de publié ensuite n'est perdu. À la fin de l'appel, quelle qu'elle soit (ouverte, refusée, annulée, hôte en échec), ce qui a été pris est gardé ou rendu ; un sujet déjà tenu (deux ouvertures concurrentes) rend le second abonnement.
    - **Le compte se relit, il ne se tient pas.** Un sujet garde son abonnement du moteur tant qu'une souscription ouverte, ou une ouverture en route, le nomme. Dès que plus rien ne le nomme (`resources/unsubscribe`, `notifications/cancelled`, ouverture refusée, fin du serveur), il est rendu par `event.unsubscribe`, hors de la boucle : plan B, par un fil de remise à lui (`t3dd-mcp-give`, lancé à la première remise ; un fil qui ne démarre pas laisse la boucle remettre elle-même) ; `rmcp`, par un fil bloquant lancé à l'instant (`spawn_blocking`, avant toute attente de l'appelant, jamais dans une tâche que la fin du service peut arrêter ; à l'annulation d'un flux, avant l'attente de `job.cancel`). Les souscriptions ouvertes sont la vérité, relue quand l'une finit : une souscription rendue deux fois ne rend rien de plus. `McpSettings::call_threads()` compte le fil de remise (`GIVE_THREADS` = 1), `FIXED_BLOCKING_THREADS` = 5 sous `rmcp`. La table des abonnements tenus est rangée par sujet : recherche dichotomique, sans allocation.
    - **Borne du moteur atteinte** : la souscription du client est refusée entière, `-32602`, `data = {code: command.limit_exceeded, setting, limit}` ; les sujets suivants ne sont pas pris et ce que la souscription a pris est rendu. Le moteur nomme `setting` et `most` dans les détails de ses deux refus d'`event.subscribe` (`event.max_subscriptions`, `event.max_source_subscriptions`). Les abonnements du serveur comptent aussi dans `event.max_source_subscriptions` de sa connexion au moteur (16 aux défauts), avec ceux que l'agent prend par l'outil `event.subscribe` : aux défauts, un serveur suit au plus 16 sujets par ses ressources, quand `mcp.subscription_uris` en admet 64.
    - **Refus durable ou passager.** Sont durables `command.unknown_command`, `command.module_absent`, `command.invalid_arguments`, `command.unavailable` (un anneau de taille 0), `command.unsupported_in_mode`, `command.permission_denied`, `command.not_found` (sujet inconnu), sauf si le moteur les dit à reprendre (`retryable`), et une réponse `done` sans numéro : le sujet est suivi sans abonnement du moteur, et le serveur ne le redemande pas (un « refus tenu ») jusqu'à une génération neuve ou jusqu'à ce que plus rien ne le suive. Tout autre refus est passager (`command.busy`, un refus à reprendre, aucune réponse, une panique de l'hôte) : rien n'est tenu, et la prochaine lecture qui surveille le redemande (drapeau `retake`) ; un hôte qui refuserait sans fin coûte au plus un appel par lecture qui surveille, au rythme de `mcp.event_watch_ms`. Une prise réussie remplace un refus tenu ; un refus de borne n'est jamais tenu.
    - **Une génération neuve (rechargement à chaud) est un registre neuf, sans les abonnements de l'ancien** : le serveur oublie ceux de la génération d'avant sans les rendre (le numéro d'un abonnement repart à 1 et pourrait y être celui d'un autre), puis la lecture qui surveille reprend, avant sa lecture, un abonnement pour chaque sujet encore suivi. Chaque abonnement garde la génération du registre qui l'a donné (lue sur l'hôte après `event.subscribe`) ; il n'est rendu que si l'hôte est encore à cette génération. Une borne atteinte à cette reprise ne refuse personne et n'est pas tenue. Une prise d'un registre disparu ne refuse personne, même à une borne. La recherche des sujets à reprendre se fait une fois, quand une cause l'appelle (génération neuve, prise d'un registre disparu, refus passager, ouverture qui finit avec un sujet sans abonnement), jamais à chaque lecture.
    - **Aucun abonnement du moteur ne survit à son serveur.** À la fin de son entrée, le serveur répond `complete` à chaque flux et rend tout ce qu'il tient. Sur une session cassée, le plan B rend tout sur le fil de l'appelant avant de rendre la main ; `rmcp` termine chaque appel d'ouverture et chaque lecture qui surveille sur le fil bloquant qui a appelé l'hôte. Seule une panique de l'hôte au milieu des prises perd ce qu'elles avaient pris : la fin de la connexion au moteur le rend (`end_source`).
    - **Un agent ne rend pas un abonnement que le serveur tient.** L'agent et le serveur partagent la connexion du serveur au moteur. Un `event.unsubscribe` de l'agent (direct ou par `command.call`) qui nomme un numéro tenu par le serveur demande au moteur la fin du numéro 0, qu'il ne donne jamais (il numérote à partir de 1) : le moteur répond `command.not_found`, et la ressource garde son abonnement. Le numéro est comparé dans le registre de la génération de l'hôte au moment de l'appel (`McpHost::generation`). Un `event.read` de l'agent sur un numéro du serveur est sans effet pour les clients du serveur, qui lit par sujets (`event.read {topics, after}`).
    - **Coût** : par souscription, un `event.subscribe` par sujet neuf à l'ouverture, un `event.unsubscribe` au dernier, et à chaque lecture qui surveille la lecture d'un drapeau (`retake`) ; rien de plus par événement publié ; aucune allocation par événement.


*Promis, pas encore dans le code* : sur HTTP, les abonnements sont refusés (`-32601`) : ce transport rend une réponse entière par échange. Un flux viendra avec l'outil `t3dd` (`commandes-L6`). Quand un hôte servira `GateHost` en HTTP, il faudra une source par session MCP : aujourd'hui, les clients HTTP d'un même serveur partageraient sa connexion au moteur et ses abonnements. Il faudra aussi une source à part pour les abonnements du serveur, que l'agent ne peut pas rendre (le pont `t3dd mcp` ouvre une connexion au lien, `GateHost` une source).
- **Mode `search`, méta-outils** : il liste toujours `command.search`, `command.describe` et `command.call`, même quand `mcp.pinned` ne les nomme pas ; ceux qui manquent s'ajoutent une fois chacun. La liste rendue suit l'ordre du catalogue, jamais celui de `mcp.pinned`. En mode `all`, la liste épinglée n'est pas consultée. `with_grants` retire les doublons et tient la longueur déclarée ; un refus de forme nomme le nom fautif. Les codes `-32020` et `-32022` sont `Fixed (standard)` (révision `2026-07-28`).

**Un hôte qui n'est jamais un jeu sert MCP lui-même** sur le transport stdio : le client le lance en sous-processus, écrit ses requêtes sur son entrée, lit ses réponses sur sa sortie, une par ligne. Le journal et les erreurs ne vont jamais sur la sortie. Tout autre hôte (un jeu, l'éditeur, `p1-simulation`) et tout accès HTTP passent par le pont `t3dd mcp` (§3.1). `t3dd_mcp` garde `kind = "tool"` : le contrôle `ToolInGame` du graphe d'un jeu le tient hors de tout jeu.
- **Ce qui est réemployé** : `McpServer` entier, le plan B sur un flux de lignes (`serve_lines`) et le trait `McpHost`. Rien du protocole n'est réécrit.
- **Option `rmcp` de `t3dd_mcp`**, allumée par défaut : elle porte `rmcp`, `tokio`, `serve_rmcp` et l'attente asynchrone d'une place. Sans elle, la crate ne lie que `t3dd_command`, `t3dd_profiling`, `t3dd_settings`, `t3dd_base`, `t3dd_reflect`, `serde` et `serde_json`. L'hôte la prend avec `default-features = false` : `cargo build -p p1-settings-host` ne lie pas `rmcp`, même quand l'outil l'allume.
- **Fils** : dans un hôte, tout fil est un fil dédié déclaré à l'ordonnanceur (rôle `Service`, compté et listé). D'où le trait `ServeThreads` et `serve_lines_on`, auquel `serve_lines` se ramène avec `StdThreads` : un seul code de service. `serve_lines` prend son entrée en propriété (`Box<dyn BufRead + Send>`). Le serveur attend la fin de chaque fil qu'il a lancé avant de rendre ; un fil qui ne part pas rend l'erreur d'entrée-sortie, sans rien servir. Un fil d'appel qui ne démarre pas laisse le serveur jusqu'à la fin de l'entrée : il refuse chaque appel neuf par une erreur JSON-RPC mais traite tout autre message comme en marche normale (annulation, ligne qui n'est pas du JSON, notification). Un travail à annuler dont le fil ne démarre pas passe au fil qui rend les abonnements, ou à la boucle si ce fil ne démarre pas non plus : il n'attend jamais derrière un appel qui attend.
- **Règles de la révision `2026-07-28` pour stdio** : (a) le serveur n'écrit aucune requête sur sa sortie, seulement des réponses et les notifications d'une requête en cours ou d'un abonnement ; une confirmation se demande par un résultat `input_required` (§3.9.2). (b) Après l'annulation d'un appel, plus aucun message pour cet appel. (c) À la fin de l'entrée, le serveur ne prend plus rien, laisse finir les appels en cours (chacun reçoit sa réponse, ou `link.interrupted` quand l'hôte ferme `GateHost`), puis rend. Un hôte qui cesse de servir son registre ferme `GateHost` avant d'attendre le serveur. (d) La relance après un arrêt inattendu ne demande rien au serveur, qui est sans session.
- **`GateHost`**, la porte du registre vue par ce serveur : un appel passe par `Registry::call` avec la source de la connexion (origine `link`, agent, jamais `approve`). La source est tenue sous un verrou pendant le dépôt, jamais pendant l'attente. Un appel répondu tout de suite repart tout de suite. Un appel en file pour une frontière dort dans une place de la table des réponses (`McpSettings::call_threads()` places, faites à la construction) ; le routeur, un fil donné par l'hôte et réveillé par le registre, remet chaque enveloppe à son appel par son invocation. À l'arrêt, le routeur dort. Une enveloppe que personne n'attend (fin d'un travail déjà répondu `pending`) reste au registre et est comptée. `GateHost::close` répond `link.interrupted` à chaque appel qui attend et à chaque appel suivant, jamais un silence ; cette enveloppe porte toujours son champ `invocation`. `GateHost::close` finit aussi la connexion, même si une autre poignée reste : ses abonnements, ses appels qui attendent une personne et ses attentes sont rendus aussitôt, ou par l'appel qui traverse la porte à ce moment, quand il en sort. Le réveil laissé au registre ne tient rien de la porte.
- **Appel annulé dans `GateHost`** : le serveur n'écrit rien pour lui ; sa place est rendue quand son enveloppe arrive, à la frontière suivante de l'hôte, ou à la fermeture ; l'enveloppe est alors lâchée. Une attente tenue, annulée par son client ou par la fin de sa connexion, part aussitôt : son attente quitte la source, sa place et son fil sont rendus.
- **Attente** (`job.wait`, `event.read` avec une durée) : la porte répond `pending` tout de suite, marqué `answer_follows` ; une attente de la source donne la réponse de fin plus tard. L'appel l'attend dans sa place, sans tenir la source. À chaque réveil, et à l'échéance la plus proche des attentes de la source (lue sans son verrou), le routeur sert ces attentes : une attente dont le travail est fini, dont les événements sont venus ou dont le délai est passé rend sa place. Entre deux, le routeur dort. Un seul appel à la fois attend une invocation.
- **Catalogue frais** : une requête qui trouve le catalogue frais ne passe par aucun fil bloquant. La requête prend le tour de lecture, puis regarde la fraîcheur une fois sur le fil du serveur : jamais un catalogue périmé servi, jamais deux lectures pour une. `GateHost::calls_waiting_for_a_place()` rend le nombre d'appels qui attendent une place. Le routeur ne se réveille que pour servir : `t3dd_command` donne à lire, sans verrou de plus, si une source a des attentes ou des confirmations. La lecture réveille elle-même la surveillance des flux : une requête partie pendant la lecture ne prive personne de l'avis de changement.
- **Démarrage du routeur** : son fil démarre retenu, le réveil est posé ensuite, puis le routeur est lâché. Sur l'un ou l'autre échec, rien n'est posé au registre, rien n'est pris à un autre point d'entrée, aucun fil ne reste. Le second regard du routeur se fait sous le verrou de la table que l'appel tient déjà : aucune barrière sur le chemin d'un appel. `GateHost` compte les enveloppes que personne n'attendait, les tours du routeur et ses endormissements ; la commande d'état de l'hôte les rend.

*Promis, pas encore dans le code* : une étape de contrôle qui construit `p1-settings-host` seul (`cargo build -p p1-settings-host`) et refuse son graphe s'il tient `rmcp`, `tokio`, `hyper` ou `clap`, puis construit et teste `t3dd_mcp` sans ses options par défaut. D'ici là, la personne qui livre l'hôte le vérifie à la main.

**Lire et suivre un sujet d'événements par MCP.**
- `event.read` a l'argument `newest` (faux par défaut) : la lecture rend les `limit` événements les plus récents que les sujets gardent, dans l'ordre ; `last` est le numéro du plus récent. Elle n'attend pas et est refusée avec `subscription`. La lecture simple de `t3dd://events/<sujet>` est une lecture `newest` ; `t3dd://events/<sujet>?after=<n>` lit vers l'avant depuis `n`. Le texte de la ressource le dit. `Registry::read_newest(&self, topics, limit) -> EventsRead` la sert, et copie chaque enregistrement une seule fois.
- Un abonnement commence au niveau de ses sujets à son ouverture. La surveillance garde le niveau qu'elle a annoncé : une notification ne part que pour un événement publié après le plus haut de ce qu'elle a annoncé et de ce que le client a lu. Relire l'URI simple d'un anneau plein sans publication ne notifie rien de plus.
- La ligne d'un trou s'écrit `<sujet>: <événements perdus>` (le nom du sujet d'abord, puis `": "`) ; la surveillance la lit pour savoir de quel sujet est le trou. Un trou n'est du neuf que pour une surveillance qui ne l'a pas lu ; il est dit à chaque surveillance qu'il dépasse, sans dépendre d'une autre.
- **Fil de surveillance** (`t3dd-mcp-watch`, donné par `ServeThreads`, lancé au premier abonnement) : après une lecture qui n'a rien apporté, la suivante ne part pas avant que `mcp.event_watch_ms` se soit écoulé ; le fil attend le reste sur son canal (un abonnement neuf, une lecture du client ou la fin du serveur le réveillent). Un agent est prévenu en une période au plus, sans rien envoyer. Après une réponse `pending` de l'hôte, la lecture suivante ne demande pas d'attente ; elle la redemande dès qu'une lecture a apporté des événements. Une lecture nomme tous les sujets surveillés de la connexion. Coût au repos : un appel de l'hôte par période et par connexion qui a un abonnement, rien sans abonnement. La tâche de surveillance ne survit jamais à sa connexion ; toutes les tâches d'une connexion finissent avec elle.
- **Rechargement à chaud** : la numérotation des événements repart. Les abonnements tiennent un compteur d'époque, avancé à chaque génération ; chaque lecture emporte l'époque de sa préparation, et si l'époque a changé à l'arrivée, elle ne déplace aucune surveillance, ne marque aucun sujet disparu, et une ouverture part du début. Un sujet disparu ne fait taire que lui : les autres sujets de la connexion sont relus un par un.
- **Accusé et annonces** : l'accusé d'un flux passe avant toute annonce (une marque par abonnement). À `2026-07-28`, une annonce de liste ne part que sur un flux qui l'a demandée (`toolsListChanged`, `resourcesListChanged` ; `promptsListChanged` est omis, le serveur n'a pas de prompts). À `2025-11-25`, `notifications/tools/list_changed` et `notifications/resources/list_changed` partent sur la connexion. L'annonce des ressources part à chaque génération neuve du catalogue. Un changement de liste que la connexion n'a pas encore appris est gardé jusqu'à la requête ou au flux qui le dit ; une requête refusée pour sa révision ne jette pas l'annonce qu'elle a prise.
- **Méthodes par révision** : `resources/subscribe` d'un sujet inconnu rend `-32002`. `subscriptions/listen` à `2025-11-25`, et `resources/subscribe` ou `resources/unsubscribe` à `2026-07-28`, rendent `-32601` (la révision `2026-07-28` a retiré ces méthodes). `resources/templates/list` rend une liste vide. Les `resources/subscribe` d'une connexion comptent ensemble pour un abonnement.
- Le curseur d'une liste porte le numéro de la liste : une liste refaite pour une autre fraîcheur seule garde ses curseurs. `McpSettings::call_threads()` vaut les fils du groupe (`mcp.concurrent_calls` plus un fil pour ce qui n'a pas de place) plus le fil qui surveille ; sous `rmcp`, quatre tâches fixes (entrée, sortie, catalogue, surveillance). Chacun de ces comptes est une constante nommée. `mcp.exposure` prend effet à la liste suivante.
- Le manuel ne nomme que ce qui existe ; ses défauts et bornes sont ceux des déclarations, comparés par un test.
- **`GateHost`, suite** : l'annulation d'un appel gardé descend jusqu'à `GateHost` (`HostCall::cancelled: Option<&AtomicBool>`, `McpHost::call_cancelled(&self, cancelled: &AtomicBool)` au corps vide par défaut) ; l'appel rend sa place, son fil et sa place d'attente aussitôt, par `CallSource::drop_wait`. Un appel déjà annulé quand il obtient sa place ne passe pas la porte ; l'hôte répond vide. Une connexion qui casse n'annule aucun travail ; la marque « perdu » est par appel et ne touche que les appels que le client n'avait pas déjà annulés. Un appel gardé ne réveille le routeur que s'il avance l'échéance la plus proche (`CallSource::take_nearest_advanced`) ; le routeur prend son drapeau de réveil par un échange. Le compte des appels approuvés est un `u32` pour tout le registre (`Registry::approved_calls_to_take`). La marque `answer_follows` n'est posée que par la porte : le double d'une réponse gardé pour une clé de requête ne la recopie pas. L'échéance la plus proche d'une source se lit du dehors, sans verrou (`NearestWait::time_left`). `CallSource::answers_later(invocation)` dit si une réponse de fin suivra. Dans `GateHost`, un appel gardé dort sur un fil du groupe d'appels, borné par `mcp.concurrent_calls` ; le fil de lecture reste libre.
- **Connexion qui sort sur une erreur** : si la sortie a échoué, la file des réponses est jetée ; si seule l'entrée a échoué, l'écrivain finit la file en lignes entières, puis s'arrête (aucune borne de temps). Le serveur minimal écrit chaque réponse au tour où il la fait ; après l'erreur, chaque appel qui finit pendant la vidange est achevé comme sur le chemin ordinaire, et rien ne reste dans la table des appels.

#### 3.12.3 UTCP (`t3dd_utcp`)

- **Version visée : UTCP 1.1**, dernière version publiée de la spécification (le dépôt
  publie les versions 0.1, 1.0 et 1.1 ; dernier commit du 2026-09-16, qui re-coupe 1.1
  avant 1.2). Le manuel déclare `"utcp_version": "1.1.0"` et `manual_version` vaut
  « <niveau d'API>.0.0 ». La spécification est encore marquée « brouillon » sur son site.
- Le manuel est **généré du catalogue**, par une fonction pure ; aucune crate UTCP tierce
  (`rs-utcp` refusée, DEC-061) ; il se lit par `utcp.get_manual`, s'écrit par
  `utcp.export_manual`, se sert en `GET /utcp` quand HTTP est allumé, avec un secret de session par lecteur
  dans les `headers` de ses modèles HTTP (`006-commandes-securite.md` §3.9.1).
- Chaque outil : `name`, `description`, `inputs`, `outputs` (l'enveloppe), `tags` (domaine,
  classe d'effet, module), `average_response_size` (écrit seulement quand une mesure existe ; champ facultatif), et un
  `tool_call_template` :
  - `http` (quand HTTP est allumé) : `POST http://127.0.0.1:<port>/v1/commands/<nom>`,
    `body_field: "args"`, `dry_run` en paramètre de requête, authentification par
    `api_key` dans l'en-tête `Authorization` lue d'une variable d'environnement ; adresse
    de boucle locale **littérale**, seule forme HTTP en clair que la bibliothèque de
    référence 1.2 accepte ;
  - `cli` (toujours) : `t3dd call <nom> --args UTCP_ARG_args_UTCP_END`. La bibliothèque de
    référence passe la valeur par une variable d'environnement, pas par substitution dans
    le texte du script (lu dans son source le 2026-11-17) ; de notre côté, `--args` n'est
    lu que comme du JSON strict, et rien ne passe par un interpréteur de commandes ;
  - `sse` pour `event.read` en flux.
  Le champ `allowed_communication_protocols` (1.1) nomme exactement les protocoles que le
  manuel emploie.
- **Conformité** : la spécification ne publie pas de schéma JSON du manuel. Ce design
  écrit le nôtre, à partir des pages de la version 1.1 (manuel, outil, gabarits `http`,
  `cli`, `sse`), versionné dans la crate avec la date de lecture ; le test
  `utcp_manual_conforms` valide chaque manuel généré contre lui, vérifie que chaque outil
  a ses deux schémas, que chaque gabarit HTTP vise une adresse de boucle locale littérale,
  et que les noms d'outils sont ceux du catalogue.
- **Le catalogue sort aussi en OpenAPI 3.1** (seconde passe, T-PIL-7). Une fonction pure de `t3dd_command`, `catalog_to_openapi`, écrit
  les routes HTTP de l'outil (`POST /v1/commands/<nom>`), leurs corps et l'enveloppe, depuis le même
  rédacteur de schémas ; `http.get_openapi` la rend, `http.export_openapi {path}` l'écrit, et
  `GET /openapi.json` la sert quand HTTP est allumé. N'importe quel outil HTTP sait ainsi piloter le
  moteur. Test `openapi_covers_catalog` (L1 pour la fonction, L6 pour la route) ; la validité est
  vérifiée par un validateur OpenAPI lancé hors du dépôt, avec les outils de référence ci-dessous.
- **Interopérabilité avec les outils de référence** (DEC-108, question 1 du §13). À chaque
  fin de chantier, avant la porte, un agent lance **hors du dépôt** la suite de conformité
  MCP (TypeScript) et la bibliothèque UTCP de référence (Python, MPL-2.0, jamais liée)
  contre l'outil `t3dd`, sur `p1-simulation` ; le rapport du chantier publie le résultat,
  versions et commandes comprises. Rien de ces outils n'entre dans le dépôt ni dans la CI.

- **Un seul gabarit par outil** : `sse` pour `event.read` si demandé et HTTP allumé ; sinon `http` si demandé et allumé ; sinon `cli` ; sinon refus `command.unavailable`. Le refus dit `http.enable` si HTTP est éteint, et `utcp.templates` si les gabarits demandés ne couvrent pas la commande. Chaque gabarit porte `allowed_communication_protocols` : la page de manuel dit qu'un client qui lit le manuel par HTTP doit aussi les nommer dans sa configuration. Une étiquette n'apparaît qu'une fois par outil. Une commande `deprecated` le dit dans le manuel. Une commande du socle ou de l'outil porte l'étiquette de module `core` sur toutes les surfaces (UTCP comme OpenAPI).
- **Arguments** : sous `cli`, `args` est un texte JSON (`contentMediaType: application/json`, schéma dans `contentSchema`). Sous `http` et `sse`, `args` est un objet ; `dry_run` passe en paramètre de requête `true` ou `false`. Le corps de `POST /v1/commands/<nom>` est les arguments seuls, dans OpenAPI comme dans UTCP (`body_field: args`). L'essai à blanc d'un outil `cli` passe par `command.call` (le manuel le dit).
- **`sse`** utilise la route `POST /v1/commands/event.read` (corps : les arguments), avec `Accept: text/event-stream` et `Content-Type: application/json`. Le jeton HTTP vient de la variable `T3DD_TOKEN`, envoyée en `Authorization: Bearer …`. Le gabarit `http` n'admet que `127.0.0.1` littéral.
- **Gabarit `cli`** : le programme est `t3dd` par défaut (réglage `utcp.cli.program`) ; un autre n'est admis que d'un seul mot simple (lettres, chiffres, `_ . / -`) ou d'un chemin absolu Windows écrit `X:/…` (DEC-148). Il écrit `inherit_env_vars` : la liste par défaut du client, plus `TMPDIR` et `XDG_RUNTIME_DIR` (où l'outil trouve l'hôte, §3.9.1) et, sous Linux, toutes les variables que le moteur lit pour ses dossiers (`XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`) ; un test relie la liste à ces lectures. La liste est le réglage `utcp.cli.inherited_variables`. Le système du client se choisit par `ClientSystem` (défaut : celui de l'hôte, seul usage permis de `cfg!(windows)`).
- **Sous Windows**, le gabarit `cli` est une seule expression PowerShell `& { … }` : elle règle `$OutputEncoding` en UTF-8, puis passe la variable des arguments à `& '<programme>' call <nom> --args -` par l'entrée standard (Windows PowerShell 5.1 ne protège pas les guillemets d'un argument natif ; le client de référence ne capture qu'une commande par ligne). Elle ne touche pas `[Console]::OutputEncoding`. `t3dd call` écrit sa réponse, succès ou échec, sur la sortie standard seule, en JSON tout en ASCII (chaque caractère au-delà en `\uXXXX`), et rien sur la sortie d'erreur quand l'appel réussit. La page de manuel dit qu'un poste en mode PowerShell restreint ou un nom d'alias de PowerShell ne convient pas.
- **Schémas publiés** : une valeur optionnelle bornée garde la borne de son champ sur la valeur intérieure (`history.get`, `step` : un nombre). Un schéma imbriqué ne porte jamais `$schema`. Un tuple s'écrit `prefixItems` avec `minItems` et `maxItems`, jamais `items: false`. Une position bornée par `range(..)` porte ses bornes. Le motif et le genre de l'élément d'une option ou d'une liste sont publiés.

### 3.13 Mode sans fenêtre et capacités de l'hôte

Un hôte se lance en mode `headless` (sans fenêtre, sans GPU), choisi **avant**
l'initialisation des systèmes. Il annonce ses **capacités** (`gpu`, `window`, `editor`,
`audio_device`…) ; une commande dont une capacité requise manque reste au catalogue et
rend `unsupported_in_mode` avec la raison (« sans GPU : pas de capture ; relancez sans
`--headless` »), jamais un silence (EX-5, CL-8). Quand la boucle de frame est en pause et
qu'aucune commande n'arrive, l'hôte dort : zéro CPU (D16). Une commande qui arrive le
réveille et s'applique à une frontière « commandes seules », sans avancer la simulation.
`t3dd script run --launch <hôte> --headless` fait d'un script un traitement par lots avec
un statut de sortie (Q-6).

### 3.14 L'outillage de P0 rejoint le registre, sans que le moteur dépende de lui

Le graphe des crates interdit au moteur de dépendre de `xtask`. Le sens inverse est
permis : `xtask` dépend de `t3dd_command` (couche 1, léger : `serde`, `serde_json`, la
réflexion), déclare ses commandes avec la même macro, dans le domaine `dev`, et devient un
**fournisseur externe** de commandes :

- `cargo xtask catalog` écrit son catalogue (`t3dd.catalog.v1`) ;
- `cargo xtask call <nom> --args '<json>' [--dry-run]` exécute et écrit l'enveloppe (§3.14.1) ;
- l'outil `t3dd` **fédère** ce fournisseur : ses commandes apparaissent dans le terminal
  (`t3dd dev build-time measure --mode cold --trials 5`), dans MCP et dans le manuel
  UTCP, et s'exécutent en processus enfant, en travail de fond, jamais dans un hôte.

| Outil de P0 (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §9) | Commande | Classe |
|---------------------------------|----------|--------|
| `cargo xtask build-time <cold\|incremental\|no-change>` | `dev.build_time.measure` ; résultat `t3dd.build-time.v1` inchangé, rendu dans l'enveloppe | `control` (lance `cargo`, §3.4) |
| `cargo xtask crate-graph` | `dev.crate_graph.check` ; chaque violation garde son identifiant stable | `control` (lance `cargo metadata`, §3.4) |
| `bench/temps-de-build/measure.sh` (portée en Rust, DEC-100) | `dev.build_time.run_series` ; ses trois seuils deviennent des réglages | `persist` (écrit les résultats du banc, par `replace_file`) |
| `tools/check.sh <étape>` | `dev.check.run {steps}` ; enveloppe par étape (le script reste en bash jusqu'à son portage) | `control` (lance `cargo`, §3.4) |
| état de l'instrumentation | `profiling.status` (compilée ou non, profileur connecté, port, version du protocole), déclarée par la façade de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` pour `t3dd_profiling` (couche 0) | `observe` |

La ligne de commande actuelle de `cargo xtask` change : c'est un amendement de
`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, fait par le **lot d'outillage de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`**, seul propriétaire de `xtask/**`
et de `tools/check.sh` ; ce design le lui demande (§13, §14). `xtask` ne prend ni `tokio`,
ni `rmcp`, ni `clap`.

#### 3.14.1 La fédération d'un fournisseur externe (option `federation`)

**Les mots de l'appel** (`t3dd_command::grammar`, `Fixed (structure)`, une seule écriture) : `TOOL_ALIAS` (`xtask`), `CATALOG_ENTRY` (`catalog`), `CALL_ENTRY` (`call`), `ARGS_OPTION` (`--args`), `ARG_OPTION` (`--arg`), `DRY_RUN_OPTION` (`--dry-run`) et `PROGRESS_PAIRS`, les paires « rang compté depuis 1 / nombre » que portent les événements de l'outillage : `step`/`steps`, `trial`/`trials`, `project`/`projects`, `point`/`points`. Un essai de `xtask` garde l'accord entre la table et les événements : tout sujet `dev.*` dont le nom finit par `_done` ou dont la charge compte un rang a sa paire.

**L'essai à blanc de l'outillage** : `cargo xtask call <nom> [--args '<json>' | --arg <argument> <valeur>…] [--dry-run] [--result-text <champ>]`. `--dry-run` est un drapeau, donné une fois (deux fois : statut 2). Il pose `CallRequest::dry_run()` : la porte répond comme dans un hôte (§3.6). Il est refusé avec `--result-text` (statut 2, avant tout appel) : un essai à blanc rend un `Plan`. La classe de chaque entrée du catalogue dit quelles commandes en ont un. `replay_line` ne change pas.

**Lire une enveloppe d'un autre processus** : `WrittenEnvelope::read(&[u8]) -> Option<WrittenEnvelope>` rend `None` pour tout texte qui n'est pas une enveloppe `t3dd.result.v1` (ni objet JSON, ni `format`, ni `status` connu). Elle offre `status`, `dry_run`, `result_text(champ)`, `error_code`, `error_message`, `warnings` et `warnings_dropped`. Elle lit en une passe, sans construire les membres qu'elle ne lit pas. Les clés et les statuts de l'enveloppe sont des constantes privées de `envelope.rs`, lues par l'écrivain et le lecteur. `xtask` ne relit pas ce qu'il écrit : il lit sur l'enveloppe en mémoire `Envelope::error_text() -> Option<String>` (`None` pour un message vide) et `Envelope::result_text(champ)`. `--result-text` n'accepte qu'un champ de genre texte (`x-t3dd-kind` valant `ValueKind::Text.label()`, clé publique `VALUE_KIND_MARK`).

**L'option.** `federation` (`t3dd_command`, éteinte par défaut, marqueur `t3dd-option:t3dd_command:federation` lu par `core::hint::black_box` dans `Registry::declare_provider`). Elle est prise par l'outil `t3dd` (`t3dd_cli`), par l'option `federation` de la façade (`t3dd_engine`) et par la crate du transport (`t3dd_process_transport`). Sans elle n'existent ni `ProviderDecl`, ni `ProviderTransport`, ni `declare_provider`, ni `service_providers`, ni la table des noms et la vue d'aujourd'hui, ni le champ `relayed`, ni `FEDERATION_SET`, ni les deux réglages. Existent toujours : les deux codes neufs, `Registry::command_name`, `Envelope::error_code_text`, `CatalogRef`, `CatalogBytes` et `WrittenEnvelope`. Les deux réglages (§9.4, `CommandProviderSettings`, domaine `command.provider`) ne sont déclarés que sous l'option de la façade ; `CommandSettingsValues` tient toujours `provider_read_bytes_max` et `provider_commands_max` à leurs défauts, car Cargo unifie les options. Un appel d'une commande de l'hôte ne lit rien de plus, option allumée ou non. Preuves : l'exemple qui ne compile pas `the_federation_is_absent_without_its_option` ; l'essai `a_shipped_game_holds_nothing_of_the_federation` (`examples/p1-simulation`, lot `commandes-L8`), avec le même marqueur présent dans le programme `t3dd`.

**La déclaration.** `Registry::declare_provider(ProviderDecl { name, domains, transport: Box<dyn ProviderTransport>, wake: Box<dyn ServiceWaker> }) -> Result<(), CommandError>`. Le fournisseur est éteint (`off`) jusqu'à `command.provider.enable`. Contrôles : `name` est un segment de nom, sinon `command.invalid_arguments` ; un nom déjà déclaré donne `command.id_conflict` ; chaque domaine est un domaine d'outil ou d'outillage (`grammar::is_tool_domain`), sinon `command.invalid_arguments`, et n'est pris ni par l'hôte ni par un autre fournisseur, sinon `command.id_conflict`. Les domaines sont disjoints : aucun préfixe ni renommage, les noms sont ceux du terminal de l'outillage. `Registry::wake_service` est publique : le réveil d'un fournisseur de la façade l'appelle par une référence faible au registre.

**Le transport** (objets de trait, ni générique ni `unsafe`) : `ProviderTransport: Send + Sync { read_catalog(ProviderRead, ProviderReply); call(ProviderCall, ProviderReply); cancel(ProviderCallId); close() }`. Aucune fonction n'attend ni ne rappelle le registre sur le fil qui l'appelle : le verrou de la remise n'est pas réentrant. `ProviderRead { most_bytes }` ; `ProviderCall { id, command, args (JSON tel que donné), dry_run, most_bytes }`. `ProviderReply` offre `call()`, `event(ligne)` et `answer(ProviderOutcome)` ; une réponse lâchée sans `answer` répond `Failed` à sa destruction. `ProviderOutcome` : `Written(Vec<u8>)`, `Busy`, `TimedOut { waited_ms, setting }`, `Failed { error_tail, exit }`, `TooLarge { bytes }`, `Cancelled { started }`.

**L'inscription** (après le gel, une génération du catalogue par changement). À la première déclaration le registre fait :
- **La table des noms fédérés** : `command.provider.commands_max` places écrites une fois, noms internés (`t3dd_collections::intern`), 16 octets par place. Le rang d'un nom ne change jamais ; le `CommandId` fédéré est le nombre des commandes de l'hôte plus ce rang. Un mot atomique par place (`HeldWord`) dit le fournisseur, la classe et le besoin de `admin` du nom.
- **La vue d'aujourd'hui**, immuable, échangée sous `RwLock<Arc<…>>` (pas `arc-swap` : elle est lue seulement pour un nom que l'hôte ne connaît pas et quand le catalogue change, jamais par une image). Le catalogue fusionné se fait une fois par génération, sur le fil du travail ; la partie de l'hôte n'est jamais refaite ; chaque entrée fédérée est encodée une fois, à son inscription (`Federated::parts`).
- **L'empreinte** est celle de la forme sans textes : `summary`, `details` et la documentation (`description`) de chaque champ des schémas sont retirés. Les entrées fédérées suivent celles de l'hôte, dans l'ordre des noms, avec `module: null`.

Règles de l'inscription :
- Une entrée est admise si son nom suit la grammaire, tombe dans un domaine du fournisseur et a une classe connue. Les autres (nom vide, hors domaine, répétées) sont sautées et comptées (`skipped`).
- Le catalogue lu est refusé, sans rien inscrire (tout ou rien), s'il n'est pas un `t3dd.catalog.v1` de niveau `API_LEVEL` (`command.provider_failed`), s'il dépasse `command.provider.read_bytes_max` ou si ses noms neufs dépassent les places libres (`command.limit_exceeded`, le réglage et le total dits).
- Catalogue, commandes et entrées identiques : `unchanged`, ni génération ni événement. Textes seuls changés : une génération et `command.catalog_changed`, l'accord gardé. Sinon la génération monte (`Registry::generation`, atomique), la vue est échangée, `command.catalog_changed {fingerprint}` part et MCP envoie `notifications/tools/list_changed`.
- **L'accord MCP suit l'entrée** : un nom revenu avec la même empreinte sans textes reprend son rang et sa génération d'apparition, sans nouvel accord ; avec une entrée changée il prend la génération de l'inscription et l'accord se redemande (§3.9.4).
- Les points de reprise des travaux de l'hôte comparent l'empreinte du catalogue gelé : un fournisseur allumé ou éteint ne les périme pas.

**Ce que lisent les surfaces.** `Registry::catalog() -> CatalogRef` et `Registry::describe(nom) -> Result<CatalogBytes, CommandError>` (se ramènent à `&Catalog` et `&[u8]` ; coût nul sans l'option) donnent le catalogue d'aujourd'hui : une commande fédérée est dans l'arbre du terminal, dans `tools/list` et dans le manuel UTCP. `Registry::command_name(CommandId)` dit le nom de toute commande ; `confirmation.list` et `command.calls` l'emploient. `len`, `decls`, `decl` et `find` ne parlent que de l'hôte. `command.list` donne les commandes fédérées après celles de l'hôte ; `command.search` les compte comme un seul index avec les règles et les poids de l'index gelé.

**Un appel fédéré, à la porte** (§3.5.1). Étape 1 : le nom est cherché dans l'hôte d'abord, puis, seulement s'il manque et sous l'option, dans la vue d'aujourd'hui ; `command.call {name}` l'atteint aussi. Étapes 2 et 5 : classe et `admin` viennent de l'entrée du catalogue (portées, confirmation, accord d'une personne, comme une commande de l'hôte). Étape 3 : aucun module. Étape 4 : les arguments passent en JSON tels quels ; seule la porte du fournisseur les valide (`invalid_arguments` avec le chemin du champ, relayé) ; des arguments typés (`CallArgs::Value`, `CallArgs::Lent`) sont refusés `invalid_arguments`. Étape 7 : **toute commande fédérée est un travail de fond, quelle que soit sa classe** : une place de travail, `pending` et un `JobId` (ou attente de `wait_ms`), aucune piste ni frontière. Le travail tourne sous une déclaration propre à la crate (`command.provider.call`, une par classe et par `admin`, jamais au catalogue). Dans `command.run_batch`, une commande fédérée est refusée comme toute commande de phase `background`. L'enveloppe vient de la réserve de la source.

**Le travail.** Son premier pas remet l'appel au transport (avec `dry_run`) puis se range ; aucun fil du registre n'attend. L'état partagé se fait à la première déclaration : une case d'issue par place de la table des travaux, un compteur de lignes d'événements par place et une boîte aux lettres bornée à deux fois les places. `ProviderReply::answer` dépose l'issue, pousse la marque de fin et appelle le réveil du fournisseur. `Registry::service_providers` (passe du lot de service, à côté de `service_storage` ; `Registry::global_work` compte la boîte) la prend. Le second pas lit l'issue : `Written` est relayée, `WrittenEnvelope` donnant le statut ; les autres issues finissent le travail `failed` avec leur code, ou `cancelled`. Aucun sondage, aucun réveil par intervalle. La fin de tout travail rend sa case (`Federation::release`, une lecture atomique si la case n'attend pas ce travail) ; une réponse arrivée pour un travail fini est lâchée.

**La progression** (§3.7.1). Le transport passe chaque ligne complète de sortie d'erreur qui est un événement du fournisseur à `ProviderReply::event`. L'étape de `job.progress` est le nombre de ces lignes reçues. Le ratio, en millièmes, est le rang fois mille sur le nombre de la dernière paire de `PROGRESS_PAIRS` vue, borné à mille ; une ligne sans paire ou un nombre nul laisse le ratio d'avant. Plusieurs lignes entre deux passes font un seul `job.progress`. Un appel MCP qui a donné un jeton de progression reçoit `notifications/progress`.

**Le relais.** L'enveloppe finale est celle de l'hôte (invocation, travail, clé de requête, `events_after`, essai à blanc) ; son statut, son `result`, son `error` et ses `warnings` sont ceux du fournisseur, gardés en `serde_json::Value` (`preserve_order`, `float_roundtrip`) dans le champ `relayed` et écrits tels quels. L'enveloppe part par `Registry::send_out` vers la source de l'appelant. Quand l'hôte finit l'appel lui-même (annulation, borne), son erreur passe avant. `Envelope::error_code()` reste celui de l'hôte (`None` pour un code relayé) ; `error_code_text()` dit aussi le code relayé et sert au statut de sortie du terminal. `RawValue` n'est pas pris (option `raw_value` hors du design, DEC-061) ; à rouvrir si un fournisseur écrit ses enveloppes par un autre écrivain. Les textes d'un résultat relayé restent non fiables par leur schéma.

**Les codes d'un transport.** `command.busy` (file pleine, `details.provider`) ; `command.provider_timed_out` (échéance passée, arbre de processus arrêté, `retryable: false`, `details.provider`, `waited_ms`, `setting`) ; `command.provider_failed` (aucune sortie lisible, fil tombé, réponse `pending` du fournisseur, catalogue refusé ; `details.provider`, `exit`, `error_tail` non fiable) ; `command.limit_exceeded` ; `command.cancelled`. Les deux codes neufs sont dans `codes::ALL` et `codes::GENERAL`, sans condition d'option.

**La fermeture par le programme qui s'arrête.** `ProviderTransport::close_and_wait` (écriture par défaut : `close`) arrête chaque appel tenu, puis attend que l'arbre de processus de chacun soit arrêté et récolté ; `ChildTransport` l'écrit. `Registry::close_providers_at_once` marque chaque fournisseur fermé, sous le verrou de sa remise, et lui dit `close` sans rien attendre. `Registry::close_providers` fait de même, puis attend chacun par `close_and_wait` : l'attente dure l'arrêt le plus long, non leur somme. Un fournisseur fermé refuse tout appel (un appel admis finit `cancelled` sans partir) et toute lecture avant le transport (`command.invalid_state`). L'outil `t3dd` appelle `close_providers` juste après `ToolContext::stop`, sur un fil à lui (`t3dd-cli-close`), tant que le registre vit (`ToolContext::registry`, prise faible), et n'attend ce fil que dans ce qui reste de `cli.call_timeout_ms`. Le fil lâche sa prise avant de dire sa fin. Le délai passé, l'outil garde sa propre prise jusqu'à la fin du processus : la fin du registre ne tourne jamais sur ce fil pendant que le processus sort. Si le système refuse le fil, l'outil appelle `close_providers_at_once` sur le sien. Sans cela, un appel fédéré en vol gardait le registre par la porte du serveur HTTP et ses processus survivaient à l'outil.

**L'annulation.** `job.cancel` écrit l'annulation puis appelle `ProviderTransport::cancel`. Un appel pas encore parti finit `cancelled`, `details.written = "none"`, sans partir. Un appel parti voit son arbre arrêté (groupe sous Unix, objet de tâche sous Windows) : `details.written = "unknown"` pour `persist` et `destroy`, l'appelant relit. Une fois l'annulation écrite, le travail reste `cancelled` même si l'enveloppe arrive : `written` dit alors `"all"` (`done`), `"none"` (`unchanged`) ou `"unknown"` (`failed`), et l'enveloppe du fournisseur n'est pas relayée. L'annulation atteint aussi une lecture du catalogue. `command.provider.disable` et l'arrêt de l'hôte appellent `close` ; la destruction du registre ferme chaque transport.

**L'époque d'un fournisseur.** `disable` publie le catalogue sans ses commandes, puis monte l'époque du fournisseur sous le livre ; la porte lit l'époque avant le catalogue. Un appel admis dans une époque passée finit `cancelled`, `written: "none"`, sans partir ; une lecture commencée dans une époque passée n'inscrit rien. Un verrou de remise par fournisseur est tenu de la lecture de l'époque à `transport.call` (ou `read_catalog`, ou `close`), jamais avec le verrou d'une case.

**Les trois commandes** (ensemble `FEDERATION_SET`, que la façade inscrit après `CORE_SET` sous son option et que l'outil `t3dd` ajoute lui-même) :

| Commande | Classe | Effet |
|----------|--------|-------|
| `command.provider.enable {provider}` | `control`, phase `background`, priorité `background`, portée `global` | Le transport relit sa description du lancement et ses réglages, lit le catalogue ; rend `command.provider_inscribed { provider, generation, commands, added, withdrawn, skipped }` (`done` avec une génération neuve, `unchanged` sinon). Rejouée, elle relit (« Réessayer »). Une lecture en vol : `invalid_state`, `details.job`, `hint_command: job.wait` ; fournisseur inconnu : `not_found` (refusés à la porte, puis au premier pas). Une lecture qui échoue garde les commandes inscrites (état `on`, `last_error`). |
| `command.provider.disable {provider}` | `control`, immédiate | Retire ses commandes en une génération (`unchanged` s'il n'en avait pas), arrête transport et appels ; rend `command.provider_withdrawn { provider, generation, withdrawn, calls_stopped }`. Son plan nomme `enable`. |
| `command.provider.list {}` | `observe` | `command.provider_list { providers }`, chaque entrée `{ name, domains, state, generation, commands, calls_in_flight (lecture comprise), last_error, last_error_message (non fiable) }` ; `state` : `off`, `reading`, `on`, `failed`. |

**L'échange du registre** (§3.2). Les fournisseurs ne passent pas à l'autre registre : le programme les déclare de nouveau, avec un transport neuf, et rejoue `command.provider.enable` pour chacun qui était `on`. `after` garde la génération d'apparition et l'empreinte de chaque nom fédéré, donc l'accord. Les `CommandId` fédérés recommencent. Les appels en vol finissent sur l'ancien registre, par son transport, fermé à sa destruction.

**Ce que le transport (`t3dd_process_transport`) tient.** Il lit la sortie d'erreur ligne par ligne au fil de l'appel, par un tube lu par son propre fil, et n'envoie à `event` que les lignes dont le premier mot commence par un domaine de `ProviderDecl::domains` suivi d'un point ; la fin d'un appel ne dépend pas de la fin de ce tube. Les noms de ses fichiers temporaires portent le numéro de l'instance du transport. L'échéance, la file, la fin gardée de la sortie d'erreur et la longueur d'une ligne sont des réglages du programme qui le prend (`editor.dev_tools.*`), jamais de `t3dd_command`. `command.provider.enable` et `.disable` ne touchent aucun fil de l'ordonnanceur : ce qui attend un processus enfant n'est pas un travail du registre.

**Promis, pas encore dans le code.**
- Le relevé des appels et `session.export_script` gardent les appels fédérés avec leurs arguments JSON (comme ceux de l'hôte, ils ne gardent pas les travaux). Lot `commandes-releve-des-travaux` (`record.rs`, `gate.rs`, `scripts.rs`) ; il demande un écrivain de plus au relevé, une date pour un appel qui n'en a pas et une règle de rejeu des travaux.
- Le journal de l'éditeur (`t3dd_editor/src/command.rs`) lit `error_code()` : il dit « fait » pour une enveloppe relayée en échec. Il doit lire le statut ou `error_code_text`, au lot qui allume la fédération dans l'éditeur (L3c). L'éditeur ne prend pas encore l'option : `command.provider_settings` est dans `LEFT_OUT` de `t3dd_editor/src/engine_settings.rs`, et la garde de cette ligne échoue le jour où son manifeste demande `federation`.
- MCP : `notifications/progress` doit prendre l'étape pour `progress` ou garder le plus haut ratio, car le ratio peut baisser quand la dernière paire change.
- Le poids de l'option (estimé : moins d'une seconde de construction incrémentale, moins de 200 Kio) se mesure par `dev.build_time.measure` et par la taille du programme `t3dd`. Le coût d'un appel fédéré de bout en bout se mesure par `bench/editeur-reglages`, scénarios « outillage, premier appel » et « outillage, appel ».

### 3.15 Plusieurs pistes : plusieurs frontières en même temps, un écrivain par donnée

`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§3.4) a une **piste** par monde (jeu, aperçu, éditeur, essai) ; leurs lots
tournent en parallèle, donc deux frontières de commandes peuvent s'exécuter au même
instant sur deux workers. Chaque frontière tient **le monde de sa piste** en exclusif
(`BoundaryInput`) et rien d'autre. Tout ce qu'elle écrit hors du monde a donc un seul
écrivain, ou est propre à la piste, **sans verrou** :

| Donnée | Qui l'écrit | Comment c'est sans verrou |
|--------|-------------|---------------------------|
| file d'entrée datée | les producteurs (point d'entrée, interface, systèmes, script) ; **une file par piste**, consommée par la seule frontière de cette piste | `BoundedQueue` à plusieurs producteurs, un consommateur |
| file de sortie (enveloppes) | toutes les frontières, les nœuds S2, les threads du point d'entrée (commandes immédiates) | `BoundedQueue` à plusieurs producteurs ; un seul consommateur, le point d'entrée (ou l'interface) |
| table d'attente des enveloppes (sortie pleine, §5) | **une par piste**, écrite et relue par sa frontière | propre à la piste |
| fins des travaux qui ne touchent pas le monde | la tâche du travail : son emplacement de la table des travaux, et son numéro dans une file dimensionnée à cette table | une place par travail : la file ne peut pas déborder |
| journal des arguments (§3.8.3) | **un par source** (connexion, interface, script), écrit par le thread qui a lu les arguments | un écrivain par journal |
| demandes en attente (`job.wait`, `event.read`) | le point d'entrée, seul | un écrivain |
| numéro d'invocation | celui qui accepte l'appel : `InvocationId { source, seq }`, où `source` est une connexion du point d'entrée, l'interface, une piste (commandes de ses systèmes) ou un script, et `seq` le compteur de cette source | un compteur par source, un seul propriétaire (`SessionCounter` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : aucun compteur partagé |
| ordre d'application | la frontière de la piste : `(piste, pas, rang)` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7) | propre à la piste |
| table des travaux de fond | **une table par piste**, écrite par sa frontière à la création ; l'état d'un travail est un mot atomique que la tâche fait avancer (en cours → fini ou annulé), son résultat est posé une fois par la tâche ; une table à part, écrite par la tâche du lot de service, pour les commandes globales | un écrivain par emplacement à chaque instant : la frontière, puis la tâche qui le finit ; `job.status` lit l'état sans verrou ; le résultat gardé d'un travail se lit sous un verrou, sur le fil de l'appelant seulement, jamais dans une frame |
| abonnements aux sujets | le point d'entrée (ou l'interface), seul : `event.subscribe` est une commande `immediate` | compteur d'abonnés par sujet, un seul écrivain, lu par une lecture atomique aux sites d'émission |
| anneaux des sujets | le rangeur unique (§3.7.3) | files à plusieurs producteurs devant, un écrivain dans l'anneau |
| relevé des appels (enregistrements fixes) | **un anneau par piste**, écrit par sa frontière ; un anneau global, écrit par le nœud S2 (commandes globales) | l'export fusionne par `(piste, pas, rang)` |
| historique d'annulation d'un document | comme le document (ligne suivante) | possession du monde de la piste d'édition |
| document de scène (texte de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` `35b7bf8`, §3.15, qui fait foi) | le document vit dans le monde de sa **piste d'édition** ; il est écrit par la **frontière de cette piste** (toute commande qui le nomme), ou par le **nœud S4** (projection de scène) **du lot de service de cette même piste** ; **jamais par le nœud S2** des commandes globales, qui dépose une demande que S4 exécute. Une commande atteint la bonne piste par le champ `track` de son enveloppe (par défaut la piste principale) ; sinon `scene.wrong_track`, avec la bonne piste. Les paquets de projection vers les autres mondes entrent comme **suites internes** (§3.7.1) dans la file datée de la piste cible : relevés et rejoués à leur pas | possession du monde de la piste d'édition (un écrivain à chaque instant) |
| registre des réglages | les **nœuds S1 puis S2** du lot de service de la piste principale, l'un après l'autre dans une même passe, sur l'état que le lot prête (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `425f3ad` §3.8, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` `0ccf7b2` §3.10) : seuls à écrire le registre et à résoudre ; les frontières des pistes ne font que lire la version publiée (étape 1c du pas) | un écrivain ; les écritures de réglages sont `scope = global`, jamais envoyées par un système (§4) |
| gestes ouverts, portées de pas | la frontière de la piste | propres à la piste |
| clés de requête gardées, confirmations en attente | le point d'entrée (ou l'interface) | un seul écrivain |
| catalogue, annuaire des modules | personne après le gel | lecture seule |

**Nommer sa piste.** L'enveloppe d'appel porte `track` (facultatif ; nom ou identifiant
lu par `frame.track.list`) ; par défaut, la piste principale. Une commande `scope = track`
vise le monde de cette piste, et ses références d'objets se résolvent dans ce monde. Une
piste inconnue rend `frame.unknown_track`.

**Les commandes globales** (`scope = global` : `module.*`, `setting.*` qui touchent une
source partagée, `engine.*`, `link.*`) sont **acceptées à la frontière de la piste
principale** (elles prennent leur numéro de pas et leur rang dans son ordre total) et
**exécutées dans le lot de service** qui suit (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `425f3ad` §3.8) : un lot possédé,
sur les workers, dont l'entrée contient les mondes des pistes rentrées et les modules
prêtés. Ce lot a six nœuds : **S1** registre des réglages, **S2** commandes globales (qui
créent et retirent aussi les pistes), **S3** modules, **S4** projection de scène, **S5**
vidage des caches, **S6** installation des graphes. Les commandes de réglages s'exécutent à S2,
comme les autres commandes globales, dans l'ordre total de la piste principale ; S1 n'applique que
les entrées qui ne viennent d'aucune commande (faits, cibles rechargées) ; ce qui en découle pour un module ou une scène passe par S3 ou S4. Le
conducteur ne fait que décider de lancer le lot ; il n'exécute aucune commande. La réponse
part après l'exécution. Ainsi aucune frontière ne touche une donnée partagée entre
pistes.

**Ce que le registre prête à une commande globale.**
- **État publié** : `RegistryBuilder::publish(Box<dyn Any + Send + Sync>)` fige un état par type avec le registre (un second du même type est refusé à l'inscription, `command.name_duplicate`). `Registry::published(TypeId)` et `published::<T>(&Registry) -> Option<&T>` le lisent sans verrou ; toute commande l'atteint par `ctx.registry()`. Il ne tient aucune valeur vivante (ce qui change se lit à S2). Pour les réglages : `SettingsCatalog` et `SettingsSearch`. `SearchIndex`, `Hit` et `FIELDS` sont réexportés : `setting.search` classe par le même code que `command.search` (DEC-072).
- **S2 exécute les lectures globales** : une commande `observe` de portée `global` y reçoit ce que le lot prête, en lecture (`ObserveCtx { world: Some(lent) }`). L'essai à blanc d'une commande globale se planifie aussi à S2 : il suit la commande dans la file de la piste principale, garde son rang, et son plan reçoit ce que le lot prête en lecture. L'essai d'une commande `immediate` ou de piste ne change pas.
- `apply_global_writes` reçoit une échéance (fin du budget du lot) et laisse pour la passe suivante ce qui ne tient pas, sans rien perdre. S2 commence toujours au moins un élément par passe, même échéance passée, et compte le reste dans `deferred_by_budget` (appels, poses, départs).
- **Anneau global du relevé** : `GlobalInput` le porte (`SequencedRing<CallRecordEntry>`, `session.calls_capacity` places). Chaque entrée porte le numéro de la passe de S2 (`pass`) : un moteur au repos fait plusieurs passes sans pas, le couple pas et rang n'est pas unique. L'export fusionne l'anneau global avec celui de la piste principale : pas, puis passe, une frontière venant après les passes commencées avant elle, puis rang. Une autre piste laisse de côté les appels globaux et rend leur nombre (`global_calls_left`). `session.list_calls {scope}` lit aussi l'anneau global (`track` par défaut, ou `global` ; `pass` compté à partir de 1, 0 à la frontière d'une piste) ; `track` avec `scope = global` est refusé (`command.invalid_arguments`).
- **Réveil du conducteur** : le registre rend d'un mot « du travail global attend » (file globale, poses en cours, départs retenus). Quand une fin de travail ou une pose entre dans la file globale, ou qu'un départ ou une pose attend de la place, il réveille le conducteur (`ServiceWaker`, vide par défaut) ; le point d'entrée lève le même signal quand il prend une enveloppe. Le registre rend le nombre d'abonnés d'un sujet par son identité (`subscribers(TopicId) -> u32`).
- **Lecture bornée du stockage** : `StorageOp::ReadAtMost { path, max_bytes }` et `StorageCalls::read_at_most(path, max_bytes)` rendent au plus `max_bytes + 1` octets : au-delà, le lecteur sait que le fichier est trop gros sans l'avoir lu en entier. `NativeFiles` lit par `Read::take`, `MemoryStorage` coupe sa copie.
- **Promis, pas encore dans le code : l'empreinte d'un fichier lue par blocs** (`commandes-empreinte-lue`, après `commandes-L1`). `StorageOp::Hash(&StoragePath)` rend `StorageResult::Hash(Option<ContentHash>)` (`None` : pas de fichier, jamais une erreur) ; `StorageCalls::hash(path) -> Result<Option<ContentHash>, StorageError>` rend la même empreinte que `ContentHash::of` sur les octets lus. Le dorsal disque lit par blocs, avec un tampon réutilisé d'au moins 16 Kio (en dessous, BLAKE3 n'emploie pas ses instructions vectorielles les plus larges), chaque bloc donné à `ContentHasher::update` de `t3dd_collections` ; pas de projection en mémoire (`update_mmap`), qu'un autre outil qui tronque le fichier pendant la lecture ferait échouer. `MemoryStorage` hache les octets tenus ; le navigateur (P8b) lit par `File.stream()`. Un dorsal qui ne sait pas mieux lit et hache : la réponse est la même. La scène (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.13) hache ainsi avant d'écrire (`check_unchanged`, `read_shards`) et ne lit un fichier que pour l'assembler. Essais : `storage_hash_equals_the_hash_of_the_bytes` (tailles 0, 1, 16 Kio − 1, 16 Kio, 16 Kio + 1, plusieurs Mio), `storage_hash_of_a_missing_file_is_none`, `storage_hash_reads_by_blocks` (un fichier de 64 Mio haché sans allocation de sa taille).
- **Défauts des schémas** : `schema_of` écrit le `default` de chaque champ qui en a un, dans les schémas d'arguments seulement. Un champ obligatoire n'en porte pas (il est dans `required`). Le `default` d'un champ d'une variante d'énumération autre que celle de départ n'est pas écrit. Le catalogue, MCP, UTCP et OpenAPI montrent ainsi les défauts.

- **Un appel déposé réveille le service** : après le dépôt réussi d'un appel dans la file d'une piste ou dans la file globale, le registre appelle le réveil du service (`ServiceWaker`, posé une fois par `set_service_waker`). Sans cela, un hôte au repos dormirait jusqu'à sa prochaine échéance. Coût : une lecture du réveil posé et un échange atomique par dépôt, sans allocation ni verrou ; sans réveil posé, rien. Celui qui est réveillé décide quoi faire (le conducteur, la boucle d'un hôte sans piste).

- **Commandes globales, état à elles** : `Registry::open_global(&self) -> Option<GlobalCommands>` réserve la table d'attente (capacité `command.inbound_capacity`) et prend sa tranche de la source de session comme une piste. `GlobalCommands::input(&mut self, lent, steps, tick, record, deadline) -> GlobalInput` remplit `waiting` et `ids`. `BoundaryReads::pending_len(&self) -> u32` est publique.
- **La table d'attente ne grandit jamais au-delà de sa réservation** : quand la table est à sa capacité, la passe la vide d'abord vers la sortie, puis ne commence un élément que si la table a de la place. La place se regarde juste avant le dépôt, sans qu'un autre élément joue entre les deux ; une commande préparée la regarde de nouveau juste avant sa préparation, et sans place retourne en tête de sa file, retenue faute de place. La porte répond `busy` quand la file est pleine. Aucune allocation sur un worker du lot de service.
- **Comptes** : un élément retenu faute de place en sortie est compté à part, `deferred_by_room`, à côté de `deferred_by_budget`, dans les mêmes comptes et la même page. Cela vaut pour chaque liste (file, poses, reprises en attente, départs retenus), sous la raison de la première attente de l'élément. Chaque élément est compté une fois, par une marque « déjà comptée » que porte l'enveloppe (`Envelope::counted`), effacée quand elle quitte sa liste. Un départ encore retenu à la fin d'une passe se compte sous la place, sauf si le dernier appel de la passe a laissé la liste par le budget. Un compte qui n'a pas changé n'est pas réécrit. Une reprise coupée par l'échéance est comptée sous le budget. Le marqueur « sans code » du relevé vit une fois (`NO_CODE`).


*Les mondes prêtés d'un passage*, dans le code de `t3dd_command` depuis le lot `commandes-pour-le-monde` ; le prêt par `ServiceLent` est dans le code depuis le lot `frame-mondes-pretes`, la commande depuis le lot `ecs-L8b-valeurs` (`entity.move`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19 : exécutée au nœud S2 du lot de service, les deux mondes prêtés).
- **Déclaration.** `CommandDecl::lends_tracks: &'static [&'static str]`, posé par `lends_tracks("from_track", "to_track")` dans `#[command(…)]` (`crates/t3dd_command_macros/src/attrs.rs` et `set.rs`) : les arguments qui nomment une piste dont l'appel a besoin du monde. Admis seulement sur une commande `scope = global` et `effect = control` (son essai à blanc compris) ; chaque nom est un argument de la commande, du genre d'une piste ; au plus `LENT_TRACKS_MOST` = 2 (fixe, de format : un passage va d'un monde à un autre). L'inscription refuse le reste (`command.declaration_invalid`).
- **Acceptation.** La porte lit ces arguments par la réflexion et vérifie que chacun nomme une piste ouverte (sinon `not_found`, comme `unknown_track`) et que les deux diffèrent (`invalid_arguments`). Rien n'est rangé dans l'enveloppe : le nœud S2 relit les deux arguments quand il sert l'appel, et une piste fermée entre-temps rend `not_found`.
- **Le prêt** passe par la valeur prêtée qui existe déjà, `GlobalInput::lent: &mut dyn WorldAccess` (le `ServiceLent` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), sans champ neuf. `WorldAccess` gagne `fn lent_worlds(&mut self) -> Option<&mut dyn LentWorlds> { None }`, que `ServiceLent` redéfinit. `pub trait LentWorlds { fn has(&self, track: TrackId) -> bool; fn want(&mut self, track: TrackId); fn world(&mut self, track: TrackId) -> Result<&mut dyn WorldAccess, LendRefusal>; fn two(&mut self, a: TrackId, b: TrackId) -> Result<[&mut dyn WorldAccess; 2], LendRefusal>; }` et `pub enum LendRefusal { NotLent, PairRunning }`. `two` rend deux emprunts de deux mondes distincts (le monde de la piste principale, tenu par `ServiceLent`, et un lot prêté, ou deux lots prêtés), jamais deux `&mut` sur un même monde. `ControlCtx::lent_worlds(&mut self, a, b) -> Result<[&mut dyn WorldAccess; 2], LendRefusal>` passe par `self.world`. L'essai à blanc lit par `&self` : `WorldRead::lent_reads(&self) -> Option<&dyn LentReads>`, `pub trait LentReads { fn read(&self, track: TrackId) -> Result<&dyn WorldRead, LendRefusal>; }`, `ObserveCtx::lent_world(&self, track)`. Hors du nœud S2, `NotLent` : la commande dit `command.unavailable` (« ce passage se joue au service de la piste principale »). `PairRunning` est la marque « paire en marche » du monde prêté (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), lue par `ServiceLent` ; la commande la dit par `world.pair_running`.
- **Au nœud S2** (`apply_global_writes`, `boundary.rs`), avant de servir un appel qui déclare `lends_tracks` : si `has` est faux pour l'une de ses pistes, l'appel ne commence pas. Il prend le mécanisme de la tête qui existe déjà : `want` range ses pistes (sans doublon), puis `pass.leave(LEFT_GLOBAL, left + 1)` et `pass.hold_at_head(envelope)` (l'appel tenu en tête, `global_front`) ; la passe s'arrête et la suivante le reprend le premier. Il n'est pas compté appliqué et n'est jamais refusé pour cela. Les appels globaux acceptés après lui restent dans la file, dans leur ordre : l'ordre appliqué (anneau des appels globaux, rejeu) reste l'ordre d'acceptation. (Précisé au lot `frame-mondes-pretes`, plus bas : l'appel attend dans une file à part, et seuls les appels qui partagent un de ses mondes attendent derrière lui.)
- **Coût** : rien pour une commande sans `lends_tracks` ; pour un passage, deux lectures d'argument à l'acceptation et deux au service.
- **Rejeté** : deux moitiés (extraire au nœud 1 d'une piste, appliquer au nœud 1 de l'autre) : les entités ne seraient dans aucun monde entre les deux lots, un refus à l'arrivée demanderait un retour, et le résultat serait coupé en deux appels ; lire l'autre monde par la part de son stockage (une part ne s'écrit pas) ; un champ des pistes prêtées dans l'enveloppe (huit octets de plus sur chaque appel, pour une commande rare).
- **Essais promis** (`crates/t3dd_command/src/tests/lent.rs`, neuf) : `a_move_dry_run_reads_both_lent_worlds`, `lends_tracks_out_of_its_rules_is_refused_at_the_registration`, `a_global_call_checks_its_tracks_at_acceptance`, `a_call_whose_worlds_are_not_lent_waits_and_says_its_tracks`, `global_calls_behind_a_waiting_move_keep_their_order`, `a_track_closed_while_a_move_waits_ends_it_not_found`, `nothing_is_read_when_no_call_lends`.
- **Précisions écrites au lot `commandes-pour-le-monde`** (le texte ci-dessus était muet) :
  - **Le genre d'une piste.** Un argument que nomme `lends_tracks` est un `u32` ou un `Option<u32>` (absent : la piste principale), les formes des numéros de piste des commandes de `t3dd_command`. Un numéro au-delà de 16 bits ne nomme aucune piste : `not_found`. Un nom donné deux fois est refusé à l'inscription.
  - **Un lot qui ne prête aucun autre monde.** Si `WorldAccess::lent_worlds` rend `None` au nœud S2, l'appel est servi sans attendre : son gestionnaire rencontre `LendRefusal::NotLent` et dit `command.unavailable`. Ainsi un hôte sans `ServiceLent` ne garde jamais un passage en tête pour toujours.
  - **La macro.** `#[command(…, lends_tracks("from_track", "to_track"))]` écrit le champ ; elle vérifie à la compilation que chaque nom est un argument. Les autres règles restent celles de l'inscription.
  - **Le compte d'un appel qui attend.** Il suit le mécanisme de la tête tel quel : `global_taken` reprend l'appel, `leave(LEFT_GLOBAL, left + 1)` le laisse, avec ceux qui le suivent, sous la raison de la passe. (Remplacé par la précision suivante.)
- **Précisions écrites au lot `frame-mondes-pretes`** (la précision du 2026-12-21 de `../098-boucle-d-image-mondes-pretes/001-boucle-d-image-mondes-pretes.md` demande que l'attente ne retienne ni l'arrêt ni les appels étrangers) :
  - **Une file d'attente à part.** Un appel dont un monde manque quitte la file globale pour `Registry::lend_waits`, une file bornée à `command.inbound_capacity`, réservée au gel. Il n'est plus tenu en tête. Une file d'attente pleine répond `busy`, comme la file globale.
  - **L'ordre.** Chaque passe regarde d'abord les appels qui attendent, du plus ancien au plus récent, puis la file globale. Un appel prend tous ses mondes à la fois. Il attend aussi quand un appel plus ancien attend l'un de ses mondes : deux appels qui partagent un monde gardent donc leur ordre. Deux appels sans monde commun n'ont pas d'ordre à garder. Un appel qui attend redemande tous ses mondes, même ceux que la passe a déjà : sinon ses deux mondes ne se trouveraient jamais ensemble. L'anneau des appels globaux range chaque appel à son application : le rejeu suit l'ordre appliqué.
  - **Deux refus.** `LentWorlds::may_lend` dit si une piste peut être prêtée. Un appel le lit pour toutes ses pistes avant d'en demander une (`want`). Refusé, il ne demande rien : sinon l'autre piste serait tenue pour un appel fini. Essai : `a_move_never_lent_one_world_asks_for_neither`. L'inscription refuse une commande qui déclare `lends_tracks` et une préparation au nœud S2 : le service des prêts n'appelle aucune préparation.
  - **La fermeture d'une piste.** `world.track.close` agit sur le monde de sa piste : elle garde son ordre derrière un appel qui attend ce monde. La façade garde la demande (`WorldBirths::behind`) tant que `Registry::world_awaited` le dit, puis la donne au lot suivant. Sinon un client qui sort des entités puis ferme la piste les perdrait. Essai : `a_close_goes_behind_a_call_that_waits_for_its_world` (`crates/t3dd_engine/src/run/source.rs`).
  - **La marque.** Chaque piste porte le numéro de la dernière passe où un appel l'attend (`TrackInbound::lend_awaited_at`). Aucune table n'est vidée entre deux passes, et rien n'est alloué.
  - **Le budget.** Regarder un appel qui attend ne prend rien au budget. Un appel prêt que le budget coupe garde sa place et redemande ses mondes ; la passe suivante les a.
  - **Le travail global.** Un appel qui attend n'est pas du travail global : il ne lance aucun lot. Une piste qui se ferme lève `lends_carried` et réveille le service, qui finit l'appel en `not_found`.
  - **Un monde jamais prêté.** `LentWorlds::want` rend `Result<(), LendRefusal>`. Une erreur dit que le monde ne sera jamais prêté : l'appel finit en `unavailable`.
  - **L'arrêt.** Avant de jouer l'arrêt, le nœud S2 finit chaque appel qui attend, avec `command.cancelled`. Un essai à blanc de l'arrêt ne finit rien. La passe d'après la boucle ne prête rien : elle finit en `unavailable` ce qui attend encore.
  - **Sources publiques** : l'exécution par comportements (OOPSLA 2023, <https://dl.acm.org/doi/10.1145/3622852>), où un appel prend toutes ses ressources à la fois et où seul le partage d'une ressource crée un ordre ; les verrous légers rangés avec la donnée (VLDB Journal 2015, <https://doi.org/10.1007/s00778-014-0377-7>), d'où la marque portée par la piste.
  - **Essais** (`crates/t3dd_command/src/tests/lent.rs`) : `a_waiting_move_does_not_hold_back_the_calls_that_need_none_of_its_worlds`, `moves_that_share_a_world_keep_their_order_and_the_others_go_on` (ils remplacent `global_calls_behind_a_waiting_move_keep_their_order`), `a_move_that_shares_no_world_passes_one_that_waits`, `a_move_half_lent_asks_for_both_its_worlds`, `a_stop_during_a_wait_ends_the_move_with_its_error`, `a_dry_run_of_the_stop_leaves_the_move_waiting`, `a_track_that_will_never_be_lent_ends_the_move_with_its_error`, `a_move_ready_that_the_budget_cuts_is_served_at_the_next_pass`, `a_wait_allocates_nothing_from_a_pass_to_the_next`.
