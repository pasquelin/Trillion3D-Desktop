# commandes — 3.12 Les trois surfaces … 3.18 Troisième passe : interface, grands mondes, son, effets, code de jeu, éditeur (DEC-185 à DEC-210)
Index : [commandes.md](../commandes.md)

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
| `t3dd merge-driver %O %A %B %P` (seconde passe, DEC-143) | git l'appelle comme un programme, avec trois chemins de fichiers, et lit son statut de sortie (0 sans conflit, 1 avec) ; il tourne sans hôte, sur une machine où le jeu n'est pas construit. Son travail est celui de `scene.merge` (et, pour un fichier de réglages, de la fusion de `reglages.md` §3.11), par la **même fonction** : l'outil lie `t3dd_scene` sans son option `engine` (`scene.md` §3.19) et `t3dd_settings` ; il choisit d'après la clé `format` du fichier, et laisse à `git merge-file` ce qu'il ne sait pas lire |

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
| 3 | refusé : `permission_denied`, `needs_confirmation`, `unavailable`, `unsupported_in_mode`, `module_off`, `module_absent` |
| 4 | lien : aucun hôte, `link.interrupted`, `timeout` du transport |
| 5 | partiel : lot ou script sans arrêt sur erreur, au moins un appel en échec |

Les statuts 0, 1 et 2 gardent le sens qu'ils avaient dans l'outillage de P0
(`workspace.md` §9).

#### 3.12.2 MCP (`t3dd_mcp`, sur `rmcp`)

- **Version visée : `2026-07-28`**, la révision courante de la spécification (sans session,
  sans poignée de main d'initialisation, `server/discover`, en-têtes `Mcp-Method` et
  `Mcp-Name`, listes avec `ttlMs` et `cacheScope`, `subscriptions/listen`, requêtes à
  plusieurs allers-retours). `2025-11-25` reste acceptée pour les clients qui ne l'ont pas
  encore. `rmcp` passe les suites de conformité des deux versions, serveur et client, à 100 %
  (feuille de route du SDK, lue le 2026-11-17, sur 3.10.0) ; la version retenue est **`=3.11.0`**
  (point suivant), et la suite officielle est rejouée sur elle à la fin de `commandes-L4`.
- **`rmcp` épinglé derrière un trait à nous, avec un plan B prêt** (seconde passe, DEC-154,
  T-PIL-4). Correction : l'annonce officielle de la révision `2026-07-28` range le SDK Rust
  hors du premier rang (il prend la révision en bêta), alors que son dépôt dit implémenter la
  révision stable ; le rang actuel n'est pas lu (`etude-p1-commandes-reglages-scene.md` §2.1,
  non vérifié). Et `rmcp` publie une version mineure par semaine (3.6.0 le 2026-10-20 …
  **3.11.0 le 2026-11-17**, Apache-2.0, relu sur crates.io le 2026-11-18). D'où : `rmcp` est
  épinglé à une version **exacte** (`=3.11.0`, recopiée par `core-L0` ; montée seulement par un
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
  singulier (`entities` → `entity`, `settings` → `setting`), parce que les domaines sont au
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
  `docs/plan/P1-bancs-preparatoires/commandes.md`). Règle : dans un catalogue de 2 000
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

#### 3.12.3 UTCP (`t3dd_utcp`)

- **Version visée : UTCP 1.1**, dernière version publiée de la spécification (le dépôt
  publie les versions 0.1, 1.0 et 1.1 ; dernier commit du 2026-09-16, qui re-coupe 1.1
  avant 1.2). Le manuel déclare `"utcp_version": "1.1.0"` et `manual_version` = le niveau
  d'API du catalogue. La spécification est encore marquée « brouillon » sur son site.
- Le manuel est **généré du catalogue**, par une fonction pure ; aucune crate UTCP tierce
  (`rs-utcp` refusée, DEC-061) ; il se lit par `utcp.get_manual`, s'écrit par
  `utcp.export_manual`, se sert en `GET /utcp` quand HTTP est allumé.
- Chaque outil : `name`, `description`, `inputs`, `outputs` (l'enveloppe), `tags` (domaine,
  classe d'effet, module), `average_response_size` (mesuré par l'hôte de test), et un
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
- **Le catalogue sort aussi en OpenAPI 3.1** (seconde passe, T-PIL-7 ; l'idée du schéma de
  découverte de `bevy_remote`). Une fonction pure de `t3dd_command`, `catalog_to_openapi`, écrit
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
- `cargo xtask call <nom> --args '<json>'` exécute et écrit l'enveloppe ;
- l'outil `t3dd` **fédère** ce fournisseur : ses commandes apparaissent dans le terminal
  (`t3dd dev build-time measure --mode cold --trials 5`), dans MCP et dans le manuel
  UTCP, et s'exécutent en processus enfant, en travail de fond, jamais dans un hôte.

