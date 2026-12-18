# Trillion3D : le modèle d'actions, l'historique et le pont MCP — partie 2/3
Index : [trillion3d-actions-et-mcp.md](../trillion3d-actions-et-mcp.md)

## 6. MCP : le pont

### 6.1 Rôle et topologie

```
agent ──MCP──▶ pont (127.0.0.1:5198) ──WebSocket──▶ page de l'éditeur (localhost:5199) ──▶ runAction
```

`bridge/` est un serveur Node (TypeScript exécuté directement par Node ≥ 22.18, ou bundle esbuild pour npm). Fichiers :

| Fichier | Rôle |
|---------|------|
| `server.ts` | Point d'entrée, lit la configuration, `--stdio` ou HTTP, bannière, arrêt propre |
| `http.ts` | Serveur HTTP loopback : `/mcp` (MCP en Streamable HTTP, sans session, JSON), `/status`, `/compile/…`, mise à niveau WebSocket `/editor`, configuration (`readConfig`) |
| `hub.ts` | L'éditeur connecté : socket, catalogue, appels en attente, cache disque |
| `mcp.ts` | Serveur MCP (SDK `@modelcontextprotocol/sdk`) : `protocolServer`, `localBackend`, `remoteBackend` (proxy), les outils propres du pont, les `instructions` |
| `stdio.ts` | Le pont comme commande lancée par l'agent : possède le port s'il est libre, sinon proxifie vers un pont déjà là, et reprend le port si l'autre disparaît |
| `access.ts` | Contrôles d'accès (fonctions pures sur les en-têtes) |
| `results.ts` | Traduction : descripteurs → outils MCP, résultats d'action → contenu MCP |
| `compile.ts` | Compilateur natif de modèles, travaux un par un |
| `*.test.ts` | `access`, `results`, `wire` |

Le protocole page ↔ pont est dans **un seul fichier partagé par les deux côtés** : `src/mcp/protocol.ts` (importé aussi par le pont, par retrait de types de Node, syntaxe effaçable seulement). Il définit la version (`PROTOCOL_VERSION = 1`), les ports, les chemins, les types de messages et leurs lecteurs défensifs.

### 6.2 Le protocole page ↔ pont

- Messages JSON texte ; chaque message passe par `parseEditorMessage` / `parseBridgeMessage`, qui renvoient `null` pour le mal formé (le message est ignoré et journalisé, jamais un plantage). Un descripteur d'outil mal formé tombe seul, pas tout le catalogue.
- Page → pont : `hello {protocol, tools, editor}` (premier message, obligatoire, dans les 5 s), `tools`, `editor` (projet ouvert, visibilité), `result {id, result}`, `compile`, `compileCancel`, `ping/pong`.
- Pont → page : `welcome {bridge, session, compiler}`, `call {id, action, input}`, événements de compilation (`compileProgress`, `compileLog`, `compileDone`, `compileFailed`), `ping/pong`.
- **C'est la page qui publie le catalogue** : elle envoie `toolDescriptors()` dans `hello`. Le pont n'a aucune connaissance des actions. Si le catalogue change, un message `tools` le remplace.
- `call` : la page exécute `runAction(action, input, 'mcp')` et répond `result`. Un appel sans réponse dans le délai (60 s) est rendu à l'agent comme un refus qui dit de ramener l'onglet au premier plan (les navigateurs suspendent le dessin en arrière-plan).
- Un seul éditeur à la fois : la page la plus récente prend le pont ; l'ancienne est fermée avec le code 4000. Une page cachée qui arrive ne prend jamais le pont à une page visible (code 4002, elle attend). Désaccord de version de protocole : 4001. Le pont fait un ping toutes les 20 s.
- Pour un second éditeur : un second pont sur un autre port (`T3D_BRIDGE_PORT`, `?bridgePort=`).

### 6.3 Transports exposés à l'agent

- **HTTP** (`pnpm bridge`) : `http://127.0.0.1:5198/mcp`, Streamable HTTP **sans session**, réponses JSON (`enableJsonResponse`), un `Server` créé par requête, `listChanged: false`. Taille maximale d'un message 64 Mo (images et fichiers en base64).
- **stdio** (`pnpm mcp`, ou `npx @pasquelin/trillion3d-mcp --stdio`) : l'agent lance le pont. `listChanged: true` ; le pont sonde `/status` toutes les 3 s et notifie le client quand l'empreinte du catalogue change. Si un pont tient déjà le port, ce processus relaie vers lui comme client MCP ; s'il tombe, il reprend le port.
- Règle de reprise : après un basculement, **seuls les outils `readOnlyHint` sont rejoués** ; un appel qui modifie reçoit l'erreur « le pont s'est arrêté pendant X ; l'éditeur l'a peut-être exécuté ou non ; vérifiez avec `editor_state` avant de le rappeler ». C'est la seule trace d'une idée d'idempotence dans le code.

