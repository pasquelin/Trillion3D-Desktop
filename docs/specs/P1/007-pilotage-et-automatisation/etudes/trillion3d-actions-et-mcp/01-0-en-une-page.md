# Trillion3D : le modèle d'actions, l'historique et le pont MCP — partie 1/3
Index : [trillion3d-actions-et-mcp.md](../trillion3d-actions-et-mcp.md)

## 0. En une page

Trillion3D Editor est un éditeur de jeu qui tourne dans une page web, sur le moteur WebGPU Trillion3D. Son contrat tient en quatre phrases (`AGENTS.md`, `README.md`) :

1. Toute capacité est **une action** d'un registre unique (`src/core/actions/registry.ts`). Un bouton, un menu, un raccourci, un agent MCP, un agent WebMCP et un script appellent la même fonction, `runAction`.
2. Le **document** (une scène, fichier JSON validé par zod) est la vérité. La scène du moteur n'en est qu'une projection, refaite à chaque changement.
3. **Une action d'édition = un pas d'annulation.** Un glisser de poignée est un seul pas, grâce à un jeton de « geste ».
4. Un **pont Node** local (`bridge/`) relie un agent MCP (HTTP ou stdio) à la page de l'éditeur par une WebSocket. Le pont ne contient aucune logique d'éditeur : il relaie `tools/list` et `tools/call`.