| Outil de P0 (`workspace.md` §9) | Commande | Classe |
|---------------------------------|----------|--------|
| `cargo xtask build-time <cold\|incremental\|no-change>` | `dev.build_time.measure` ; résultat `t3dd.build-time.v1` inchangé, rendu dans l'enveloppe | `control` (lance `cargo`, §3.4) |
| `cargo xtask crate-graph` | `dev.crate_graph.check` ; chaque violation garde son identifiant stable | `control` (lance `cargo metadata`, §3.4) |
| `bench/temps-de-build/measure.sh` (portée en Rust, DEC-100) | `dev.build_time.run_series` ; ses trois seuils deviennent des réglages | `persist` (écrit les résultats du banc, par `replace_file`) |
| `tools/check.sh <étape>` | `dev.check.run {steps}` ; enveloppe par étape (le script reste en bash jusqu'à son portage) | `control` (lance `cargo`, §3.4) |
| état de l'instrumentation | `profiling.status` (compilée ou non, profileur connecté, port, version du protocole), déclarée par la façade de `core.md` pour `t3dd_profiling` (couche 0) | `observe` |

La ligne de commande actuelle de `cargo xtask` change : c'est un amendement de
`workspace.md`, fait par le **lot d'outillage de `core.md`**, seul propriétaire de `xtask/**`
et de `tools/check.sh` ; ce design le lui demande (§13, §14). `xtask` ne prend ni `tokio`,
ni `rmcp`, ni `clap`.

### 3.15 Plusieurs pistes : plusieurs frontières en même temps, un écrivain par donnée

`frame.md` (§3.4) a une **piste** par monde (jeu, aperçu, éditeur, essai) ; leurs lots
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
| numéro d'invocation | celui qui accepte l'appel : `InvocationId { source, seq }`, où `source` est une connexion du point d'entrée, l'interface, une piste (commandes de ses systèmes) ou un script, et `seq` le compteur de cette source | un compteur par source, un seul propriétaire (`SessionCounter` de `core.md`) : aucun compteur partagé |
| ordre d'application | la frontière de la piste : `(piste, pas, rang)` (`frame.md` §3.7) | propre à la piste |
| table des travaux de fond | **une table par piste**, écrite par sa frontière à la création ; l'état d'un travail est un mot atomique que la tâche fait avancer (en cours → fini ou annulé), son résultat est posé une fois par la tâche ; une table à part, écrite par la tâche du lot de service, pour les commandes globales | un écrivain par emplacement à chaque instant : la frontière, puis la tâche qui le finit ; `job.status` lit sans verrou |
| abonnements aux sujets | le point d'entrée (ou l'interface), seul : `event.subscribe` est une commande `immediate` | compteur d'abonnés par sujet, un seul écrivain, lu par une lecture atomique aux sites d'émission |
| anneaux des sujets | le rangeur unique (§3.7.3) | files à plusieurs producteurs devant, un écrivain dans l'anneau |
| relevé des appels (enregistrements fixes) | **un anneau par piste**, écrit par sa frontière ; un anneau global, écrit par le nœud S2 (commandes globales) | l'export fusionne par `(piste, pas, rang)` |
| historique d'annulation d'un document | comme le document (ligne suivante) | possession du monde de la piste d'édition |
| document de scène (texte de `scene.md` `35b7bf8`, §3.15, qui fait foi) | le document vit dans le monde de sa **piste d'édition** ; il est écrit par la **frontière de cette piste** (toute commande qui le nomme), ou par le **nœud S4** (projection de scène) **du lot de service de cette même piste** ; **jamais par le nœud S2** des commandes globales, qui dépose une demande que S4 exécute. Une commande atteint la bonne piste par le champ `track` de son enveloppe (par défaut la piste principale) ; sinon `scene.wrong_track`, avec la bonne piste. Les paquets de projection vers les autres mondes entrent comme **suites internes** (§3.7.1) dans la file datée de la piste cible : relevés et rejoués à leur pas | possession du monde de la piste d'édition (un écrivain à chaque instant) |
| registre des réglages | le **nœud S1** (registre des réglages) du lot de service de la piste principale (`frame.md` `425f3ad` §3.8, `reglages.md` `0ccf7b2` §3.10) : seul à écrire le registre et à résoudre ; les frontières des pistes ne font que lire la version publiée (étape 1c du pas) | un écrivain ; les écritures de réglages sont `scope = global`, jamais envoyées par un système (§4) |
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
**exécutées dans le lot de service** qui suit (`frame.md` `425f3ad` §3.8) : un lot possédé,
sur les workers, dont l'entrée contient les mondes des pistes rentrées et les modules
prêtés. Ce lot a six nœuds : **S1** registre des réglages, **S2** commandes globales (qui
créent et retirent aussi les pistes), **S3** modules, **S4** projection de scène, **S5**
vidage des caches, **S6** installation des graphes. Les écritures de réglages déposent une
entrée qu'exécute S1, seul écrivain du registre ; les autres commandes globales sont
exécutées par S2 ; ce qui en découle pour un module ou une scène passe par S3 ou S4. Le
conducteur ne fait que décider de lancer le lot ; il n'exécute aucune commande. La réponse
part après l'exécution. Ainsi aucune frontière ne touche une donnée partagée entre
pistes.

### 3.16 Les commandes de jeu : une estampille, une porte, toutes les origines (DEC-136)

**Ce que le mainteneur a décidé.** Tout est multijoueur par défaut : une partie solo est une
partie en réseau dont le réseau est éteint, avec un monde qui fait foi (DEC-136). Il l'a
précisé le 2026-11-18 : « qui peut le plus peut le moins » — tout est pensé pour le
multijoueur dès P1, et un jeu solo peut retirer les modules du réseau et du serveur
(DEC-101) sans rien payer pour eux. Pour ce registre, cela veut dire une chose : **toute
action de jeu est une commande** (DEC-132, déjà) **et elle porte, dès P1, ce qu'il faudra au
réseau** — pour qui, pour quel pas, dans quel ordre, d'où. En solo, c'est le même chemin et
le même code ; seule l'origine change.

**Ce que porte une commande de jeu** (`play = input`, §3.3). L'estampille (`PlayStamp`) :