### 6.4 Comment les outils sont exposés

- `tools/list` = outils propres du pont (`bridge_status`, `bridge_editor_url`) + les outils de la page, passés par `mcpTool` (retrait du `$schema` du JSON Schema 2020-12 parce que certains clients le refusent ; `type: 'object'` forcé ; annotations conservées).
- **Sans page connectée**, `tools/list` rend quand même le dernier catalogue connu, gardé sur disque (`bridge/.cache/tools.json`). Un appel d'outil répond alors comment ouvrir l'éditeur (`noEditor`), après une attente de grâce de 5 s pour une page qui se recharge. Aucun outil ne tourne sans page : `actionOf` ne lit que le catalogue vivant.
- Empreinte du catalogue : SHA-256 tronqué à 16 hexa du JSON `[nom, description, schéma]` de chaque outil ; `/status` l'expose.
- `instructions` du serveur MCP : une phrase de départ (« Commencez par `editor_state` et `editor_listActions` ; vérifiez avec `viewport_screenshot` ; un outil dont la description finit par `[risk: destructive]` supprime ou écrase ; `editor_help` pour apprendre le moteur »).
- `bridge_status` : éditeur connecté ? projet ? nombre d'outils ? compilateur trouvé ? `bridge_editor_url {open:true}` ouvre le navigateur.

### 6.5 Forme des résultats renvoyés à l'agent (`bridge/results.ts`)

- Succès : un bloc `text` avec le JSON de `data` (une chaîne telle quelle ; `null` reste `"null"`).
- **Image** : si `data.image = {data (base64), mimeType: image/*}`, le pont émet un bloc `image` MCP, puis un bloc `text` avec le reste des champs s'il y en a. C'est ainsi que `viewport_screenshot` et `play_screenshot` (JPEG, 64 à 2048 px) arrivent.
- Refus : `isError: true` avec un bloc `text` qui porte la phrase d'erreur (sans `toPerson`).
- Pas de `structuredContent` ni de schéma de sortie : tout est du texte JSON que l'agent parse.
- Un échec du pont lui-même (« The bridge could not run X ») est aussi un résultat d'outil en erreur, pas une exception du protocole.

### 6.6 Droits d'accès et sécurité (`bridge/access.ts`, `docs/fr/mcp.md`)

Il n'y a **pas de modèle de permissions par outil ou par portée**. Ce qui existe :

| Contrôle | Détail |
|----------|--------|
| Interface | Écoute `127.0.0.1` seulement, jamais toutes les interfaces (IPv6 non écouté : écrire `127.0.0.1`, pas `localhost`). |
| Hôte | L'en-tête `Host` doit nommer `127.0.0.1:<port>`, `localhost:<port>` ou `[::1]:<port>` (contre la réassociation DNS). |
| Origine HTTP | Pas d'`Origin` = client en ligne de commande, accepté ; une `Origin` doit être une origine loopback, sinon 403. |
| Jeton | `T3D_BRIDGE_TOKEN` facultatif : s'il est défini, `/mcp` et `/status` exigent `Authorization: Bearer`, comparé en temps constant (`timingSafeEqual`). Sans jeton, tout processus local peut appeler `/mcp`. |
| WebSocket de l'éditeur | L'`Origin` doit être dans la liste : le serveur de développement (`localhost:5199`, `127.0.0.1:5199`) plus les sites donnés par `--origin` ou `T3D_EDITOR_ORIGINS`. Un autre site ouvert dans le navigateur ne peut pas prendre le pont. |
| Envois de compilation | `/compile/<job>/source|output/<chemin>` exigent l'origine **et** le jeton de session propre à la page connectée (généré par `adopt`, 24 octets aléatoires) ; les chemins sont confinés au dossier du travail (`insidePath`). |
| Consentement de la page | Sur le site publié, la page ne cherche aucun pont tant que la personne n'a pas activé « Connecter Claude » (`bridgeChoice`, `localStorage`) ; sur une page locale elle cherche par défaut. Décocher ferme la socket et arrête les essais. |
| Visibilité | La barre d'état affiche « IA connectée » et l'action en cours (`agentActivity`, 4 s de rémanence) ; chaque appel d'agent est écrit au Journal de sortie avec sa source. |
| Garde-fous de données | Les suppressions vont dans `.trash/` ; une action qui peut enregistrer ou abandonner du travail non enregistré exige `saveFirst`/`discardUnsaved` explicite, sinon refus. |

