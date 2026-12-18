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