Ordre de grandeur : environ 600 actions (587 à 601 selon le motif de comptage, section 2.1), 72 fichiers de déclaration, 952 fichiers de test. Le catalogue publié pèse plusieurs centaines de Ko de JSON (630 Ko pour l'instantané de 474 outils du 6 novembre).

Ce que Trillion3D ne fait pas, et que le design de Trillion3D Desktop pourrait viser (section 10, propositions) : résultats typés, codes d'erreur stables, événements poussés, essai à blanc général, portées de permission, parité vérifiée par CI dans les deux sens, mode sans fenêtre, rejeu déterministe, UTCP.

---

## 1. Le registre d'actions

### 1.1 Où et comment une action est déclarée

Le registre est `src/core/actions/registry.ts` (353 lignes). Une action se déclare par `defineAction({...})` dans un fichier `actions.ts` de sa fonctionnalité (`src/features/<domaine>/actions.ts`, parfois `*Actions.ts`). `src/core/actions/catalog.ts` importe chaque tableau d'actions (une cinquantaine de familles, `EDITOR_ACTIONS`, `LEVEL_ACTIONS`, `TERRAIN_ACTIONS`…) et les enregistre une fois au démarrage (`registerAllActions()`, appelé par `main.tsx`). Un nom déclaré deux fois lève une erreur au démarrage.

Champs d'une définition (`ActionDef`) :

| Champ | Rôle |
|-------|------|
| `name` | Nom anglais pointé `domaine.verbe`, ex. `level.addActor`. Nom d'outil MCP : points remplacés par `_` (`level_addActor`), car MCP n'accepte que `[a-zA-Z0-9_-]`. |
| `title` | Clé i18n du libellé affiché dans les menus et la palette de commandes (15 langues). |
| `description` | Anglais, écrite pour l'agent : ce que ça fait, ce que ça renvoie, quand l'utiliser. Souvent très longue (unités, champs acceptés, effets de bord). |
| `input` | Schéma zod. Il valide l'entrée à l'exécution et, converti par `z.toJSONSchema`, devient le `inputSchema` de l'outil MCP. Les `.describe()` des champs deviennent la documentation des arguments. |
| `risk` | `read`, `edit`, `files`, `destructive` ou `credits` (section 1.3). |
| `unavailable?` | Fonction qui renvoie `null` si l'action peut tourner maintenant, sinon la raison en anglais (`'no project is open'`). |
| `module?` | Étiquette de module moteur (`'physics'`, `'sky'`…), ou fonction de l'entrée qui renvoie les modules concernés (section 1.4). |
| `run` | `(input validé, source) => unknown`, synchrone ou asynchrone. |

Il n'y a **pas de schéma de sortie** : `run` renvoie `unknown`. Le résultat est décrit en prose dans `description` (« Returns its id », « Returns the table »). C'est la différence la plus nette avec PIL-1, qui demande un résultat typé.

Il n'y a pas non plus de champ « exemples », ni de version par action, ni de marque d'obsolescence (recherche d'un `deprecated` dans `core/`, `mcp/`, `bridge/` : rien).

### 1.2 Ce qui est dérivé de la déclaration

| Surface | Dérivation | Fichier |
|---------|-----------|---------|
| Outil MCP | `toolDescriptors()` : `name` (points → `_`), `description` + suffixe ` [risk: …]`, `inputSchema` (JSON Schema), 4 annotations | `registry.ts` |
| Outil WebMCP | Même descripteur, plus `title` (anglais) et deux annotations propres | `src/mcp/webmcp.ts` |
| `window.trillion3d.listActions()` et `editor.listActions` | Liste nom, description, risque (filtre `prefix`) | `webmcp.ts`, `features/editor/actions.ts` |
| Entrées de menu et bouton | Une entrée de menu nomme `action: 'level.addActor'` et son `input` ; le libellé vient de `title` ; la grisure vient de `unavailable()` (`entryUnavailable` dans `features/shell/menuRunner.ts`) | `features/shell/menus.ts`, `menuRunner.ts` |
| Journal de sortie | Un écouteur `onAction` écrit une ligne par appel venu de `mcp` ou `webmcp` (`main.tsx`) ; la ligne du journal affiche `t(action.title)` | `main.tsx`, `features/log/ActivityListMessage.tsx` |
| Documentation | La page Réglages › Point d'entrée (MCP) affiche le nombre d'actions (`allActions().length`) et la commande de connexion ; l'action `copyActions` copie toutes les lignes `nom [risque] — description` dans le presse-papiers | `features/settings/McpSettings.tsx`, `features/shell/commands.ts` |

Mise en cache : les ~150+ schémas zod passent par `z.toJSONSchema` une seule fois ; la liste est reconstruite seulement après un `registerActions` (`descriptors = null`).

Ce qui n'est **pas** dérivé : les formulaires des réglages moteur. Ils viennent d'un schéma généré à part, `public/engine/schema.json`, produit par `pnpm engine:schema` (`scripts/engine-schema.ts`) à partir des tables du moteur (52 familles, plus de 1 800 réglages, les champs des objets, les modules). L'action `engine.schema` le sert aux agents. La règle d'`AGENTS.md` : les formulaires puisent dans ce fichier, jamais dans une liste écrite à la main.

Annotations MCP (`toolDescriptors`) : `readOnlyHint` = `risk === 'read'` ; `destructiveHint` = `risk === 'destructive'` ; `idempotentHint` = `risk === 'read'` ; `openWorldHint` = `risk === 'credits'`.

### 1.3 Les cinq risques

| Risque | Sens (commentaire du code) |
|--------|----------------------------|
| `read` | Ne laisse rien derrière soi, appelable à volonté. |
| `edit` | Changement annulable des documents ouverts (⌘Z l'atteint). |
| `files` | Écrit des fichiers du projet (créer, enregistrer, importer). Rien n'est perdu. |
| `destructive` | Supprime ou écrase des fichiers du projet. Les fichiers supprimés vont dans `.trash/`. |
| `credits` | Dépense sur un compte cloud (une génération). Le coût n'est pas rendu. |

Une règle testée : toute action dont l'entrée contient `saveFirst` ou `discardUnsaved` (elle peut enregistrer ou abandonner du travail) vaut au moins `files` (`catalog.test.ts`).

Incohérences repérées à la lecture (utiles comme pièges) : `editor.clearLog` et `play.timeDilation` sont `read` alors qu'elles changent un état ; `history.clear` est `edit` alors que sa description dit qu'elle ne peut pas être annulée ; `task.cancelLocalTask` est `edit`. Le risque est donc un jugement humain, sans test qui le recoupe avec l'effet réel.

### 1.4 Étiquettes de module

Le moteur est découpé en modules (`sky`, `stats`, `physics`, `particles`, `terrain`, plus `animation`, `audio`, `effects`, `foliage` suivis par leur nom). Un projet peut éteindre un module (`.project.json`, clé `modules`, seuls les éteints y figurent). `ActionDef.module` marque l'action (ou, par fonction de l'entrée, ce que l'entrée touche : `level.addActor` d'un acteur de sorte particules relève du module particules).

Comportement : l'action **reste listée** (l'agent la trouve) mais est **refusée** à l'exécution, avec une phrase qui dit quel module est éteint et comment le rallumer : `modules.set { "name": "…", "enabled": true }` (`features/modules/moduleOff.ts`, `moduleOffSaid`). Le helper `ofModule(name, defs)` étiquette une famille entière. Les menus, panneaux et lignes de formulaire d'un module éteint disparaissent ou se grisent par le même mécanisme (`menusByTab.test.ts`).

### 1.5 Disponibilité

`unavailable()` est la seule porte de précondition (projet ouvert, scène ouverte, viewport prêt, jeu en cours). Les menus la lisent pour griser une ligne, `settle` la lit avant de valider l'entrée. Les helpers `noProject`, `noLevel`, `noScene`, `noViewport`, `notPlaying` sont réutilisés partout. Une action absente du catalogue mais citée par un menu est grisée avec « pas encore construit » (`menus.notBuilt`, `entryUnavailable`).

---

## 2. Inventaire et vocabulaire

### 2.1 Comptage

Deux mesures, aucune exacte :

- **Source du 2026-11-16, méthode de comptage** (dernier commit lu de l'éditeur `c44c2e38`) : on cherche, dans `src/features` et `src/core`, hors fichiers de test, les lignes qui ne contiennent qu'un champ `name:` suivi d'un nom pointé entre apostrophes (lettres seulement), puis on retire les doublons. Avec un motif qui accepte un nombre quelconque de segments (`domaine.verbe` et `domaine.famille.verbe`), le compte est de **601 noms distincts** (92 `image.*`, 45 `level.*`). Avec un motif strict à **deux segments** seulement (`domaine.verbe`), le compte est de **587** : l'écart de 14 est exactement les quatorze noms à trois segments `imageFilter.filters.*` (filtres d'image : bruit, flou, relief, etc.), relevés par différence des deux listes. Le relecteur indépendant a compté 587 par le motif strict ; les deux chiffres sont donc reproductibles et ne se contredisent pas. Aucun des deux n'a été confronté au catalogue exécuté `[à vérifier]`. La relecture de l'étude compte 621 actions, dont 96 `image.*` et 46 `level.*` ; je n'ai pas pu reproduire ce chiffre (un motif plus large, qui ajoute les noms des fichiers de test, donne 622 noms mais y mêle des noms de fixtures, ex. `test.*`). L'écart de 20 vient donc de la méthode de comptage, pas d'un fait établi. Le motif manque les actions dont le nom est construit, et il n'est pas contrôlé par l'exécution du catalogue. `defineAction` apparaît 668 fois hors tests. Ordre de grandeur retenu dans toute l'étude : **environ 600 actions** (587 au motif à deux segments, 601 au motif large ; le 621 de la relecture, non reproduit, est écarté) ; ne pas citer un de ces chiffres sans sa méthode.
- **Cache du pont, 2026-11-06** (`bridge/.cache/tools.json`, 474 outils, périmé) : risques `read` 174, `edit` 220, `files` 72, `destructive` 7, `credits` 1.

Croissance : l'audit du 5 novembre compte 66 actions web contre 310 côté AI Desktop Studio (ADS, éditeur bureau frère). Le 6 novembre : 474. Le 16 : environ 600. Le catalogue a doublé en dix jours.

### 2.2 Familles (comptage du source, ordre décroissant ; les nombres valent à quelques unités près, voir 2.1)

| Famille | Nb | Exemples |
|---------|---:|----------|
| `image.*` | 92 | éditeur d'images (calques, retouches) |
| `levelSequence.*` | 52 | séquences de plans (pistes, clés, caméras) |
| `terrain.*` | 47 | `terrain.create`, `terrain.sculpt`, `terrain.paint`, `terrain.heightAt` |
| `level.*` | 45 | `level.addActor`, `level.addActors`, `level.updateActor`, `level.setTransform`, `level.find`, `level.get`, `level.undo`, `level.save` |
| `viewport.*` | 29 | `viewport.screenshot`, `viewport.setCamera`, `viewport.frame`, `viewport.setViewMode` |
| `material.*`, `foliage.*` | 28 chacune | graphes de matière ; plantes et herbe |
| `character.*` | 25 | mouvements, retargeting |
| `gui.*`, `compile.*` | 21 chacune | interfaces de jeu ; compilation de modèles (`compile.model`, `compile.wait`, `compile.cancel`) |
| `editor.*` | 15 | `editor.state`, `editor.listActions`, `editor.readLog`, `editor.showPanel`, `editor.setMode` |
| `imageFilter.*`, `files.*` | 14 chacune | `files.list`, `files.write`, `files.delete`, `files.move` |
| `project.*`, `particleSystem.*`, `dataTable.*` | 13 chacune | `project.create`, `project.open`, `project.exportZip` |
| `audio.*`, `skybox.*`, `engine.*` | 11-12 | `engine.schema`, `engine.getSettings`, `engine.setSettings`, `engine.setActorFields`, `engine.metrics` |
| `play.*`, `content.*` | 10 | `play.start`, `play.stop`, `play.pause`, `play.step`, `play.state`, `play.screenshot` |
| `animationGraph.*` | 7 | |
| `model.*`, `inputMap.*`, `generator.*`, `accounts.*` | 6 | |
| `hlodLayer.*` | 5 | |
| `physicsAsset.*`, `script.*` | 4 | |
| 3 actions | | `sound.*`, `pawn.*`, `models.*`, `job.*`, `history.*` |
| 1 à 2 | | `modules.*`, `export.*`, `details.*`, `cloud.*`, `animation.*`, `tasks.list`, `task.*`, `library.list`, `cost.estimate`, `jobs.list`, `code.*`, `camera.*` |

Un domaine = un fichier (ou deux). Les domaines suivent les **documents et les panneaux** de l'éditeur : scène (`level`), matière, séquence, interface, table de données, particules, ciel, etc. Il n'existe pas de domaine `entity` ou `component` : l'unité éditée s'appelle un **acteur** (`level.addActor`, `kind` parmi `mesh`, `light`, `camera`, `group`, `springArm`, `cameraRail`, `cameraCrane`, `bodyCapsule`, `playerStart`, `trigger`, `model`, `constraint`, `particleEffect`, `ambientSound`, `audioVolume`, `sequencePlayer`), avec des composants (`level.addComponent`, `level.updateComponent`).

### 2.3 Convention de nommage

- `domaine.verbe`, deux segments, domaine en minuscule, verbe en camelCase : `level.addActor`, `viewport.setViewMode`, `compile.setObjectSettings`.
- Verbes récurrents : `add`, `update`, `remove`, `set`, `get`, `list`, `find`, `select`, `open`, `create`, `save`, `saveAs`, `delete`, `move`, `rename`, `import`, `export`, `wait`, `cancel`, `undo`, `redo`, `screenshot`, `state`.
- `add` / `update` / `remove` portent sur une collection d'un document (`level.addActor`) ; `set` pose une valeur nommée (`viewport.setTool`, `engine.setSettings`) ; les variantes en lot ont un `s` (`level.addActors`, `level.removeActors`) ou prennent `ids` au lieu de `id`.
- Lecture : `list` (énumérer), `get` (un élément entier), `find` (chercher), `state` (instantané d'un sous-système : `editor.state`, `play.state`), `info`, `schema`.
- Un domaine peut contenir ses propres `undo`/`redo`/`save` quand le document a son historique (`dataTable.undo`, `hlodLayer.undo`, `hlodLayer.save`).
- Incohérences : `tasks.list` / `task.wait` ; `jobs.list` / `job.*` ; `models.*` / `model.*` ; `project.exportZip` déclaré dans `features/content` ; `content.*` et `files.*` voisins. Le singulier/pluriel n'est pas une règle.
- Les noms et les descriptions sont en anglais ; l'interface est en 15 langues ; ce qu'un agent lit est en anglais (`AGENTS.md`, conventions de code).

**Provenance du vocabulaire.** Trois classes (`docs/regles/11-trillion3d.md`). (1) **Établi venu de l'app de référence** : `landscape`, `foliage` et `levelSequence`, dont les audits de l'éditeur comparent le mode ou le document, fonction par fonction, à « l'éditeur de référence » en citant les dossiers du source de l'app de référence (même constat dans l'étude de l'interface et celle du terrain) ; ces noms ne se reprennent pas (DEC-037, DEC-071, T3D-10). (2) **Origine à établir** : `level.*` (niveau), `actor` (acteur), `pawn` (pion), `dataTable`, `physicsAsset`, `hlodLayer` et les espèces d'acteurs ; l'`AGENTS.md` de l'éditeur demande « mêmes panneaux, mêmes noms, mêmes raccourcis » qu'un éditeur professionnel sans nommer de l'app de référence, et plusieurs de ces mots sont aussi des noms publics de l'app de référence, mais aucun commentaire ni audit ne rattache ces noms-là à lui : des indices permis, à mesurer (T3D-9), et de toute façon Desktop nomme ses actions lui-même (DEC-060). (3) **Du mainteneur** : le **mécanisme** (registre, pas d'annulation, porte, document), une notion à peser (T3D-2). Trillion3D est en train de renommer ce vocabulaire ; voir « Ce qui vient de l'app de référence » plus bas.

### 2.4 Inventaire des besoins, avec les noms de la cible

Cette table est un **inventaire de besoins**, pas une liste de noms à reprendre : Trillion3D Desktop nomme ses actions lui-même (DEC-018, DEC-060). Les familles qui n'ont de sens que dans l'éditeur web (`image.*`, `gui.*`, `levelSequence.*`, `compile.*` côté page, `accounts.*`, `cloud.*`, `generator.*`) ne se reprennent pas telles quelles. Le noyau de besoins qui compte pour un moteur natif, avec les noms qu'ils ont chez Trillion3D :

| Besoin | Actions Trillion3D (noms de la cible, non repris) |
|--------|--------------------|
| Découverte | `editor.listActions {prefix}`, `editor.state`, `editor.help` |
| Projet | `project.list/templates/create/open/close/info/update/rename/delete/exportZip/importZip` |
| Scène | `level.create/open/save/saveAs/get/find/check/actorSchema/updateSettings` |
| Entités | `level.addActor(s)`, `updateActor`, `removeActors`, `duplicate`, `copy/cut/paste`, `group/ungroup`, `reparent`, `reorder`, `setTransform`, `addComponent`, `updateComponent`, `removeComponent` |
| Sélection | `level.select`, `selectAll`, `deselect`, `selectChildren`, `selectSameKind`, `selectUsing` |
| Historique | `level.undo/redo`, `history.list/undoTo/clear` |
| Fichiers | `files.list/read/write/mkdir/move/rename/copy/delete/restore/emptyTrash/import/info/open/reveal` |
| Réglages moteur | `engine.schema/getSettings/setSettings/setQuality/quality/benchmark/setActorFields/debug/metrics` |
| Vue | `viewport.screenshot/setCamera/getCamera/frame/setViewMode/setTool/setShowFlags` |
| Jeu | `play.start/stop/restart/pause/resume/step/timeDilation/state/screenshot` |
| Journal | `editor.readLog`, `editor.clearLog` |
| Tâches | `tasks.list`, `task.wait`, `task.cancelLocalTask` |
| Export | `export.game`, `project.exportZip` |

---

## 3. Exécution d'une action

### 3.1 Les portes

| Fonction | Usage |
|----------|-------|
| `runAction(name, input, source?, gesture?)` | La porte. Renvoie toujours une promesse de `ActionResult`, ne lève jamais. |
| `act(name, input, source)` | `runAction` sans attendre : pour un gestionnaire de clic. |
| `runPart(name, input, source)` | Une action qui en appelle une autre après son premier `await` : renvoie les données, **lève** le refus, pour que le résultat de l'appelante le dise une seule fois. |
| `runQuietly(name, input)` | Pour un appelant qui montre lui-même le refus : jamais une ligne du journal. |

La **source** est `'ui' | 'menu' | 'shortcut' | 'mcp' | 'webmcp'`. Le commentaire dit qu'« une action ne se comporte jamais différemment » selon la source ; la source sert au journal et aux règles de confirmation. En pratique, quelques actions la lisent : `editor.help` ouvre la page pour une personne et renvoie l'URL pour un agent ; `history.undoTo` n'ouvre le panneau que pour une personne. La règle est donc douce, pas garantie.

### 3.2 Pipeline (`settle`, dans l'ordre)

1. L'action existe ? Sinon `{ok:false, error:"No action named X. Call editor.listActions."}`.
2. `unavailable()` → si une raison : refus avec cette raison.
3. Action non `read` appelée dans un geste qu'un ⌘Z a annulé : **réponse `{done:true}` sans exécuter** (le reste d'un glisser annulé ne s'écrit nulle part).
4. Validation zod : `safeParse(input ?? {})` ; en échec, `z.prettifyError(...)` comme message.
5. Modules : `refusalOfModules(...)` sur les modules de l'action ou de son entrée.
6. Exécution de `run` dans le contexte de geste (`inEditGesture`) et d'« action en cours » (`asRunning`).
7. Résultat : `{ok:true, data}` ; une valeur `undefined` devient `{done:true}` ; **`null` reste `null`** (« null est une réponse »).
8. Exception : `GestureCancelled` → `{done:true}` ; toute autre → `{ok:false, error: messageOf(error)}`.
9. Un événement `{name, source, result, at}` est émis à chaque écouteur `onAction`.

### 3.3 Forme du résultat et des erreurs

```
ActionResult = { ok: true, data: unknown }
             | { ok: false, error: string, toPerson?: readonly string[] }
```

- `error` : une phrase anglaise pour l'agent, qui dit quoi corriger (« Give id or ids », « No actor with id X », le module éteint et comment le rallumer).
- `toPerson` : pour une personne, les lignes du Journal de sortie dans sa langue (`RefusalForPerson`). Il est retiré avant l'envoi à un agent (`webmcp.ts`, `bridge`).
- **Aucun code d'erreur stable.** Un agent doit lire la phrase. Seules quelques familles ont des codes dans leurs données (les générations cloud : `error`, `code`, `reason` dans `jobs.list`).
- Une personne qui déclenche une action refusée voit la raison au journal (`sayRefusal`), une fois par geste pour ne pas répéter ; un agent ne reçoit que la réponse.
- La sérialisation d'un résultat est protégée (`encodeResult`) : un cycle ou un BigInt devient un refus, jamais un silence.

### 3.4 Application au document et projection

Une action d'édition ne touche pas le moteur. Elle appelle `editLevel(id, change)` (`src/stores/level.ts`) avec une fonction **pure** `Level → Level` (`src/model/edits.ts` : `addActors`, `patchActor`, `setTransforms`, `reparent`…). Le store zustand reçoit le nouveau niveau ; le viewport, abonné au store (`useLevelStore.subscribe`, `features/viewport/useViewport.ts`), appelle `viewport.sync(level, selection)` ; `createLevelSync` (`src/runtime/levelSync.ts`) compare avec ses entrées et applique le plus petit changement au monde du moteur (section 5). Le résultat que l'action renvoie est lu **dans le document après l'édition** (`level.addActor` renvoie `summary(actorById(level, id))`), jamais dans le moteur.

Les éditions pures valident : `patchedActor` fusionne un patch sur l'acteur, vérifie contre le schéma et lève si l'acteur serait invalide (« une édition ne peut pas laisser un acteur invalide »). Les objets imbriqués fusionnent d'un niveau (`engine` de deux) ; un champ imbriqué mis à `null` est effacé.

### 3.5 Actions composées

- Un lot est une action : `level.addActors` (jusqu'à 500 acteurs) est un seul pas.
- Une action qui en appelle une autre : `runPart`. L'action la plus extérieure nomme le pas d'annulation (section 4).
- Une action qui lit avant d'écrire (un fichier de document) capture son contexte avant le premier `await` avec `editContext()` et y réécrit après, sinon le geste et le nom du pas seraient perdus.

### 3.6 Actions longues

Deux motifs, les deux avec un identifiant :

- **Démarrer et suivre** : `compile.model {path, options, place, runner}` rend la main aussitôt avec l'identifiant du travail ; `compile.wait`, `compile.jobs`, `compile.cancel`, `compile.retry` suivent. Même forme pour les générations cloud (`generator.submit` → `job.waitForCloudGeneration`, `job.cancelCloudGeneration`, `jobs.list`).
- **Attente bornée qui n'est pas un échec** : `task.wait {taskId, seconds}` attend au plus 50 s puis répond l'état (`running` avec `ratio` : rappeler ; `done` avec `result` ; `cancelled` ; `failed` avec `error`). `skybox.export` répond en 50 s au plus, sinon `{taskId}`. Les 20 dernières fins de tâches sont gardées (`ENDINGS_KEPT`) pour qu'un agent qui revient tard obtienne une réponse et non « tâche inconnue ».

Délais : le pont garde un appel 60 s (`CALL_TIMEOUT_MS`) ; aucune attente d'action ne dépasse 50 s (`CALL_WAIT_SECONDS = 60 − 10`) ; `T3D_CALL_TIMEOUT_MS` peut seulement **allonger** la durée, sinon les attentes seraient coupées (le pont le dit au démarrage).

Annulation : `task.cancelLocalTask {taskId}` répond `{stopped:true}` ou `{stopped:false}` (« une annulation tardive, pas un échec ») ; ce qui est déjà écrit reste. `job.cancelCloudGeneration` refuse quand le nuage a fini et que les fichiers sont en cours de rangement (« trop tard »). Une page qui se ferme annule ses travaux de compilation.

### 3.7 Concurrence

Il n'y a pas de file d'actions : plusieurs appels peuvent être en vol (`inFlight`). Garde-fous : un appel d'agent non `read` attend la fin d'un geste de personne qui a déjà écrit (glisser, champ en saisie), 3 s au plus, pour ne pas s'insérer au milieu (section 4) ; une page ne sert qu'un pont à la fois (section 6) ; la compilation native tourne un travail à la fois.

---

## 4. Historique : une action = un pas

### 4.1 Mécanique de base (`src/core/history.ts`, `historySteps.ts`)

L'historique est une pile de **commandes** :

```
Command<S> = { id, apply, revert, refuses?, failed?, discard?, canRevert?, hold?, relative?, parts? }
History<S> = { past, future, dropped }
```

- Fonctions pures : `run`, `undo`, `redo`, `runCoalescing`, `composed`, `replaceField`, `forget`, `discardLast`, `jumpTo`, `cleared`. Limite : `HISTORY_LIMIT = 100` pas par document.
- `refuses(state)` : une commande qui ne change rien n'est pas poussée (« une annulation qui ne fait rien est un ⌘Z qu'on regarde ne rien faire »).
- `failed()` : un `apply` ou un `revert` qui n'a pas pu faire ce qu'il enregistre laisse l'état intact ; un pas qu'on ne peut pas défaire reste fait et emporte avec lui tous les pas en dessous (la pile ne ment pas).
- `dropped` : la dernière commande tombée au-delà de la limite. Sert à `markOf` : « document propre » se compare par **identité** de la commande où l'on se trouve, jamais par un compteur ; défaire jusqu'à l'état du fichier rend le document propre.
- Le niveau stocke pour chaque pas `before` (l'objet `Level` précédent, immuable, partageant sa structure) et `after` : `levelEdit` n'est pas un instantané coûteux. Les moteurs lourds (calques d'image) utilisent des commandes avec `canRevert`, `hold`, `discard` pour borner la mémoire ; l'en-tête dit « commande plutôt qu'instantané : une pile de calques 4K interdit de photographier l'état ».

### 4.2 Un historique par document

Il n'y a pas un historique global : la scène, un modèle ouvert comme scène, un pion, une matière, une interface, un système de particules, une séquence, une carte de commandes, un graphe d'animation, une table de données, un son ont chacun le leur (`features/history/historySources.ts`, `FAMILIES` tirées de `DOCUMENT_KIND_SPECS`). `createKeyedHistory` offre `undo/redo/jump/clear/merges/pushed/forget` par clé de document.

Cas particulier : une scène et la séquence ouverte dessus partagent **un seul ⌘Z** (`features/sequencer/jointHistory.ts`) : on défait le pas le plus récent des deux ; les pas sont horodatés au passage ; `history` dit lequel a bougé.

### 4.2 bis Pas nommés d'après l'action

Le panneau d'historique nomme chaque pas d'après l'action qui l'a poussé : `actionInProgress()` renvoie l'action dont le `run` est sur la pile (la plus extérieure), sinon la dernière action `edit` encore en attente de sa réponse (cas d'une écriture après un `await`). Un pas sans action (glisser de poignée, trait de pinceau) est nommé d'après l'opération que dit son id (`historyLabels.ts`, `OPERATION_TITLES`). `history.list` rend ces pas à un agent : `step`, `action`, `actors` (par nom), `applied`, `at`, plus `limit` et `trimmed` (des pas anciens sont tombés).

### 4.3 Regroupement de pas : les gestes

Principe (`src/core/gesture.ts`, repris d'ADS) : les pas d'un même geste sont une entrée, deux gestes sont deux. Ici, un champ édite par une **action** qui peut écrire après un `await` pendant qu'un agent agit, donc le geste est un **jeton** (`EditGesture`, un entier) que les éditions portent ; un store ne fusionne un pas que dans le précédent s'il porte le même jeton. Une édition sans jeton est son propre pas.

- `beginEditGesture` / `endEditGesture` : un champ tenu (glisser d'un nombre, saisie).
- `act(...)` passe automatiquement le jeton tenu d'une **personne** à l'action ; un agent n'en a aucun (`defaultGesture`).
- `ownGesture` : un interrupteur est son propre geste, sinon deux bascules d'affilée fusionneraient.
- `inNamedGesture(name, ...)` : le geste qu'un id de commande nomme (`move:<acteur>:12`), pour que l'enregistrement automatique de clés d'une séquence tienne un glisser pour un seul pas.
- `composed(id, parts)` : plusieurs commandes comme un seul pas, appliquées dans l'ordre, défaites en ordre inverse, **tout ou rien** (`canRevert` demandé à chaque partie avant d'en défaire une) ; refusé seulement si **toutes** les parties refusent.
- `runCoalescing` : fusionne deux commandes consécutives de même `id` si toutes deux sont « simples » (ni `canRevert`, ni `hold`, ni `discard`, ni `parts`, ni `relative`). L'entrée garde le `revert` de la première et l'`apply` de la dernière, ce qui n'est exact que si les deux posent des **valeurs absolues**. D'où `fieldsId(label, patch)` : l'id contient les champs posés (une taille fusionnée dans le texte tapé revenait sans le texte au rétablissement) et `relative: true` pour un pas relatif (une rotation d'un quart de tour : deux sont deux pas).
- `commandId(label, ids)` donne le format unique des ids, parce qu'un id qui dérive d'un caractère casserait la fusion en silence (un glisser coûterait un ⌘Z par image).

### 4.4 Agent et personne

- Un appel d'agent non `read` demandé **au milieu** d'un glisser attend sa fin (`heldGestureEnded`, 3 s au plus, `WAIT_FOR_GESTURE_MS`) : son pas à lui s'écrit après, le glisser reste un seul pas. Un agent qui ne fait que lire n'attend jamais. Une attente qui a expiré sur un geste ne se refait pas à chaque appel (`waitedOut`).
- Un ⌘Z au milieu d'un glisser le ferme comme le pas qu'il est, le défait entier, et **ce que le glisser écrit ensuite n'atterrit nulle part** (`cancelHeldGesture` ; la réponse est `{done:true}` sans exécution, étape 3 du pipeline).

### 4.5 Ce qui n'est pas annulable

- Les actions `files`, `destructive`, `credits` : écritures, enregistrements, imports, suppressions. Les suppressions vont dans `.trash/<date>/…` et `files.restore` les rend ; `files.emptyTrash` efface pour de bon. Pas de ⌘Z pour un fichier.
- `history.clear` (« ne peut pas elle-même être annulée »).
- La sélection, les axes verrouillés, l'état de vue, les modes, le Play : état de session, hors fichier, hors historique (`lockedAxes` : « session state, in no file, no undo »).
- Une dépense de crédits.
- Le contenu qu'un pas a perdu au-delà de 100 pas ou du budget mémoire.

### 4.6 Constat de lecture : « une action = un pas » n'est pas garanti

**Lu, non exécuté.** La fusion de pas d'annulation par identifiant de contenu a été relue dans le code, puis confirmée par une seconde lecture indépendante ; aucun test lu ne la couvre et rien n'a été lancé. Le mécanisme, de bout en bout :

- Toute édition de niveau passe par une fonction commune (`editLevel`, `stores/level.ts`) qui reçoit un identifiant de commande, dérivé du contenu (pour le déplacement : « transform » suivi des identifiants des acteurs touchés, sans les valeurs). Elle demande à l'historique s'il faut fusionner (`merges`, `core/historySteps.ts`), en lui disant que ce magasin fusionne par identifiant.
- Hors de tout geste (cas d'un agent, qui n'en porte aucun, § 4.3), la réponse est « oui » dès que le pas précédent n'a pas été poussé dans un geste : or un pas poussé hors geste laisse justement cette trace à vide. La fusion elle-même (`runCoalescing`, `core/history.ts`) a lieu si la dernière commande de la pile a le **même identifiant** et que les deux commandes sont « simples ».
- Les actions de niveau fabriquent donc leur identifiant : le déplacement l'écrit d'après les acteurs (`features/level/actions.ts`, vers la ligne 385), alors que la duplication et le réordonnancement y ajoutent l'heure (`duplicate:` et `reorder:` suivis de `Date.now()`, vers les lignes 439 et 474) : ces deux-là ne fusionnent jamais, celle du déplacement le peut.

**Conséquence.** Deux actions consécutives d'un agent sur les **mêmes objets** (par exemple deux déplacements de la même sélection) peuvent fusionner en **un seul pas d'annulation** : un seul retour en arrière défait les deux. La promesse du titre de la section (une action, un pas) tient donc par construction pour les actions qui s'identifient par l'heure et pas pour celles qui s'identifient par leur contenu. Les valeurs sont absolues, donc le résultat reste exact ; c'est la granularité de l'historique qui trompe l'agent et la personne.

**Difficulté que le design `commandes.md` traite (T3D-4)** : symptôme, un agent qui enchaîne deux actions sur les mêmes objets ne peut défaire que les deux ensemble ; cause, l'identité d'un pas se déduit d'un identifiant de contenu au lieu d'être celle de l'appel ; correction trouvée dans Trillion3D, au cas par cas, une heure ajoutée à l'identifiant (`duplicate`, `reorder`), ce qui est un contournement et non une règle. Voir `EX-6`.

---

## 5. Le document comme vérité

- **Le fichier de niveau** : `Scenes/Main.scene.json`, schéma zod `Level` dans `src/model/level.ts` (1 336 lignes, « la source unique de vérité que l'éditeur, le mode jeu, l'export et chaque agent IA lisent et écrivent »). Format `t3d-level`, `LEVEL_VERSION = 6`, migrations à la lecture (`upgradedLevel`, `levelUpgrade.ts`) : une scène ancienne se joue comme elle était écrite. Unités : mètres, degrés (Euler XYZ), secondes, couleurs `#rrggbb`, y vers le haut. Le niveau est du JSON simple : il s'enregistre, se compare, se valide et voyage.
- **Le projet** : un dossier avec `.project.json` à la racine et un dossier par rôle (`Scenes`, `Scripts`, `Images`, `Models`…) marqué par un fichier de rôle ; même disposition que l'éditeur frère ADS. La même arborescence existe dans OPFS, un dossier du disque, un zip. Les chemins n'ont pas de `/` initial (`Scenes/Main.scene.json`).
- **Les autres documents** (matière, séquence, interface, particules, table, ciel…) sont chacun un fichier JSON avec son schéma et ses pures éditions.
- **Propre ou modifié** : `savedMark` (la commande où le fichier a été écrit) comparée à `markOf(history)`.
- **La projection** : `createLevelSync` (`src/runtime/levelSync.ts`) tient une `Map` d'entrées `{actor, object, own material, shape, transform, building, turn, …}`. À chaque sync : un acteur ajouté est construit, un déplacé est déplacé, un retiré est enlevé (`leaveForGood`, ressources libérées après la prochaine image du monde), un édité est redessiné selon `drawnChange` (valeurs écrites en place, nouvelle géométrie ou matière posée, ou nouvel objet à la place de l'ancien, l'ancien dessiné jusqu'à ce que le nouveau le soit). Ce que le moteur dessine est donc un **résultat**, pas une donnée : on peut le jeter et le refaire.
- **Le jeu** (mode Play et export) refait la même chose par un sync unique depuis le document (`runtime/build.ts`, `runtime/game.ts`).
- **Exceptions assumées** : pendant un glisser de gizmo, l'objet du moteur mène et le document suit (`held`) ; les aides visuelles (grille, contour, poignées) n'existent que dans le viewport, jamais dans le document.
- **Réglages moteur** : écrits par les surfaces du moteur (`world.<membre> = {champ: valeur}`, `world.quality`, `world.modules`), fusionnés projet + scène par `src/engine/engineSettings.ts`, validés contre le schéma généré.
- **Conséquence pour les agents** : tout se lit par une lecture du document (`level.get`, `level.find`, `level.actorSchema`), pas en interrogeant le moteur ; seules les images et les métriques lisent le moteur.

---