Distribution : `pnpm bridge:package` (`scripts/build-bridge-package.ts`) fabrique `packages/trillion3d-mcp/dist/trillion3d-mcp.mjs` (un fichier Node, bundle esbuild, cible Node 20.11, en-tête `#!/usr/bin/env node`). Le paquet `@pasquelin/trillion3d-mcp` (licence PolyForm Noncommercial) prend la version de l'éditeur ; sa publication npm est manuelle. Le visiteur d'un éditeur publié copie la commande de **Aide › Connecter une IA**, qui contient l'adresse du site : `claude mcp add trillion3d -- npx -y @pasquelin/trillion3d-mcp --stdio --origin <site>`. Le site ne reçoit rien : la page joint `127.0.0.1` sur la machine du visiteur (Chrome peut demander l'accès au réseau local).

Variables : `T3D_BRIDGE_PORT` (5198), `T3D_BRIDGE_TOKEN`, `T3D_EDITOR_ORIGINS`, `T3D_CALL_TIMEOUT_MS`, `TRILLION3D_COMPILER_BIN`.

### 6.7 Le compilateur natif par le même pont

Le pont n'est pas que du relais d'actions : il héberge aussi la chaîne de compilation de modèles (le compilateur natif du moteur, Rust). La page envoie les fichiers source par `PUT`, le compilateur tourne, la page rapatrie les fichiers par `GET`. Par défaut la page compile elle-même en WebAssembly ; le pont prend le relais quand elle ne peut pas (mémoire, GPU, module absent). Les actions `compile.*` choisissent (`runner: "bridge"`). Ce canal d'octets séparé du canal d'actions (HTTP à côté de la WebSocket) est une réponse au plafond de taille des messages.

---

## 7. WebMCP

**Ce que c'est ici.** `src/mcp/webmcp.ts` (124 lignes) enregistre chaque action auprès de l'API WebMCP du navigateur quand elle existe : `document.modelContext.registerTool(...)` (brouillon W3C ; `navigator.modelContext` dans les premières versions). Chaque outil reçoit `name` (nom MCP), `title` (le `title` i18n rendu en anglais), `description`, `inputSchema`, deux annotations (`readOnlyHint`, `consequentialHint` = destructif **ou** crédits) et `execute(input)` qui appelle `runAction(action, input, 'webmcp')`. Le catalogue est enregistré outil par outil, après que l'anglais est chargé ; chaque échec d'enregistrement est un avertissement au journal.

Toujours présent, WebMCP ou non : `window.trillion3d = { listActions, runAction }`, pour les agents d'automatisation qui exécutent du script dans la page. `runAction` accepte le nom d'action ou le nom d'outil.

**Ce qui le distingue du pont MCP :**

| | Pont MCP | WebMCP |
|--|----------|--------|
| Où tourne l'agent | Hors du navigateur (CLI, application) | Dans ou autour du navigateur |
| Transport | HTTP ou stdio, puis WebSocket, via un processus Node local | Aucun : appel de fonction dans la page |
| Installation | Un processus et une ligne de commande | Rien, si le navigateur l'offre |
| Sécurité | Loopback, Host, Origin, jeton | Le modèle de sécurité du navigateur (même origine, la page) |
| Source journalisée | `mcp` | `webmcp` |
| Images | Bloc `image` MCP | La donnée brute `{image:{data,mimeType}}` dans le résultat (pas de conversion en contenu `image`) |
| Disponibilité | Toujours | Seulement si le navigateur a `modelContext` |
| Catalogue sans page | Gardé sur disque | N/A : la page est l'hôte |

Les deux tirent du **même** `toolDescriptors()` et passent par la **même** `runAction` : un seul registre, deux enveloppes. Le résultat WebMCP supprime `toPerson`, comme le pont.

---

## 8. Lire l'état et constater un effet

Un agent n'a pas d'abonnement. Il constate par lecture, par attente bornée et par le journal.

