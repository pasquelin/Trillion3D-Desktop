# Trillion3D : le modèle d'actions, l'historique et le pont MCP

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> Référence d'étude pour la règle n°3 de Trillion3D Desktop (`docs/regles/09-tout-pilotable.md`, PIL-1 à PIL-12).
> Source : `Trillion3D-Editor/`, lu en lecture seule le 2026-11-16.
> Ce document décrit ce que Trillion3D fait. Il ne propose pas d'architecture pour Trillion3D Desktop : la section 10 ne pose que des exigences (`EX-n`) et des questions (`Q-n`).
> `[à vérifier]` marque ce qui n'a pas été lu ou confirmé (section 11).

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

**Provenance du vocabulaire.** Trois classes (`docs/regles/11-trillion3d.md`). (1) **Établi venu d'Unreal** : `landscape`, `foliage` et `levelSequence`, dont les audits de l'éditeur comparent le mode ou le document, fonction par fonction, à « l'éditeur de référence » en citant les dossiers du source d'Unreal (même constat dans l'étude de l'interface et celle du terrain) ; ces noms ne se reprennent pas (DEC-037, DEC-071, T3D-10). (2) **Origine à établir** : `level.*` (niveau), `actor` (acteur), `pawn` (pion), `dataTable`, `physicsAsset`, `hlodLayer` et les espèces d'acteurs ; l'`AGENTS.md` de l'éditeur demande « mêmes panneaux, mêmes noms, mêmes raccourcis » qu'un éditeur professionnel sans nommer Unreal, et plusieurs de ces mots sont aussi des noms publics d'Unreal, mais aucun commentaire ni audit ne rattache ces noms-là à lui : des indices permis, à mesurer (T3D-9), et de toute façon Desktop nomme ses actions lui-même (DEC-060). (3) **Du mainteneur** : le **mécanisme** (registre, pas d'annulation, porte, document), une notion à peser (T3D-2). Trillion3D est en train de renommer ce vocabulaire ; voir « Ce qui vient d'Unreal » plus bas.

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

Ces points ne dictent aucune architecture. Chaque `EX` est une **proposition de l'agent lecteur** : elle dit ce qu'on pourrait viser et pourquoi, avec la référence PIL quand elle existe, et le design la pèse. Chaque `Q` est une décision à prendre dans `docs/design/commandes.md`. Depuis DEC-060, Trillion3D est une cible d'export : les noms d'actions et de champs de Trillion3D ne s'imposent pas à Desktop ; une table de correspondance relève de l'export web. Ce qui reste utile, c'est le **mécanisme** : registre unique, une action égale un pas d'annulation, le document comme vérité, porte d'exécution qui ne lève jamais, et la liste de ses manques.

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

## Ce qui vient d'Unreal : ne se reprend pas (T3D-10)

Une part du vocabulaire des actions et des objets édités vient d'Unreal Engine, comme la disposition de l'éditeur (voir l'étude de l'interface). Ce que les audits de l'éditeur établissent ne se reprend pas dans Trillion3D Desktop (DEC-037, DEC-071, T3D-10) ; Trillion3D est en train de le renommer.