| Champ | Sens | Qui le pose | En solo |
|-------|------|-------------|---------|
| `player` | le joueur pour qui l'action est faite (`PlayerId`, 32 bits, `t3dd_base`, `core.md` §3.12 ; un numéro de joueur n'est jamais réutilisé dans un monde) | **la porte**, d'après la liaison de la source (ci-dessous) ; **jamais l'appelant** : ni le fil `t3dd.link.v1` ni l'appel interne n'ont de champ « joueur ». Un argument peut nommer un autre joueur comme **cible** (donner un objet au joueur 3) ; l'auteur de l'action reste celui de l'estampille | le joueur local 0 |
| `source` | d'où vient la suite des numéros : la source de l'appel (`InvocationId::source`, §3.15 : une connexion, l'interface), la connexion pour une origine `network`, et pour un rejeu une source **dérivée** `(rejeu, source relevée)` (ci-dessous). **Une copie appariée garde la source d'origine** : le couple `(source, seq)` est le même de bout en bout | la porte | la source de l'appel |
| `seq` | numéro de l'action **dans sa source**, croissant, toujours présent : avec `source`, il rend chaque action unique, donc l'ordre total et le doublon sûr | à l'**acceptation**, par le thread qui possède la source (un compteur par source, un seul écrivain) pour une source locale ou `link` ; l'émetteur pour une source qui peut renvoyer (un client distant, P9 ; une ligne de script, qui porte le numéro relevé) ; pour un système, son rang dans l'ordre de la clé d'`ecs.md`. Une copie appariée le garde tel quel | posé à l'acceptation |
| `target_tick` (seconde passe : `target`, une date sur le pas, le temps d'une séquence, un échantillon audio ou un code temporel ; « Dater sur une autre base », plus bas ; la forme `Tick` garde ce sens) | le pas que l'action vise | l'émetteur s'il le donne (un client qui prédit ou qui retarde ses entrées, P9 ; une ligne de script) ; sinon le premier pas que la piste n'a pas commencé | le pas suivant |
| `origin` | `local` (interface, appel interne), `link` (outil `t3dd`, agent), `script` (rejeu), `system` (envoyée par un système), `pair_copy` (copie d'une piste appariée du même processus, option `paired-tracks`, `frame.md` §3.15), `network` (**réservée** à P9 : aucune source ne la produit en P1). Un joueur factice de P9b arrive par `network` ou par `link` : il n'a pas d'origine à lui | la porte, d'après le transport | `local`, `link` ou `script` |
| `sub_step` | fraction du pas, sur 16 bits, pour ordonner deux actions d'un même pas à l'instant près (une option que relève l'étude, `docs/references/etude-multijoueur.md`) | **réservé** : 0 en P1 ; P9 dira s'il le remplit | 0 |

**Chaque contrôle a une place, et une seule** (§3.5.1) :

| Où | Quoi | Sur quel thread |
|----|------|-----------------|
| porte, étape 2 (portée) | une origine `network` n'est admise que pour une commande `input` : toute autre rend `command.not_from_remote` (ce qu'une origine distante pourra lire est à P9, qui le filtre par pertinence) | celui qui lit l'appel, hors de la frame |
| porte, fin de l'étape 4 (après la validation des arguments) | l'estampille : `player` lu dans la table des liaisons, `source`, `seq` (le compteur de la source, s'il ne vient pas de l'émetteur), `origin`, `target_tick` par défaut ; rien d'autre | idem |
| nœud 1 du pas, étape (a′) (`frame.md` §3.7, §3.15), après les commandes des systèmes et avant celles des surfaces, **hors du budget** de la frontière (différer une action de jeu selon l'heure ferait dépendre la partie de l'heure, comme pour les commandes des systèmes, §5) | dans l'ordre `(target_tick, player, source, seq)`, **total** (le couple `(source, seq)` est unique) et qui ne dépend que des estampilles, donc le même dans le monde qui fait foi et dans ses copies : joueur connu (`play.unknown_player`), doublon pour une origine qui peut renvoyer — `network`, `script` — (`unchanged`, avertissement `play.duplicate`), quota du joueur pour ce pas (`play.rate_limited`, compté) ; puis l'exécution | le worker du nœud 1, monde en exclusif |

Une action dont le `target_tick` est futur n'entre pas dans le pas : elle attend dans la **table
des actions datées** de la piste, réservée à la création de la piste
(`command.play.pending_capacity`), au plus `command.play.max_lead_ms` en avance
(`play.too_early` au-delà) ; table pleine, `play.too_many_pending` (`retryable`). Une action
dont le pas est passé suit `command.play.late_policy` (en P1 : appliquée au pas courant,
`late_by` dans l'enveloppe).

**Ce que coûte le nœud 1, borné.** Au plus `command.play.max_per_tick` actions par joueur et par
pas, et au plus `command.play.max_players` joueurs par monde : le travail de l'étape (a′) est
borné par leur produit, quel que soit ce que les sources envoient (au-delà, refus comptés). Les
actions d'un pas sont rangées dans un tampon du monde de la piste, à capacité gardée
(`FrameBuffer`, réservé pour ce produit à la création de la piste), puis triées **sur place**
par la clé de l'ordre (`sort_unstable_by_key`, qui n'alloue pas ; la clé étant unique, un tri
instable donne le même ordre qu'un tri stable) : test `play_order_allocates_nothing`. Les bornes
du nœud 1 (`command.play.*`, de portée `track`) sont celles **de sa piste** : le nœud 1 de
`frame.md` les lit dans la version de réglages appliquée au monde, comme le budget de la
frontière, et les passe dans `BoundaryInput::play_limits` (`frame-L3`) ; `Registry::apply_settings`
ne porte que les réglages globaux (test `play_limits_follow_track_settings`, deux pistes à quotas
différents).

**La fenêtre des doublons**, pour les seules origines qui peuvent renvoyer : un mot de 64 bits par
couple (joueur, source), dans une table de `command.play.seq_sources_per_player` places par
joueur. Un numéro déjà vu, ou plus ancien que la fenêtre, est un doublon : refusé, compté à part
quand il est plus ancien (`stale` dans `play.player.list`) ; P9 ne renvoie qu'à l'intérieur de la
fenêtre. **Une place se libère quand sa source finit** — une connexion fermée, un rejeu terminé :
le propriétaire de la source dépose une marque de fin dans la file de la piste, et le nœud 1 rend
la place au pas où il la lit. Une place de plus que la table n'en a, sources vivantes toutes,
rend `play.too_many_sources`.

**Les joueurs, et qui écrit quoi, sans verrou.**

| Donnée | Un seul écrivain | Ce qu'il en fait |
|--------|------------------|------------------|
| la table des joueurs d'un monde (`PlayerTable`, dans la ressource `PlayersResource` du monde, `ecs.md` §3.17) | le **nœud 1** de la piste (commandes `play.player.add`, `play.player.remove`, et l'étape (a′)) | ajoute un joueur (le numéro suivant, jamais réutilisé dans ce monde, donc le même au rejeu), en retire un, tient fenêtres et compteurs ; publie la liste des joueurs dans un `SequencedRing` (`core.md`) à chaque changement |
| la table des liaisons (source, piste) → joueur | le **thread qui possède la source** (point d'entrée, interface, lecteur de script), par `play.binding.set` | pose la liaison ; il lit la liste publiée pour refuser tout de suite un joueur inconnu ou retiré (elle peut dater d'un pas : c'est un premier tri, pas la vérité) |

Les liaisons ne sont pas dans le monde : l'autorité d'une paire ne les lit pas, elle prend le
joueur de l'estampille copiée. Ce qui change les joueurs d'un monde apparié (`play.player.add`,
`play.player.remove`) s'applique **au même pas dans tous les mondes de la paire** (`frame.md`
§3.15). Un joueur retiré ne touche pas aux liaisons (elles ont un autre écrivain) : une liaison
vers lui devient inerte, et chaque action qu'elle porte est refusée au nœud 1 (`play.unknown_player`) ;
`play.binding.get` le dit (« joueur retiré »). Par défaut, chaque source est liée au joueur
local 0 de la piste visée. **Qui crée le joueur 0** : le nœud S2 qui fait naître un monde où
l'on joue sur cette machine (rôles `solo`, `host`, `local_pair`, `core.md` §3.12) l'insère dans
sa table avant le pas 0 ; un monde du rôle `server` naît sans joueur.

**Une porte, toutes les origines.** Une action venue d'une autre machine (`network`, P9) passe
par `Registry::call` et **toutes** ses étapes : ses octets sont lus et validés comme ceux d'une
source non sûre, ses droits et ses quotas contrôlés, comme pour un agent par `link` ; il n'y a
pas de seconde entrée pour le réseau (D12). La **copie appariée** (option `paired-tracks`,
`frame.md` §3.15) est autre chose : un **raccourci à l'intérieur du processus**, jamais une
porte d'entrée. Le nœud 1 du miroir **réserve** d'abord une place dans la **file appariée** de
son autorité (`PairQueue` : une voie `SpscRing` de `core.md` par commande `input`, un seul
producteur — le nœud 1 du miroir — et un seul consommateur — le nœud 1 de l'autorité —, plus un
anneau de l'ordre, capacités `command.play.pair_queue_capacity`) ; s'il n'y en a pas, l'action
est refusée **avant** d'être appliquée (`play.pair_queue_full`, `retryable`, comptée) : elle
n'est appliquée nulle part, et les deux mondes restent égaux. Sinon il l'applique, puis écrit
dans la place ses arguments, déjà validés dans ce processus par ce binaire, et **son estampille
entière, sans rien y changer** (même `player`, même `source`, même `seq`, même `target_tick` ;
seule l'origine devient `pair_copy`) ; rien n'y est désérialisé ni revalidé, puisque rien n'a
quitté le processus. L'autorité refait les contrôles de l'étape (a′) (joueur, quota, retard) et
applique dans le même ordre `(target_tick, player, source, seq)`. Le miroir ne réserve
qu'après ses propres contrôles de l'étape (a′) (joueur, quota, retard) ; si le gestionnaire échoue
ensuite (une commande s'applique entière ou pas du tout, l'enveloppe dit `failed`), la place est
**rendue** : `PairQueue::cancel`, au même nœud, avant la place suivante ; une place n'est jamais
écrite à moitié (test `pair_slot_returned_on_failure`). Ainsi : un joueur nourri à la fois par
un script et par l'interface arrive à l'autorité sous ses deux sources, sans numéro qui se heurte
(test `script_and_ui_same_player_in_pair`). Seules les commandes `input` ont une voie (les voies
sont bâties à l'inscription, à partir des déclarations `play = input`) ; `PairQueue::push`
cherche la voie de la commande et refuse une commande qui n'en a pas (`play.not_an_input`, test
`pair_queue_refuses_non_input`). Le trait `PlayInput` ne peut pas être scellé : la macro écrit
son implémentation dans la crate du jeu ; c'est donc la table des voies, tirée des déclarations,
qui garde le raccourci. Aucune donnée venue de l'extérieur du processus n'emprunte ce
raccourci.

**Les commandes des systèmes.** Une commande `input` envoyée par un système
(`DeferredWriter::send`, `ecs.md` §3.8) porte le joueur réservé `PlayerId::WORLD`, l'origine
`system`, la source réservée `SourceId::SYSTEM`, pour `seq` son rang dans l'ordre de la clé, le
pas k+1 (celui où elle s'applique) ; elle n'est pas soumise au quota, et son ordre
reste celui de la clé d'`ecs.md`. Elle n'est **ni copiée vers l'autorité, ni gardée dans le
journal des actions** (`PlayLog`) : chaque monde la recalcule, puisque ses systèmes la renvoient ;
dans une resimulation, elle revient par l'étape (a) du nœud 1, que la rafale rejoue
(`frame.md` §3.15).

**Le relevé et les scripts.** L'enregistrement fixe du relevé (§3.8.3) garde l'estampille entière
d'une commande `input`, `source` et `seq` compris ; une ligne de `t3dd.script.v1` porte `player`,
`source`, `seq` et `target_tick` ; `script.run` les **réimpose** (origine `script`) : c'est la
porte qui rejoue ce qu'elle a posé, pas un appelant qui choisit un joueur. La source d'une ligne
rejouée est **dérivée** : `(rejeu, source relevée)`, où le rejeu est un identifiant tiré de la
source d'identifiants de la session (`IdSource`, donc le même au rejeu) ; un relevé à plusieurs
sources garde ainsi ses sources distinctes et leur ordre relatif, et deux rejeux du même script
ne se prennent jamais pour des doublons l'un de l'autre. Un script peut ainsi jouer une partie à
plusieurs joueurs, en solo, et la rejouer à l'identique, dans un monde seul comme dans une paire.

**Défaire une action prédite n'est pas `history.undo`.** `history.undo` défait une édition de
document (§3.8.2). Une action prédite chez un client, puis corrigée par le monde qui fait foi,
est défaite par le **retour en arrière du monde** (`ecs.md` §3.17) suivi d'une resimulation qui
rejoue les actions gardées (`frame.md` §3.15). Les deux mécanismes ne se mêlent pas : une
commande `input` est `undo = none`.

**Le gestionnaire** d'une commande `input` reçoit un `PlayCtx` : le monde de la piste (comme
`ControlCtx`) et l'estampille, en lecture. Il ne reçoit ni l'horloge réelle, ni la source
d'identifiants de la session, ni la surface : ce qu'il fait ne dépend que du monde, des
arguments et de l'estampille, donc il se rejoue et se resimule tel quel.

**Un serveur reste pilotable.** Le module `link` nomme l'hôte `server` (§3.2) : un serveur dédié
se pilote par commande, sans fenêtre (PIL-5). Son exploitation à distance (une console en ligne,
des droits d'exploitation) reste à P9b et au module `console` (DEC-144).

**Ce que le solo paie, et rien de plus.** Dans un jeu sans module réseau ni serveur, une
commande de jeu fait le chemin d'aujourd'hui (porte, file de la piste, nœud 1), plus
l'estampille : six champs écrits à l'acceptation (dont un compteur par source), **48 octets** depuis la
seconde passe (`player` 4, `seq` 4, `source` 8, `target` 24 sous sa forme rangée `StampTarget` ci-dessous,
`origin` 1, `sub_step` 2, le reste en remplissage pour un alignement de 8 ; 32 octets avant, quand
`target_tick` valait 8), puis, au nœud 1, une comparaison de l'étiquette de la date (la forme `Tick`
dans un jeu solo), une comparaison de pas, un compteur de quota, une place dans le tampon trié. Les
dates sur une autre base (séquence, échantillon, code temporel) ne coûtent rien à un jeu qui ne prend
ni séquenceur, ni audio daté, ni source de code temporel : aucune base n'est inscrite, la table des
actions datées par base reste vide (DEC-101). Ni sérialisation, ni copie vers une autre
piste, ni doublon cherché (une source locale ne renvoie jamais), ni journal de
resimulation (ce journal et la file appariée n'existent qu'avec leurs options). Que cela ne se
mesure pas est vérifié par `bench/session-solo` (`frame.md` §12) : `[à mesurer :
bench/session-solo, partie « porte »]`.

**Dater sur une autre base que le pas** (seconde passe, DEC-181, `etude-usages-hors-jeu.md` §2.1,
§9.5 ; `etude-audio.md` §4, recommandation 4). Un séquenceur déclenche une action à un instant de
**sa** ligne de temps ; un son doit partir à l'**échantillon** près ; une régie déclenche sur un
**code temporel**. Le champ `target_tick` de l'estampille devient `target`, une date à quatre
formes, toutes à valeurs entières, dont les types viennent de `core.md` (`core-L1`) :

| Forme | Valeur | Qui la convertit en pas | En P1 |
|-------|--------|-------------------------|-------|
| `Tick(TickIndex)` | le pas visé : la forme d'aujourd'hui | — | oui |
| `SequenceTime { sequence: StableId, at: RationalTime }` | un instant de la séquence en ticks entiers à sa cadence rationnelle (`RationalTime` de `core.md`) | la base de temps de la séquence (un `TimeBase` inscrit par son module, P6e) | forme et chemin écrits ; aucune base inscrite, sauf celle de l'hôte de test |
| `AudioSample { clock: AudioClockId, at: RationalTime }` | un échantillon de l'horloge d'un périphérique audio (DEC-185 : chaque commande sonore se date à l'échantillon ou sur le temps de séquence, l'horloge du périphérique fait foi ; la commande passe au fil audio par la file sans attente `rtrb` du socle, `SpscRing` de `core.md`) : un `RationalTime` dont la cadence est celle de l'appareil (`48000/1`), nom arrêté avec `core.md` §3.13, qui n'ajoute aucun type ; jamais un `u64` nu ; la comparaison exacte à un pas vient du produit croisé de `RationalTime` ; une cadence qui n'est pas celle de l'horloge nommée est refusée (`command.sample_rate_mismatch`) | la base de temps du module audio (P6b), qui garde la correspondance entre son horloge et les pas | idem |
| `Timecode { source: TimeBaseName, at: Timecode, format: Option<TimecodeFormat> }` | un code temporel, images sautées comprises. `core.md` sépare la valeur (`Timecode` : heures, minutes, secondes, images) de son **format** (`TimecodeFormat { rate, drop_frame }`) : sans format, un code temporel ne désigne aucun instant. Le format vient de la **source nommée** (`source`), comme `SequenceTime` nomme sa séquence et `AudioSample` son horloge : chaque source de codes temporels inscrite (une régie, un générateur de synchronisation, l'horloge d'une séquence) déclare son format en s'inscrivant, et `command.time_base.list` le montre. S'il y a plusieurs sources, la commande en nomme toujours une : il n'y a pas de source par défaut implicite, une date sans source inscrite rend `command.no_time_base`. Le champ `format`, facultatif, sert de vérification : s'il est donné et diffère de celui de la source, la date est refusée (`command.timecode_format_mismatch`), jamais convertie en silence. Un code temporel revient à zéro chaque jour : la source garde le jour qu'elle sert et y place le code (`Timecode::from_index` rend le nombre de jours, `core.md` §4) | la base de temps de la source nommée (`frame.md` §3.16 : une source d'horloge extérieure inscrite comme `TimeBase`, P9c) | idem |

Le trait `TimeBase` (dans `t3dd_command`, sans dépendance vers la frame) rend, pour un pas qui
commence, l'intervalle `[début, fin)` de sa base que ce pas couvre ; le nœud 1, à l'étape (a′),
range une action datée sur une autre base dans la table des actions datées **par sa base**, et
l'applique au premier pas dont l'intervalle la contient, dans l'ordre `(date, player, source,
seq)` : la même règle d'ordre total, et la même table, bornée par `command.play.pending_capacity`.
Une date dont la base n'est pas inscrite rend `command.no_time_base` ; une date passée suit
`command.play.late_policy`. Ce qui part **dans** le pas à l'instant exact (un son à l'échantillon
d'une image, une clé de séquence entre deux pas) n'est pas l'affaire du registre : le pas donne
l'instant visé au module qui sert la base (l'audio commence son son à l'échantillon dit, sans
rééchantillonner : `etude-audio.md` §4). Les lignes de script (`t3dd.script.v1`) portent la date
dans la même forme. Une commande d'outil (`play = none`) se date de même par l'enveloppe
(`at`), avec les mêmes règles, pour les pistes d'appels d'un séquenceur. Tests
`sequence_dated_command_applied_at_its_step`, `sample_dated_command_applied_at_its_step`,
`undeclared_time_base_refused`, `sample_rate_mismatch_refused`, `timecode_format_mismatch_refused` (L1,
avec des bases de test).

L'estampille ne garde pas les noms : la porte, à l'étape 4, résout le nom d'une base en son rang
(`TimeBaseIndex`) et un code temporel en un numéro d'image par le format de sa source
(`Timecode::to_index`), après la vérification du format ; l'estampille range la forme compacte
`StampTarget` (24 octets, §4), que le relevé et `t3dd.script.v1` écrivent sous la forme nommée,
relisible sur une autre machine. Esquisse (noms des bases ; `NameKey` de `core.md`) :

```rust
pub struct TimeBaseName(pub NameKey);   // the name a time base registered under: an audio clock, a timecode source
pub type AudioClockId = TimeBaseName;   // same registry, same listing (command.time_base.list)
pub enum DateTarget {
    Tick(TickIndex),
    SequenceTime { sequence: StableId, at: RationalTime },
    AudioSample { clock: AudioClockId, at: RationalTime },             // device rate, e.g. 48000/1
    Timecode { source: TimeBaseName, at: Timecode, format: Option<TimecodeFormat> },  // format comes from the source; a given one is only checked
}
pub trait TimeBase: Send + Sync {
    fn name(&self) -> TimeBaseName;
    fn timecode_format(&self) -> Option<TimecodeFormat>;               // Some for a timecode source
    fn span_of_step(&self, step: TickIndex) -> Option<(RationalTime, RationalTime)>;   // [start, end) covered by the step
}
```

**Jouer un son passe par un événement nommé, jamais par un chemin** (`etude-audio.md`, demande à
ce design ; DEC-185 pour le mélangeur qui les sert). Une commande ou un système qui fait entendre quelque chose nomme un **événement
sonore** déclaré par le projet (un nom stable, `ui.click`, `weapon.rifle.fire`), que le module
audio (P6b) relie à ses sons ; aucune commande n'accepte un chemin de fichier audio comme argument
de jeu (le registre le refuse à l'inscription d'une commande `play = input` dont un argument est de
genre chemin, `command.path_in_play_input`). Le nom de l'événement voyage dans le relevé, se rejoue
et se réplique ; le fichier peut changer de place sans toucher au jeu (DEC-145). Le domaine `audio`
est réservé au module d'audio (§9.3).

**Ce qui reste à P9 et P9b** (et pourquoi pas ici) : produire l'origine `network` (le
transport, l'authentification de la connexion, d'où vient la liaison joueur → connexion) ;
l'accusé de réception des `seq` et l'envoi redondant des dernières actions ; la politique
« trop tard » `drop` ; le délai d'entrée qu'un client choisit (un `target_tick` en avance,
que la table des actions datées sert déjà) ; le remplissage de `sub_step` ; l'état `predicted`
puis `confirmed` de l'enveloppe ; les quotas par connexion contre la saturation et les jetons de
connexion (P9b). Tous se branchent sur l'estampille et la porte de cette section, sans second
chemin (D12) : ils demandent un transport et des connexions, qui n'existent pas en P1.

### 3.17 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-----|-------------|-----|-------|------|
| prise locale (`link`), dans le dossier privé | socket de domaine Unix depuis Windows 10 build 17063 (`uds_windows`) | pas de point d'entrée `link` dans un jeu livré ; en développement, la boucle locale TCP du kit, derrière le même fil `t3dd.link.v1` | socket de domaine Unix | pas dans un jeu livré ; en développement, la boucle locale TCP du téléphone relié | socket de domaine Unix | comme Android | comme Xbox | chemin 1 (Trillion3D) : rien de ce module ; chemin 2 (notre moteur dans la page, DEC-215) : pas de socket d'écoute, MCP et UTCP par un pont de l'hôte sur le fil `t3dd.link.v1` (§3.18.8, P8b) ; WebMCP hors de P1 | Windows : boucle locale TCP avec jeton ; un dossier trop long : `/tmp/t3dd-<uid>` (macOS, Linux) | macOS mesuré (`prep-commandes-socket`) ; Linux conçu ; Windows : `prep-commandes-socket-windows` (T-PIL-9 : le défaut est le domaine Unix, DEC-189 ; TCP ne le remplace que s'il est plus rapide au-delà du bruit, lu sur les médianes, et que le contrôle du pair reste impossible, DEC-130 ; il reste le repli quand la prise AF_UNIX manque), « conçu sans être mesuré » tant qu'aucun Windows n'existe ; consoles sous l'accord du constructeur, dans un dépôt à part (DEC-148) |
| identité du pair | aucune (dossier de l'utilisateur et jeton) | — | `SO_PEERCRED` | — | `getpeereid` | — | — | — | le jeton | macOS mesuré ; le reste conçu |
| dossier privé de l'utilisateur | `%LOCALAPPDATA%` | — | `$XDG_RUNTIME_DIR` | dossier de l'application | `$TMPDIR` | dossier de l'application | — | — | `/tmp/t3dd-<uid>` en 0700 ; Windows : refus (`link.no_private_dir`) | macOS relevé ; le reste conçu (§3.9.1) |
| dossier de données (réserve de copies, points de reprise des travaux) | `%LOCALAPPDATA%` | l'interface du kit | `$XDG_DATA_HOME` | dossier de l'application | `~/Library/Application Support` | dossier de l'application | l'interface du kit | chemin 1 : le stockage de Trillion3D ; chemin 2 : `WebStorage`, OPFS et IndexedDB (P8b, §3.18.7) | — | §3.4.1 ; derrière `StorageBackend` partout |
| entiers de 64 bits (§3.3.1) | même règle | même règle | même règle | même règle | même règle | même règle | même règle | même règle | — | indépendant de la plateforme : test `u64_roundtrip_on_all_surfaces` |

### 3.18 Troisième passe : interface, grands mondes, son, effets, code de jeu, éditeur (DEC-185 à DEC-210)

P1 réserve des noms, pose des champs et des règles ; les commandes elles-mêmes sont déclarées par
les modules de P3b, P6, P6b, P7 et P8. Chaque ligne dit ce qu'elle coûte éteinte (DEC-101).

#### 3.18.1 Domaines et sous-domaines réservés

- **Domaines réservés, mot pour mot et dans l'ordre de `core.md` §3.2** (accord de la troisième passe) :
  `anim`, `audio`, `npc`, `nav`, `crowd`, `debug` (avec `inspect`, `trace`, `replay`), `console`,
  `render`, `net`, `ui`, `effects`, `input`, `water`, `traffic`, `editor`. Les six derniers sont neufs :
  `ui` (module `ui`, P3b : l'arbre d'interface, la navigation, le focus ; ses voisins `ui_text`,
  `ui_access`, `ui_debug`, `ui_vector` ont pour domaine leur nom, comme tout module), `effects`
  (P6b), `input` (les entrées, P2), `water` (l'eau, P6c), `traffic` (la circulation, P6d), `editor`
  (l'éditeur, hôte `editor` seulement). Les modules pris par défaut de P7 (`camera`, `save`) ont leur
  domaine par la règle ordinaire (le domaine d'un module est son nom).
- **`world` reste au socle, avec cinq sous-domaines cédés (DEC-218).** Le domaine `world` est celui du socle (§9.3 :
  `world.status`, `world.rollback.*`, `world.get_fingerprint`, possédés par `t3dd_command` et
  l'ECS). Le module `world` ne prend donc pas le domaine entier : le socle lui **cède** ses
  sous-domaines `world.cell`, `world.source`, `world.layer`, `world.seed` et `world.delta`, par une
  table publiée par `t3dd_command` à côté de `RESERVED_DOMAINS` (`CEDED_SUBDOMAINS`, couples
  sous-domaine → module) ; au gel, une commande d'un sous-domaine cédé n'est admise que de son module
  (`command.subdomain_ceded`, avec le module prévu), et aucune commande du socle ne la prend ; une
  commande `world.<autre>` du module `world` est refusée (`command.domain_reserved`). C'est la seule
  exception à « le domaine d'un module est son nom », écrite ici et dans `core.md`. Test
  `reserved_subdomain_refused` (L1).
- **Les commandes prévues** (déclarées en P6, citées ici pour que les noms tiennent la grammaire) :
  `world.cell.load`, `world.cell.unload`, `world.cell.status` (l'étude écrivait `state`, qui n'est
  pas un verbe de §9.3), `world.source.add`, `world.source.remove`, `world.source.list`,
  `world.layer.enable`, `world.layer.disable`, `world.layer.list`, `world.seed.get`,
  `world.seed.set`, `world.delta.save`, `world.delta.load`. **Deux verbes entrent dans la liste
  fermée** : `load` (faire entrer dans la mémoire d'une piste une donnée qui a déjà une identité :
  une cellule, un écart) et `unload` (l'en faire sortir sans la détruire ni l'écrire). `open` et
  `close` restent pour un document qu'on édite.
- **Effets** (`effects.*`, P6b, règle 3) : `effects.instance.create` (lancer), `effects.instance.stop`,
  `effects.instance.set`, `effects.instance.list`, `effects.get_cost` (coût par effet et par niveau
  de détail).
- **Coût éteint** : des constantes dans deux tables ; un module absent rend « module absent »
  (§3.2).

#### 3.18.2 L'interface pilotable (T-UI-9)

- **Chaque élément a un chemin stable** : la suite des identités stables de la racine de son écran à
  lui (`<écran>/<id>/<id>`, `scene.md` §3.22.2), un argument de genre `ui_path` ; il ne change ni
  quand on réordonne ni quand on traduit.
- **Toute action d'interface est une commande `ui.*`**, aide technique comprise : activer, donner le
  focus, poser une valeur, faire défiler, ouvrir un menu (`ui.element.activate`, `ui.element.focus`,
  `ui.element.set`, `ui.element.scroll`, `ui.focus.next {player}`, `ui.tree.get`), déclarées par le
  module `ui` (P3b). Une action d'une technologie d'assistance (AccessKit) se traduit en **la même**
  commande, jamais un second chemin ; le test de parité vérifie qu'à chaque action d'assistance
  correspond une commande et une seule (`ui_assistive_actions_are_commands`, P3b), et que chaque
  bouton de l'éditeur est une `CommandRef` (§3.10, `parity_ui_bindings`, étendu à l'éditeur en P3b
  et P8 : `editor_buttons_are_commands`).
- **Focus par joueur** : `ui.focus.*` prend un `player` (`PlayerId`), si bien que deux joueurs sur un
  même écran ont chacun le leur.
- **Coût éteint** : rien sans module `ui`.

#### 3.18.3 Le son daté et la durée d'un bloc (T-AUD-4, DEC-185)

Les dates en échantillons et sur le temps d'une séquence sont posées (§3.16). La **durée d'un bloc**
audio s'écrit aussi en `RationalTime` à la cadence de l'appareil (`128` à `48000/1`), et la
correspondance entre pas et échantillons vient du produit croisé exact de `RationalTime` : à 30000/1001
images par seconde et 48 kHz, les pas couvrent 1602, 1601, 1602, 1601, 1602 échantillons, sans
dérive. Test `audio_span_sequence_at_30000_1001` (L1, avec une base de temps audio de test : les
intervalles `[début, fin)` de cinq pas valent cette suite, et la somme sur 10⁵ pas est exacte).

#### 3.18.4 Le code de jeu rechargé, et les intentions (T-JEU-6, T-JEU-11, DEC-203)

- **Les commandes d'un module rechargé** sont **retirées** à son étape `stop` (avec ses abonnements,
  §3.7.3) puis **reposées sous le même nom** à son `declare` rejoué ; le catalogue change de
  génération (`command.catalog_changed`) ; aucune autre commande ne bouge. Pendant l'échange (entre
  deux pas, `frame.md`), un appel à une commande retirée attend dans la file de sa piste et
  s'applique après, ou rend `module_absent` si le module ne revient pas.
- **Une `CommandRef` se résout par nom** au gel, à chaque génération : une référence à une commande
  qui a disparu est dite (`command.ref_dangling`, avec son nom) et redevient valide quand la
  commande revient. Test `command_ref_survives_reload` (L1 : un module de test retiré puis reposé ;
  ses `CommandRef` gardées par l'interface sont de nouveau résolues, et leur appel passe).
- **Une intention est une commande** : la carte d'entrées de P2, P6b et P7 change des valeurs de
  matériel en **intentions nommées**, qui sont des commandes `play = input` des modules du jeu, datées
  par pas et attribuées au joueur (§3.16) ; il n'y a pas d'autre chemin pour qu'une entrée change le
  monde.
- Test `reload_rereg_commands_same_names` (L2 : un module de test, trois rechargements ; même
  catalogue, aucune commande ni abonnement de trop).
- **Coût éteint** : sans rechargeur (le jeu livré n'en a pas, DEC-203), le gel n'a lieu qu'une fois.

#### 3.18.5 Un seul format de test de jeu (T-JEU-25)

Le script `t3dd.script.v1` (§3.8.3) est **le** format de test de jeu : des commandes datées, plus des
**points de contrôle** (`{ "checkpoint": { "at": <pas>, "fingerprint": { "form": "content",
"components": […], "value": "<empreinte>" } } }`, l'empreinte de `ecs.md` §3.16). Au rejeu, une
empreinte qui diffère arrête le script et dit le pas, le composant et les deux empreintes
(`script.checkpoint_mismatch`). Quatre usages, un format : non-régression d'une mécanique, preuve
« solo = deux pistes reliées » (`frame.md`), rejeu d'un bogue venu du terrain, fichier d'or d'une
sauvegarde. Test `script_checkpoint_mismatch_reported` (L1). Banc `prep-rejeu-jeu` (P7).

#### 3.18.6 Ce que l'éditeur demande au registre (`etude-editeur.md` §5, DEC-207 à DEC-210)

| Point d'accroche | Ce que P1 offre | Coût éteint | Test (lot) |
|------------------|-----------------|-------------|------------|
| **une commande « geste »** : début, mises à jour, fin, un seul pas | une commande `edit` peut se déclarer `gesture = "drag"` : son argument `phase` (`begin`, `update`, `end`) ouvre, nourrit et ferme le geste de §3.8.1 sans `gesture.open` à part ; les mises à jour se fondent par `absorb` ; `gesture.list {document?}` (`observe`) dit les gestes en cours, par piste et par connexion | un champ de déclaration | `gesture_command_is_one_step` (L1) |
| **une entrée d'annulation par différences de tuiles** | `UndoEntry` peut porter un **tampon de différences par tuile** (données lourdes hors du texte, `scene.md` §3.22.7), compté dans `history.max_bytes` ; `revert` et `reapply` vont tuile par tuile, en suites internes sous le budget (`Continue`) ; le pas est **atomique sur toutes ses tuiles** : si une tuile échoue, celles déjà remises reviennent à l'état d'avant et le pas rend `history.step_failed` | rien | `tile_diff_entry_all_or_none` (L1, document de test à tuiles) |
| **un auteur dans le contexte** | `StepScope` porte un **auteur** (`Author { kind: person \| agent \| extension, id: AuthorId }`, défini **ici**) : `AuthorId(u32)` est le rang dans la table des auteurs de la session, que la porte tient, chacun avec son **nom stable** (le profil de la personne, le nom du client MCP, le nom de l'extension) ; il est posé par la porte d'après la connexion (une connexion MCP est `agent`, une extension de P8 est `extension`), jamais par l'appelant ; le relevé et le journal écrivent le nom, jamais le rang ; l'argument `author` de `history.undo` (défaire ses propres pas, T-EDI-14) est un point d'accroche **bloqué** comme l'annulation sélective (§3.8.2 : `history.selective_undo_blocked`, levé en P8) | un champ de 8 octets dans la portée (sorte et rang) | `author_set_by_gate`, `selective_undo_blocked_until_patent_reading` (L1) |
| **un niveau d'accès par classe d'effet, lisible** | les portées de §3.9.2 sont ce niveau, **la seule échelle de droits du moteur** : une session, un agent d'IA et une extension s'y rangent tous ; une extension `ExtensionTrust::IsolatedWasm` (`core.md` §3.16, point 6, avec `ExtensionApiVersion` et `ExtensionApiRange`) demande ses droits sur cette échelle et reçoit au plus le défaut d'un agent, une extension `TrustedRust` ceux de l'appel interne ; aucun troisième système de droits ; `session.info` et `command.describe` les rendent par classe (accordée, sous confirmation, refusée). **Défaut pour tout agent d'IA connecté par MCP (DEC-210, étendu à toute connexion MCP par DEC-216) : lecture seule, chaque modification confirmée** : `mcp.grants` vaut `observe` et `mcp.confirm_classes` vaut `control`, `edit`, `persist`, `destroy`, `external` (§9.4) ; une personne qui veut un agent autonome l'accorde par `--grant` ou par les réglages | rien | `mcp_default_is_read_only` (L4) |
| **un rang de priorité et une file de fond pour les travaux longs** | la déclaration d'une commande `background` prend `priority` (`interactive`, `normal`, `background`) ; un travail `background` (import, cuisson, vignettes, indexation, rendu) va dans la **bande de fond** de l'ordonnanceur (`ordonnanceur.md`, DEC-173 ; demande à l'autre architecte), sans jamais prendre le temps d'une image ; un travail annulé laisse un état valide (§3.7.1) | un champ | `background_job_never_takes_frame_time` (L1, avec une **doublure de la bande de fond** : un exécuteur de test qui note dans quelle bande chaque travail est remis ; `commandes-L1` n'attend donc pas l'ordonnanceur) ; le même test sur la **vraie** bande, `background_job_on_real_band`, se joue à l'intégration, au lot `commandes-L8` (bout en bout sur l'exemple), qui attend déjà `commandes-L1` et, par `commandes-L3`, `ordonnanceur-L2` |
| **un hôte distant qui ordonne et peut refuser** (DEC-208) | dans une session d'édition à plusieurs (P8), **un hôte ordonne** les commandes de tous : la frontière de sa piste d'édition reste le seul écrivain (§3.15) ; le dernier arrivé gagne champ par champ (pas de verrou ; `expect_revision` reste facultatif) ; l'hôte peut **refuser** une commande d'un pair avec sa raison (cycle de parenté, objet supprimé) : code `command.refused_by_host {reason}` ; l'origine `peer` est réservée dans `CallOrigin`, sans producteur en P1 ; la présence ne bloque personne ; la **reprise d'un pair après une coupure** se fait par le journal ordonné de l'hôte (le pair relit les commandes appliquées depuis son dernier numéro reçu, T-EDI-12), **renvoyée à P8** avec la session elle-même | une variante d'énumération | `refused_by_host_reaches_envelope` (L1, hôte de test) |
| **l'annulation sélective par clés** | **bloquée** (T-NON-55, T-EDI-14) : le point d'accroche reste dans l'API (`UndoEntry::keys`, arguments `step` et `author` de `history.undo`), le chemin n'est pas écrit et rend `history.selective_undo_blocked` avec sa raison ; seule l'annulation linéaire est écrite en P1 ; levée en P8 après la lecture des brevets par le conseil (DEC-208, DEC-210, `etude-editeur.md` §8.1) | rien | `selective_undo_blocked_until_patent_reading` (L1) |
| **la parité couvre chaque bouton** | chaque bouton, menu et raccourci de l'éditeur se déclare par une `CommandRef` (§3.10) ; `editor_buttons_are_commands` (P3b, P8) étend `parity_ui_bindings` | — | P3b |

Les structures persistantes `rpds` et `imbl` (MPL-2.0) sont refusées (DEC-061) ; le registre n'en a
pas besoin.

#### 3.18.7 Une interface de stockage asynchrone (DEC-215, T-WEB-5, les deux chemins de l'export web ; `etude-export-web.md` §6, P1-5)

L'export web a deux chemins (DEC-215) : le principal (**chemin 1**) passe par Trillion3D, où seule la
logique de jeu est compilée en WebAssembly, et où ce qu'elle lit ou sauve passe par le stockage de
Trillion3D ; le second (**chemin 2**, plus tard, P8b, `export-web-webgpu.md`) fait tourner **notre
moteur** dans le navigateur. Dans les deux, il n'y a ni `std::fs` ni système de fichiers synchrone.
P1 prépare les deux chemins ainsi :

- **Le trait `StorageBackend`**, dans `t3dd_command` (à côté de `persist`), est le seul chemin d'un
  fichier : lire, écrire de façon atomique, lister, mettre à la corbeille. Chaque opération
  **commence** et rend un ticket ; sa fin arrive par un réveil (`WakeHandle`) et se relève comme une
  **suite interne** dans la file de la piste (§3.7.1) ; aucune ne bloque un fil d'image. Un chemin y est
  **logique** (`StoragePath { root, relative }`, racines `project`, `user`, `local`, `backup`,
  `checkpoint`), jamais un chemin absolu du système.
- **Les réalisations** :

| Réalisation | Où | Ce qu'elle fait |
|-------------|----|-----------------|
| `NativeFiles` | toutes les plateformes natives, dès P1 | ce que fait P1 aujourd'hui : `std::fs` dans une tâche bloquante de la famille de service (`ordonnanceur.md`), la synchronisation de `persist.sync` telle que §3.4.1 la décrit, par plateforme (`scene.md` §3.21) |
| `MemoryStorage` | les tests et l'hôte de test, dès P1 | des fichiers en mémoire, avec un point d'échec de test, pour prouver la promesse de `persist` sans disque |
| le stockage de Trillion3D | chemin 1 du web (la logique de jeu dans le moteur web), demandé à l'export (`export-web.md`, P8b) | une réalisation que l'export fournit au module de jeu, sur les primitives de stockage de Trillion3D |
| `WebStorage` | chemin 2 du web, **P8b** | OPFS dans un Worker (poignées d'accès synchrones dans le Worker seulement) pour les fichiers, IndexedDB pour les petits ; persistance demandée au navigateur au démarrage (`navigator.storage.persist()`), son refus dit ; non vérifié en P1 |

- **La promesse de `persist` ne change pas** (§3.4.1) : après un échec, l'ancienne ou la nouvelle
  version, jamais un fichier coupé. `PersistCtx::replace_files` la tient en appelant le backend
  (temporaires, synchronisation, remplacement, fiche de reprise) ; chaque réalisation dit comment elle la
  tient sur sa plateforme, et `persist.sync` (`full`, `once`, `none`) se traduit par réalisation (pour
  le web : vidage des poignées OPFS puis déplacement, à vérifier en P8b).
- **Qui s'en sert** : la scène (`scene.md` §3.22.8), les réglages (`reglages.md` §3.20), les points de
  reprise des travaux (§3.7.1), la réserve de copies, le relevé et les scripts. Aucune de ces crates
  n'appelle `std::fs` : c'est l'**analyse statique** de l'étape `web-target` qui le prouve (`core-LT1`,
  clippy `disallowed_methods`, `workspace.md` §15) ; la compilation pour `wasm32-unknown-unknown`
  l'accompagne seulement ; l'outil `t3dd` (qui ne part jamais dans un navigateur) garde ses entrées et sorties à lui.
- **Ce que ça coûte à un jeu natif : rien** (DEC-101) : un appel par trait par opération de fichier,
  hors de toute image ; `WebStorage` n'est pas compilé hors de la cible web.

Tests (L1) : `memory_storage_matches_native` (les mêmes opérations sur les deux réalisations donnent les
mêmes fichiers), `persist_promise_holds_on_every_backend` (le point d'échec de test sur `MemoryStorage`
et `NativeFiles` : ancienne ou nouvelle version, jamais coupée), `storage_never_blocks_a_frame_thread`
(une lecture lente du faux backend ne retarde aucun pas).

#### 3.18.8 Le canal des commandes sur le web (DEC-215, T-WEB-7, les deux chemins ; `etude-export-web.md` §6, P1-8)

- **Le canal est déjà asynchrone et sans verrou** : une surface dépose un appel dans la file datée
  d'une piste et reçoit son enveloppe plus tard (§3.5, §3.15) ; c'est ce que le web demande. P1 le
  garantit pour tout hôte dont le fil appelant **ne doit jamais attendre**, au chemin 1 (le module de
  jeu appelé par la page de Trillion3D) comme au chemin 2 : le fait de l'hôte
  `host.caller_may_wait` (faux sur le fil principal d'un navigateur ; publié par la façade, `core-L7`,
  d'après le `ThreadProvider`), **injecté à la construction du registre** (`t3dd_command` ne dépend pas
  de `t3dd_settings` : la façade lui passe la valeur, une doublure la donne dans les tests), fait de toute attente
  bornée une attente nulle : `job.wait {wait_ms}` rend aussitôt `running` avec sa progression, et
  aucune réponse n'est attendue par une attente de fil (`Atomics.wait` est interdit sur ce fil). Test
  `no_wait_when_caller_may_not_wait` (L1).
- **Pas de socket d'écoute dans une page** : le module `link` n'y est pas ; MCP et UTCP passent par un
  **pont de l'hôte** (la page, ou le serveur de développement de l'outil d'export) qui porte le même fil
  `t3dd.link.v1` (§3.9.4), indépendant du transport ; les appels entrent avec l'origine `link` et les
  portées de leur surface (§3.9.2), comme en natif. **P8b écrit le pont** ; P1 garde le fil et
  l'origine.
- **Ce que ça coûte à un jeu natif : rien** : le chemin est celui d'aujourd'hui ; le fait vaut vrai.