| Besoin | Moyen |
|--------|-------|
| État d'ensemble | `editor.state` : projet, scène (chemin, nombre d'acteurs, non enregistré), onglets du centre (type, chemin, travail non enregistré), état du Sequencer, sélection, mode, état du Play, outil, vue (mode d'affichage, projection, objectif, drapeaux d'affichage, isolation) |
| Contenu de la scène | `level.get`, `level.find` (nom, étiquette, sorte, propriété par chemin pointé avec `*`, valeur, texte), `level.actorSchema` (champs et bornes), `level.check` (vérification de la carte), `level.getPartition` |
| Réglages et schéma | `engine.schema`, `engine.getSettings`, `engine.quality`, `engine.skyState` |
| Métriques | `engine.metrics` (dernière image : temps, pages, mémoire, vues) ; `compile.jobs` donne `peakMemoryBytes` |
| Image | `viewport.screenshot` (sans grille, poignées ni contour de sélection ; 64 à 2048 px, JPEG ; attend que les modèles en chargement soient posés : `loading` dans `createLevelSync`), `play.screenshot` (la vue 3D du jeu, sans le HUD) |
| Caméra | `viewport.getCamera` |
| Jeu | `play.state` (en cours, en pause, dilatation du temps, secondes écoulées, dernières erreurs de script) |
| Historique | `history.list {path?}` |
| Fichiers | `files.list/read/info` (option `includeTrash`) |
| Journal | `editor.readLog {last ≤ 500, level, topic}` : sorties de scripts du jeu, erreurs, et chaque action qu'un agent a jouée ; `detail` porte la pile ; thèmes `game`, `assistant`, `document`, `library`, `import`, `project`, `shell` |
| Tâches longues | `tasks.list`, `task.wait`, `compile.jobs`, `compile.wait`, `jobs.list`, `job.waitForCloudGeneration` |
| Aide | `editor.help {page, topic}` renvoie l'URL de la documentation du moteur |

Côté éditeur lui-même, un écouteur `onAction` reçoit chaque `{name, source, result, at}` : le journal, la barre d'état et la liste d'activité s'y abonnent. Cet événement n'est pas exposé à l'agent. Il n'existe aucune notification poussée vers l'agent sauf `tools/list_changed` (stdio). Le code d'un agent qui attend un changement doit rappeler `editor.state`, `task.wait` ou `editor.readLog`.

---

## 9. Garde-fous

### 9.1 Tests du registre et de l'exécution (`src/core/actions/`, `src/core/`)

- `catalog.test.ts` : `toolDescriptors()` a autant d'entrées que d'actions ; l'import du catalogue ne charge aucun module lourd (compilation, jeu) ; toute action à `saveFirst` vaut au moins `files`.
- `answer.test.ts` : `null` et `0` sont des réponses ; un geste annulé n'exécute rien ; un retour vide donne `{done:true}`.
- `actionInProgress.test.ts` : le pas est nommé d'après l'action la plus extérieure, ou la dernière `edit` en attente après un `await`.
- `moduleRefusal.test.ts` : une action d'un module éteint est refusée avec le mot qui dit où le rallumer, reste listée, passe pour ce que son entrée n'attribue à aucun module.
- `refusalLog.test.ts` : un contrôle qui ne fait rien dit pourquoi (journal), une fois par geste.
- `gesture.test.ts`, `historySteps.test.ts` : fusion de gestes, deux gestes jamais fusionnés, pas d'agent entre deux moitiés d'un glisser, ⌘Z au milieu d'un glisser, pas qui échoue, pas composé tout-ou-rien, pas relatif jamais fusionné.

### 9.2 Parité interface ↔ actions

**Il n'y a pas de test global qui échoue si un bouton n'appelle aucune action, ou si une action n'a aucun accès graphique.** La parité repose sur :

- la règle d'écriture (`AGENTS.md`, `CONTRIBUTING.md`, « chaque capacité est une action ») et sa relecture (règle 7 : `simplify` puis `code-review` par des agents qui n'ont rien écrit) ;
- la forme du code : les menus déclarent des entrées `{type:'action', action, input}` exécutées par `act(action, input, 'menu')` ; les entrées qui demandent une personne (un nom à taper, un fichier à choisir) passent par `COMMANDS` et « finissent par une action » ;
- `entryUnavailable` : une action nommée par un menu et absente du registre donne une ligne grisée « pas construit » ;
- des tests ciblés : `imageMenus.test.ts` et `filterMenu.test.ts` vérifient que chaque ligne de ces menus nomme une action enregistrée (`actionNamed(row.action)`) ; `menus.test.ts` vérifie qu'une ligne du menu Acteur place les mêmes sortes que le panneau Place Actors (« deux portes, une manquait ») ;
- `known-keys.i18n.test.ts` : parcourt tout le source avec l'analyse TypeScript et vérifie que chaque clé de texte (dont le `title` de chaque action) existe dans les bundles des 15 langues.

### 9.3 Textes

- `menus.test.ts` : chaque ligne de menu a une infobulle qui **explique** et ne répète pas son libellé, en français et en anglais.
- `no-hardcoded-text.test.ts` : aucun texte lu par une personne en dur dans les composants (`.tsx`) ni dans les `.ts` qui passent des mots à dessiner (menus, registres).
- Tests i18n (`bundles`, `sections`, `allLanguages`, `known-keys`, `dynamic-keys`) : même jeu de clés dans 15 langues.
- Règle : le code et ce qu'un agent lit (descriptions d'actions et de champs) sont en anglais ; une description d'action est un texte écrit pour un agent.

### 9.4 Références interdites