- **Établi** (classe 1) : les familles et objets `landscape`, `foliage` et `levelSequence` (audits du paysage, de la végétation et du séquenceur de l'éditeur, qui les comparent à l'éditeur de référence), ainsi que les noms de panneaux et de modes décrits dans l'étude de l'interface.
- **Origine à établir** (classe 2, des indices permis, T3D-9) : `level.*`, `actor` / `level.addActor`, `pawn`, `dataTable`, `physicsAsset`, `hlodLayer` ; les espèces d'acteurs `playerStart`, `springArm`, `bodyCapsule`, `cameraRail`, `cameraCrane`. Plusieurs sont des noms publics d'Unreal, ce que le source ne dit pas lui-même ; le design n'en a de toute façon pas l'usage, puisque Desktop nomme ses actions lui-même (DEC-060).
- **Verbes et conventions** (`add`, `update`, `set`…) : génériques, pas d'Unreal.
- **Du mainteneur** (classe 3, notions à peser, T3D-2) : le mécanisme (registre unique, une action égale un pas d'annulation, document comme vérité, porte qui ne lève jamais, pont, gardes de CI).

---

## 11. Limites de l'étude

Non lu, non vérifié ou non exécuté (`[à vérifier]`) :

- **Aucun code n'a été exécuté.** Les comptages d'actions sont des `grep` ; ils ne valent qu'à un ordre de grandeur près (le motif rate les noms construits ; le cache de 474 outils est du 6 novembre). Le catalogue réel au moment de l'exécution n'a pas été listé.
- **La fusion de deux éditions d'agent de même id** (section 4.6) est un constat de lecture (`editLevel`, `merges`, `runCoalescing`), confirmé par une seconde lecture, non exécuté et sans test lu.
- **Aucun schéma d'arguments n'est reproduit.** L'étude décrit un **mécanisme**, pas un **catalogue** : une quinzaine d'actions seulement ont été lues sur environ 600 ; les schémas d'entrée, les formes de résultat et les effets des autres ne sont pas relevés. Elle ne suffit pas pour dresser la liste des commandes de Desktop ni leurs arguments.
- **Les actions elles-mêmes** : une quinzaine seulement lues (`level.addActor(s)`, `updateActor`, `setTransform`, `undo/redo`, `files.delete`, `dataTable.addRow`, `compile.model`, `editor.*`, `viewport.screenshot`, `play.*`, `task.*`, `history.*`, `job.*`, `cost.estimate`). Les ~600 autres (image, séquence, terrain, matière, feuillage, personnages, GUI) n'ont pas été ouvertes : leur granularité de pas d'annulation et leur forme de résultat peuvent différer.
- **Pas lus** : `src/runtime/` (jeu, scripts QuickJS, physique), `src/engine/viewport.ts` en détail (seul le point d'entrée du sync), le compilateur natif et `bridge/compile.ts` au-delà de l'en-tête, `src/features/sequencer/` (hors `jointHistory`), le moteur lui-même (`Trillion3D-Motor`), le site, les paquets `@pasquelin/panels` et ADS.
- **L'audit de parité** (`docs/fr/audit-parite.md`, 5 novembre) est antérieur à la décision du 7 novembre qui sépare l'éditeur d'ADS ; ses chiffres (66 actions web, 310 d'ADS) et sa proposition de paquet partagé `t3d-actions` sont historiques, non à jour. Je n'ai pas lu le registre d'ADS.
- **Aucune règle de permission** n'a été trouvée ; l'absence est établie sur les fichiers du pont et du registre lus, pas sur tout l'éditeur.
- **Rejeu et export de session** : une recherche de `replay`, `macro`, `recordActions` n'a rien donné d'applicable ; absence non prouvée ailleurs.
- **Le paquet `packages/trillion3d-mcp/dist`** (bundle) n'a pas été lu, seulement son `README.md` et son `package.json`.
- Les textes en 15 langues n'ont pas été lus ; seules leurs gardes l'ont été.

### Sources lues

Racine : `Trillion3D-Editor/` (nommé « éditeur » ci-dessous).

**Documents**

1. `README.md` : promesse, commandes, tableau des documents.
2. `AGENTS.md` : contrat des agents, protocole de session, architecture, conventions, règle sur le nom du moteur de référence.
3. `CONTRIBUTING.md` : ce qu'un changement respecte (toute capacité = une action).
4. `docs/fr/architecture.md` : sections Le principe, Les actions, Les Détails et l'historique, Le moteur, L'IA.
5. `docs/fr/mcp.md` : connexion, outils du pont, sécurité, modules, tâches longues, variables.
6. `docs/en/mcp.md` : en-tête seulement (équivalent anglais).
7. `docs/fr/audit-parite.md` : sections 1, 2.1-2.2, 4 (registres d'actions ADS ↔ web), historique de la décision de parité.
8. `docs/fr/dependances.md` : règles de grisure (en-tête).
9. `docs/fr/ecarts-moteur.md` : format Constat / En attendant / À ajouter au moteur (en-tête).

**Registre et exécution**

10. `src/core/actions/registry.ts` : défauts, `runAction`, `settle`, `toolDescriptors`, sources, risques, modules.
11. `src/core/actions/catalog.ts` : liste des familles, `registerAllActions`.
12. `src/core/actions/catalog.test.ts` : gardes du catalogue.
13. `src/core/actions/answer.test.ts` : `null`, `{done:true}`, geste annulé.
14. `src/core/actions/actionInProgress.test.ts` : nom du pas.
15. `src/core/actions/moduleRefusal.test.ts` : module éteint.
16. `src/core/actions/refusalLog.test.ts` : refus dit à la personne.
17. `src/features/level/actions.ts` : `level.addActor(s)`, `updateActor`, `setTransform`, `undo/redo`, `find`, ids de commande.
18. `src/features/editor/actions.ts` : `editor.state`, `listActions`, `readLog`, `help`.
19. `src/features/viewport/actions.ts` : `viewport.screenshot`.
20. `src/features/play/actions.ts` : `play.state`, `play.screenshot`, `clearSave`.
21. `src/features/shell/taskActions.ts` : `tasks.list`, `task.wait`, `task.cancelLocalTask`.
22. `src/features/history/actions.ts` : `history.list/undoTo/clear`.
23. `src/features/history/historySources.ts` : un historique par famille de document.
24. `src/features/content/fileWriteActions.ts` : `files.delete` vers `.trash`, `files.restore`.
25. `src/features/dataTable/actions.ts` : `dataTable.addRow`, « un pas annulable ».
26. `src/features/compile/actions.ts` : `compile.model` démarre et rend un identifiant.
27. `src/features/generation/actions.ts` : `cost.estimate`, `job.waitForCloudGeneration`, `job.cancelCloudGeneration`.
28. `src/features/modules/moduleOff.ts` : phrase de refus d'un module éteint.
29. `src/features/sequencer/jointHistory.ts` : ⌘Z joint scène + séquence.
30. `src/features/shell/menus.test.ts` : infobulles, parité Actor / Place.
31. `src/features/shell/menuRunner.ts` : `runEntry`, `entryUnavailable`, « pas construit ».
32. `src/features/shell/commands.ts` : entrées de menu qui demandent une personne, `copyActions`.
33. `src/features/shell/BridgeStatus.tsx`, `src/features/log/ActivityListMessage.tsx` : indicateur IA, journal nommé d'après le titre de l'action.
34. `src/features/settings/McpSettings.tsx`, `mcpConnection.ts` : commande de connexion, nombre d'actions.

**Historique, document, projection**

35. `src/core/history.ts` : commandes, pile, `composed`, `runCoalescing`, `markOf`.
36. `src/core/historySteps.ts` : `jumpTo`, `cleared`, `createKeyedHistory`, `GestureCancelled`.
37. `src/core/gesture.ts` : jeton de geste, attente d'un agent, annulation en cours de glisser.
38. `src/core/gesture.test.ts`, `src/core/historySteps.test.ts` : titres des cas.
39. `src/stores/level.ts` : `editLevel`, documents parqués, `savedMark`.
40. `src/stores/tasks.ts` : tâches longues, 20 fins gardées.
41. `src/model/level.ts` : en-tête, format, version, unités.
42. `src/model/edits.ts` : éditions pures, `patchedActor`, `patchedFields`.
43. `src/model/project.ts`, `src/vfs/types.ts` : manifeste, rôles, système de fichiers abstrait.
44. `src/runtime/levelSync.ts` : projection par diff.
45. `src/helpers/ids.ts` : identifiants issus de l'horloge et du hasard.
46. `src/features/document/documentKinds.ts` : un historique par genre de document (en-tête).

**MCP, pont, WebMCP**

47. `bridge/server.ts`, 48. `bridge/http.ts`, 49. `bridge/hub.ts`, 50. `bridge/mcp.ts`, 51. `bridge/stdio.ts`, 52. `bridge/access.ts`, 53. `bridge/results.ts` : le pont en entier ; 54. `bridge/compile.ts` : en-tête et recherche du binaire ; 55. `bridge/access.test.ts`, `results.test.ts`, `wire.test.ts` : titres des cas.
56. `bridge/.cache/tools.json` : instantané du 6 novembre, 474 outils, comptes par famille et par risque.
57. `src/mcp/protocol.ts` : protocole page ↔ pont en entier.
58. `src/mcp/bridgeClient.ts` : côté page, reconnexion, consentement.
59. `src/mcp/webmcp.ts`, `src/mcp/activity.ts` : WebMCP, `window.trillion3d`, indicateur d'activité.
60. `src/mcp/protocol.test.ts`, `bridgeClient.test.ts`, `webmcp.test.ts` : titres des cas.
61. `packages/trillion3d-mcp/README.md`, `package.json` : le paquet npm.
62. `scripts/build-bridge-package.ts`, `scripts/engine-schema.ts` : bundle du pont ; génération du schéma moteur.

**Gardes**

63. `src/known-keys.i18n.test.ts`, `src/dynamic-keys.i18n.test.ts`, `src/no-hardcoded-text.test.ts`, et le garde de références interdites (section 9.4) : gardes de texte et de références interdites.
64. `src/main.tsx` : démarrage, écouteur `onAction`, `registerAllActions`, `startBridgeClient`, `registerWebMcp`.