Le garde « référence interdite » (`src/no-<nom du moteur de référence>.test.ts`, nom non recopié ici) : le nom du moteur de référence n'apparaît dans aucun fichier de `src`, de `scripts`, du pont, des documents (`docs/**/*.md`, `README`, `CONTRIBUTING`, `.github`, `packages`) sauf dans une liste blanche de fichiers qui portent le préréglage de raccourcis nommé d'après lui. Le test lit tout le source par `import.meta.glob(..., {query:'?raw'})`. Il existe un garde analogue pour les objets du moteur (`pnpm check:joined` refuse un spread, un `Object.keys` ou un JSON d'un objet moteur dont les membres sont sur le prototype).

### 9.5 Tests du pont

`bridge/access.test.ts` (hôte, origine, jeton, `--origin`, délai qu'on ne peut qu'allonger, chemin de compilation confiné) ; `bridge/results.test.ts` (JSON, `null`, image, erreur, empreinte du catalogue) ; `bridge/wire.test.ts` (pont réel avec un faux éditeur : liste les outils, exécute un appel, refus comme erreur d'outil, message « ouvrez l'éditeur », page d'une autre origine refusée, la plus récente prend le pont, une page cachée ne le prend pas, délai d'une page muette) ; `src/mcp/protocol.test.ts` ; `bridgeClient.test.ts` ; `webmcp.test.ts` (un refus est rendu sans les lignes destinées à une personne).

### 9.6 Qualité du cycle

Barrière avant fusion (`AGENTS.md` règle 4) : `pnpm typecheck && pnpm check:joined && pnpm test --maxWorkers=4 && pnpm format:check`. Une règle de méthode : « ce qu'un test ne peut pas prouver (aspect, mise en page, rendu moteur) est vérifié une fois dans l'application réelle par le chef de session ».

---

## 10. Ce que le design de Trillion3D Desktop peut peser

Ces points ne dictent aucune architecture. Chaque `EX` est une **proposition de l'agent lecteur** : elle dit ce qu'on pourrait viser et pourquoi, avec la référence PIL quand elle existe, et le design la pèse. Chaque `Q` est une décision à prendre dans `docs/specs/P1/007-pilotage-et-automatisation/spec-technique/commandes.md`. Depuis DEC-060, Trillion3D est une cible d'export : les noms d'actions et de champs de Trillion3D ne s'imposent pas à Desktop ; une table de correspondance relève de l'export web. Ce qui reste utile, c'est le **mécanisme** : registre unique, une action égale un pas d'annulation, le document comme vérité, porte d'exécution qui ne lève jamais, et la liste de ses manques.

### 10.1 Exigences

**EX-1 (PIL-1, PIL-2). Une déclaration, toutes les surfaces dérivées.** *(Proposition.)* Trillion3D dérive outil MCP, outil WebMCP, ligne de menu, libellé de journal, liste d'actions et description d'une seule définition (`name`, `title`, `description`, `input`, `risk`, `unavailable`, `module`, `run`). Proposition : retenir le principe et y ajouter ce qui manque : un **type de résultat** déclaré (absent là-bas, tout est `unknown` décrit en prose), des **exemples**, et le manuel UTCP comme surface dérivée de plus.

**EX-2 (PIL-6). Une porte unique qui ne lève jamais.** *(Proposition.)* `runAction` renvoie toujours `{ok:true,data}` ou `{ok:false,error}`, y compris pour une action inconnue, une entrée invalide, une action indisponible, un module éteint, une exception. Proposition : retenir ce comportement et y ajouter un **code d'erreur stable** (absent là-bas : l'agent lit une phrase) en gardant la phrase qui dit quoi corriger.

**EX-3 (PIL-3). L'interface est un client comme les autres.** *(Proposition.)* Menu, bouton et raccourci appellent la même porte avec une `source` ; l'action ne se comporte pas autrement selon la source (proposition à peser). Trillion3D l'énonce mais deux actions lisent la source (`editor.help`, `history.undoTo`) : à tolérer ou à interdire explicitement.

**EX-4 (PIL-9). Risque déclaré, relié aux indices MCP, et recoupé.** *(Proposition.)* Cinq classes (`read`, `edit`, `files`, `destructive`, `credits`) projetées sur `readOnlyHint`, `destructiveHint`, `idempotentHint`, `openWorldHint`. Trillion3D a des incohérences (section 1.3) parce qu'aucun test ne recoupe le risque avec l'effet. À peser : un contrôle automatique (une commande `read` ne devrait pas changer l'état observable ; une commande qui écrit sur disque n'est pas `edit`). À peser aussi : ce que `destructive` implique : corbeille, essai à blanc, confirmation.

**EX-5. Disponibilité = raison lisible, et l'action reste listée.** *(Proposition.)* `unavailable()` rend une phrase qui dit quoi faire d'abord ; une action étiquetée d'un module éteint reste dans le catalogue et se refuse en disant comment la rallumer. Raison : un agent trouve ce qu'il ne peut pas encore faire et sait comment le débloquer.

**EX-6 (PIL-9). Une action d'édition = un pas d'annulation, et l'identité d'un pas ne se déduit pas du contenu.** *(Proposition.)* À peser, à garder : un pas par action, un lot (`addActors`) est un pas, une action composée nomme son pas d'après l'action extérieure, le pas est nommé d'après l'action, `refuses` (une commande sans effet ne se pousse pas), tout-ou-rien pour un pas composé. À éviter, d'après la lecture : la fusion de pas par id de contenu (`transform:<id>`), qui fusionne, à la lecture du code (non exécuté), deux appels consécutifs d'un agent sur les mêmes objets (section 4.6) et que Trillion3D a dû contourner cas par cas avec `Date.now()`. À peser : la capture du contexte d'édition avant un point d'attente (`editContext`).

**EX-7 (PIL-9, PIL-4). Historique lisible et pilotable par commande.** *(Proposition.)* Chez Trillion3D : `history.list` (pas, action, acteurs, appliqué, horodatage, `limit`, `trimmed`), `history.undoTo {step}` (un seul passage dans le store, quel que soit le nombre de pas), `history.clear`. Proposition : un historique par document, plus un historique joint quand deux documents sont travaillés ensemble.

**EX-8. Le document est la vérité, le moteur en est la projection.** *(Proposition.)* Une action écrit le document par une fonction pure ; la projection vers le monde est un diff déclenché par le changement ; le résultat de l'action est lu dans le document. Un agent peut donc rejouer, comparer, valider et sauvegarder sans le moteur. À peser : les exceptions assumées (un glisser où l'objet mène), écrites.

**EX-9 (PIL-10). Deux formes d'actions longues et une annulation honnête.** *(Proposition.)* (a) démarrer et rendre un identifiant, avec `wait`, `list`, `cancel` ; (b) attente bornée qui rend l'état et dit « rappeler » plutôt qu'échouer. Proposition : garder les N dernières fins pour un agent en retard. Une annulation tardive n'est pas une erreur. Ce qui est déjà écrit reste. Proposition : le délai maximal d'une attente reste sous le délai du transport.

**EX-10 (PIL-4). Lire autant qu'agir, et rendre l'image comme une image.** *(Proposition.)* Instantané d'état (`editor.state`), requête sur le document (par chemin de propriété), schéma des champs, métriques, journal, capture. Une capture est un bloc image, pas du texte base64 ; elle exclut les aides d'édition et attend que ce qui charge soit posé.

**EX-11 (PIL-12). Événements.** *(Proposition.)* Trillion3D n'en pousse aucun vers l'agent : l'agent interroge. Son journal structuré (niveau, thème, source, détail) et l'écouteur interne `onAction` sont une base possible pour un flux d'événements abonnable. Proposition : chaque appel d'agent reste visible côté humain (journal, indicateur).

**EX-12 (PIL-9). Transports et sécurité par défaut.** *(Proposition.)* Loopback uniquement ; contrôle de `Host` (réassociation DNS) et d'`Origin` ; jeton à comparaison en temps constant ; messages à taille bornée ; jeton propre à chaque session d'éditeur pour les canaux secondaires. Trillion3D n'a **pas** de portées (lecture seule / édition / fichiers / destructif) ni de jeton obligatoire : PIL-9 vise des portées explicites et une authentification pour le distant (proposition à peser). Les indices de risque sont déjà là pour les alimenter.

**EX-13 (PIL-7). Découverte sans lire le code.** *(Proposition.)* `editor.listActions {prefix}`, `editor.state`, des `instructions` MCP qui nomment les deux premiers appels, un catalogue gardé quand aucun éditeur n'est connecté, des appels qui, sans éditeur, répondent exactement comment le lancer. À peser : un filtre ; le catalogue de Trillion3D pèse plusieurs centaines de Ko et ses descriptions sont longues ; certaines actions de lecture sont conçues pour économiser le contexte (`library.list` répond d'abord par des comptes).

**EX-14. Pas de rejeu aveugle après un basculement.** *(Proposition.)* Quand un relais perd son pont, seuls les appels en lecture seule sont rejoués ; un appel qui modifie reçoit une erreur qui dit de vérifier l'état. Proposition : retenir la règle, et la fonder sur le risque déclaré (EX-4), pas sur une liste.

**EX-15 (PIL-11). Parité vérifiée dans les deux sens, par la CI.** *(Proposition.)* Trillion3D ne vérifie que : nombre de descripteurs = nombre d'actions ; chaque clé de texte existe ; quelques menus nomment une action enregistrée. Il ne vérifie pas que chaque gestionnaire d'interface appelle une action, ni que chaque action a un accès. Proposition : aller plus loin que Trillion3D : échec si une commande manque dans une surface, ou si une action d'interface n'est reliée à aucune commande. À peser aussi : le test qui interdit les textes en dur, le test qui scanne source et documents pour les références interdites (le garde de la section 9.4 est l'exemple de forme), le test de grisure par raison.

**EX-16. Textes.** *(Proposition.)* Description écrite pour l'agent, en anglais, qui dit : unités, ce qui est renvoyé, « un pas d'annulation », effets de bord, quoi appeler ensuite. Titre séparé (clé), pour l'interface. Message d'erreur qui dit quoi corriger. Les listes de valeurs et leurs bornes viennent d'un schéma généré, pas d'une liste à la main (`engine.schema` généré depuis les tables du moteur).

**EX-17 (PIL-8). Déterminisme du rejeu.** *(Proposition.)* Trillion3D fabrique ses identifiants avec l'horloge et le hasard (`newId` : `Date.now()` en base 36 plus `Math.random()`) et certains ids de commande avec `Date.now()`. Aucune exportation de session en script de commandes n'a été trouvée. Proposition : comme la règle 3 vise le rejeu (PIL-8), pouvoir injecter la source des identifiants et du temps, et exporter une session.

**EX-18 (PIL-9). Essai à blanc général.** *(Proposition.)* Trillion3D n'a qu'un `dryRun` ciblé (la génération cloud, `cost.estimate`). PIL-9 le demande pour toute commande destructrice ; proposition : l'étendre.

**EX-19 (PIL-5). Pas de dépendance à une fenêtre.** *(Proposition.)* Dans Trillion3D tout passe par une page d'éditeur connectée, visible, au premier plan ; l'appel expire sinon (le navigateur suspend le dessin). C'est une contrainte du web, pas un modèle. Proposition : pouvoir exécuter le registre sans interface, sans surface d'affichage ni boucle de frame obligatoire.

**EX-20. Migration de format à la lecture, version explicite.** *(Proposition.)* Le niveau porte `format` et `version` (6) et se migre à la lecture. Le protocole page ↔ pont porte `PROTOCOL_VERSION`. Il n'y a pas de version d'action : À peser : comment un nom ou un schéma évolue sans casser un agent.

### 10.2 Questions

**Q-1. Même vocabulaire d'actions des deux côtés ?** Tranchée par DEC-060 : **non**. Trillion3D Desktop nomme ses actions lui-même (DEC-018). Une table de correspondance entre les actions de Desktop et celles de Trillion3D relève de l'export web, pas du moteur. L'exigence antérieure (DEC-054, T3D-7 : même nom et mêmes arguments quand une action existe des deux côtés, pour qu'un même agent pilote les deux éditeurs) est remplacée. Les arguments qui poussaient vers l'identité (même mainteneur, PIL-7) valent pour la découvrabilité de Desktop, non pour l'alignement avec Trillion3D.

**Q-2. Qui possède le vocabulaire ?** Tranchée avec Q-1 : Desktop. Reste à décider où se tient la table de correspondance de l'export et comment elle signale un nom présent d'un côté seulement (question d'export).

**Q-3. Conventions de données.** Trillion3D : mètres, degrés (Euler XYZ), y vers le haut, couleurs `#rrggbb`, chemins relatifs au projet, identifiants-chaînes. À peser par le design de Desktop pour ses propres arguments ; les conversions vers ces conventions se font à l'export (voir l'étude de l'export web, EX-2).

**Q-4. Format de projet et de scène.** Desktop n'a pas à ouvrir le `.scene.json` de Trillion3D ; produire ce format relève de l'export. Question restante : ce qu'un agent peut déplacer d'un éditeur à l'autre se traite à l'export, non dans le registre d'actions.

**Q-5. Un agent, deux serveurs.** Caduque comme exigence d'alignement (DEC-060) ; reste utile seulement comme précaution : un agent qui se connecte à deux serveurs doit savoir à quel éditeur il parle (champ d'identité dans l'état de l'éditeur de Desktop).

**Q-6. Capacités propres à un côté.** Le web n'a ni compilateur de modèles natif (il passe par la page WebAssembly ou le pont), ni accès libre au disque, ni mode sans fenêtre. Le natif n'a pas OPFS, WebMCP, ni les familles `image.*` d'un éditeur de pixels. Comment une action absente d'un côté se distingue-t-elle d'une action indisponible maintenant (`unavailable`) ? Faut-il un drapeau de capacité dans le catalogue ?

**Q-7. Taxonomie de risque et d'erreur commune.** Quelles classes de risque pour Desktop (Trillion3D en a cinq) ? `credits` a-t-il un sens pour Trillion3D Desktop ? ADS ajoute un `commitment` (`none`, `files`, `asset`, `remote`, `studio`, `credits`) à côté de `risk` ; le garder, le fusionner ? Les codes d'erreur stables : à définir par Desktop.

**Q-8. Événements.** Le web n'en pousse pas. Si Trillion3D Desktop pousse des événements (PIL-12), quel modèle d'abonnement ? Aucune obligation d'identité avec Trillion3D (DEC-060).

**Q-9. Actions longues et délais.** Le motif `wait` borné à 50 s et les états (`running`/`done`/`cancelled`/`failed`) de Trillion3D sont-ils une notion à peser dans le design de Desktop, avec ses propres noms ? Quel délai de transport ?

**Q-10. Historique.** Le modèle « une action = un pas, historique par document, geste = jeton » est conçu pour des éditions du document à la souris. Le registre de commandes de Trillion3D Desktop alimente aussi des command buffers ECS (règle 09, PIL-10) et des transactions d'éditeur : lesquelles des commandes sont annulables, et la sémantique de `history.list`/`undoTo` est-elle la même ?

**Q-11. Sécurité distante et portées.** Quelles portées, quelle authentification pour un accès non local ? Les indices de risque suffisent-ils à les définir ? Un jeton obligatoire dès que l'écoute n'est pas loopback ?

**Q-12. Taille du catalogue.** Environ 600 outils et 630 Ko de JSON dépassent ce qu'un agent peut garder en contexte. Exposer tout comme outils, ou une recherche d'outils/un chargement par domaine ? Comment éviter le piège de descriptions de plusieurs milliers de caractères (celle de `level.updateActor` énumère des dizaines de champs) tout en gardant le contexte nécessaire ?

**Q-13. Versions.** Comment un nom d'action, un schéma ou un format de résultat évolue-t-il ? Trillion3D n'a que la version du protocole et l'empreinte du catalogue ; rien par action.

**Q-14. UTCP.** Trillion3D n'a pas d'UTCP. Si Desktop dérive un manuel UTCP de ses descripteurs (règle 3), le web n'est pas concerné.

### 10.3 Ce que la décision de 2026-11-16 change à l'alignement des deux éditeurs

L'ancienne section demandait huit conditions pour qu'un même agent pilote indifféremment les deux éditeurs (noyau commun à noms et arguments identiques, même enveloppe, même découverte, mêmes conventions de données, même attente, déclaration de capacités, identification de l'éditeur, test de concordance). Elles supposaient l'alignement des noms, que DEC-060 retire. Ce qui subsiste, et ne dépend pas des noms :

1. Une **enveloppe de résultat** uniforme et des indices de risque, dans le design de Desktop (EX-2, EX-4).
2. Une **découverte** sans lire le code (EX-13).
3. Une **identification de l'éditeur** dans l'état, par précaution.
4. Une **déclaration de capacités** si le registre de Desktop distingue une action absente d'une action indisponible (Q-6).
5. Une **table de correspondance** Desktop ↔ Trillion3D, tenue par l'export web, avec son test de concordance.

---

## Ce qui vient de l'app de référence : ne se reprend pas (T3D-10)

Une part du vocabulaire des actions et des objets édités vient de l'app de référence, comme la disposition de l'éditeur (voir l'étude de l'interface). Ce que les audits de l'éditeur établissent ne se reprend pas dans Trillion3D Desktop (DEC-037, DEC-071, T3D-10) ; Trillion3D est en train de le renommer.

- **Établi** (classe 1) : les familles et objets `landscape`, `foliage` et `levelSequence` (audits du paysage, de la végétation et du séquenceur de l'éditeur, qui les comparent à l'éditeur de référence), ainsi que les noms de panneaux et de modes décrits dans l'étude de l'interface.
- **Origine à établir** (classe 2, des indices permis, T3D-9) : `level.*`, `actor` / `level.addActor`, `pawn`, `dataTable`, `physicsAsset`, `hlodLayer` ; les espèces d'acteurs `playerStart`, `springArm`, `bodyCapsule`, `cameraRail`, `cameraCrane`. Plusieurs sont des noms publics de l'app de référence, ce que le source ne dit pas lui-même ; le design n'en a de toute façon pas l'usage, puisque Desktop nomme ses actions lui-même (DEC-060).
- **Verbes et conventions** (`add`, `update`, `set`…) : génériques, pas de l'app de référence.
- **Du mainteneur** (classe 3, notions à peser, T3D-2) : le mécanisme (registre unique, une action égale un pas d'annulation, document comme vérité, porte qui ne lève jamais, pont, gardes de CI).

---

