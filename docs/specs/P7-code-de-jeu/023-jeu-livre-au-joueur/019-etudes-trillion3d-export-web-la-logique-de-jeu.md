# trillion3d-export-web — 5. La logique de jeu … 5.5 Peut-on brancher un module WebAssembly compilé depuis Rust ?
Index : [trillion3d-export-web.md](015-etudes-trillion3d-export-web.md)

## 5. La logique de jeu

Source principale : `Editor/docs/fr/scripts.md`, confirmé dans `src/runtime/scripting.ts`,
`compile.ts`, `contract.ts`, `sessionScripts.ts`, `player.ts`. **Le moteur Trillion3D n'a pas de
framework de gameplay** (« hors périmètre : l'hôte possède la boucle via `beforeFrame`/`onFrame` »,
`audit-parite.md` §3). Tout le gameplay est de l'**éditeur** (`Editor/src/runtime/`).

### 5.1 Langage et chaîne de compilation

- Un script est un fichier **TypeScript** dans `Scripts/`, attaché à un acteur par un composant
  `script` (`props.source`). Il exporte par défaut `defineScript({ props?, … hooks })`.
- Compilation : `sucrase` (types retirés, lignes conservées) ; `import … from '@game'` devient une
  lecture de `globalThis.__t3dGame` ; **seul `@game` peut être importé** : tout autre import,
  `import()` dynamique et ré-export sont refusés avec leur position (`compileScript`).
  Un export refuse l'ensemble si un script ne compile pas.
- Dans l'éditeur : module chargé par URL Blob ; dans un jeu exporté : fichier `game/scripts/
  Scripts/X.js` chargé par `import()`.

### 5.2 Cycle de vie

`onStart(self, game)` (au lancement) ; `onUpdate(self, game, dt)` (chaque image, `dt` en s,
dilaté par `game.timeDilation` et borné) ; `onTriggerEnter/Leave(self, game, other)` ;
`onCollision(self, game, other)` ; `onDestroy(self, game)` ; `onUiAction(self, game, event)`. Une
fonction qui échoue est journalisée (`chemin:ligne:colonne (acteur, fonction) : message`) ; **au
bout de trois échecs (`MAX_FAULTS`) le script est désarmé** et le jeu continue. Une promesse
rejetée compte comme un échec. Entre deux scènes : `onDestroy` de la scène quittée, `onStart` de
la nouvelle ; `game.state` est vidé, `game.saved` persiste.

### 5.3 API offerte

- **`self`** (ActorHandle) : position/rotation(degrés)/échelle (get/set/move/rotate/lookAt),
  `visible`, `setColor`, `material` (fichier de matière porté, paramètres), `hasTag`, `distanceTo`,
  `destroy`, `impulse`, `getVelocity`/`setVelocity`, `walk`, `jump`, `drive`, `fly`, `anim`
  (modèles), `ragdoll`, `props`, et **`self.object`** : l'objet moteur brut.
- **`game`** : `time`, `input` (touches, axes nommés `axis/axis2/button`, contextes de commandes),
  `ui` (texte HUD, messages, interfaces `.ui.json` : open/close/set/get/setVisible), `player`,
  `post`, `state` (partagé, vide à chaque scène), `saved` (JSON persistant dans le navigateur),
  `data` (tables et JSON du dossier `Data`, **lecture seule**, figées), `find/findAll`, `spawn`
  (7 formes), `log`, `emit/on` (bus d'événements), `after`, `sequence`/`playSequence`,
  `effect/spawnEffect`, `sound/playSound/audio`, `surfaceAt`, `streaming`, `restart`,
  `loadScene`, `newGame`, `pause/resume`, `timeDilation`, et **`game.world`, `game.engine`**
  (typés `unknown` dans `game.d.ts`) : accès direct à l'objet monde et au module du moteur.
- Entrées par **actions nommées** (cartes `.input.json`, clavier et manette), pas par touche.
- La référence exacte est `Editor/src/runtime/game.d.ts` (954 lignes).

### 5.4 Isolation

Les scripts tournent **dans le fil principal de la page**, dans le même realm que le moteur : aucun
Worker, aucune sandbox (aucune occurrence de worker/vm/ShadowRealm dans `scripting.ts`,
`sessionScripts.ts`, `compile.ts`). L'« isolation » est (1) la restriction statique des imports,
(2) la garde d'exceptions et le désarmement, (3) la poignée `ActorHandle` qui rend une cible
détruite inerte. Rien n'empêche un script d'utiliser les API du navigateur ni `self.object`
`[inférence de lecture, non testée]`. Les scripts d'un même niveau partagent `game.state`. La
physique, elle, est dans un worker, mais les scripts la lisent via l'objet monde, avec un retard
de `stepDelay` pas lorsqu'un hook `onStep` est posé.

### 5.5 Peut-on brancher un module WebAssembly compilé depuis Rust ?

**Ce qui n'existe pas.** Aucun chargement de WebAssembly par l'éditeur ou son runtime de jeu : la
recherche de `wasm`/`WebAssembly` dans `Editor/src`, `scripts`, `bridge` ne trouve que le
compilateur et les modules internes du moteur. Aucune API `game.*` pour charger un binaire, aucun
ABI de jeu, aucun hôte pour appeler du Rust depuis un hook, aucune sérialisation d'état de
logique, aucun rechargement à chaud de logique compilée. `game.data` ne lit que des JSON. Les
modules WASM du moteur (Jolt, kernels, codec, compilateur) sont internes.

**Ce qui existe et pourrait servir** (à décrire, pas à choisir) :

1. Les hooks de scripts (§5.2) sont du JavaScript appelé à chaque image : un script TypeScript
   mince peut, en principe, appeler des fonctions exportées d'une instance WASM obtenue par
   `fetch` + `WebAssembly.instantiate`, puisque `fetch` et `WebAssembly` ne sont pas filtrés par
   `compileScript` (qui ne refuse que `import`) `[à vérifier : jamais fait, et l'URL de base d'un
   fichier de jeu n'est pas exposée aux scripts ; les fichiers du projet sont copiés sous
   `game/` à l'export, les `.wasm` sont servis avec le bon type MIME par `serve.json`]`.
2. Le SDK `trillion3d` s'utilise **sans l'éditeur** : une page peut appeler `createWorld`,
   `scene.load`, `world.onFrame`, `world.physics.onStep`, et héberger sa propre logique, y compris
   du WASM, sans passer par `createGame`. C'est ce que fait déjà le site d'exemples du moteur
   (215 exemples ; `couverture-exemples.md` §1 : « 119 n'emploient que des fonctions natives »).
3. Le bus d'événements (`game.emit/on`) et les entrées/sorties de `game.state` JSON sont des
   frontières sérialisables.
4. Un jeu exporté se compose d'un `player.js` ; l'éditeur reconstruit ce bundle à chaque requête
   quand ses sources ont changé (`fresh-player.ts`, empreintes d'esbuild). Remplacer ou prolonger
   ce lecteur est possible dans les faits (c'est un fichier du dossier), mais n'est pas une
   fonction prévue ni documentée.

**Ce qui manque (liste d'exigences amont, voir §9)** : un ABI entre un module Rust/WASM et l'API
de jeu ; un mode d'exécution hors fil principal ; la limite mémoire (WASM 32 bits, 4 Gio
adressables, budget 3584 Mio vu pour le compilateur : une contrainte de la cible, que l'export vérifie, pas du moteur natif) ; le déterminisme (un pas de logique couplé
au pas de physique de 1/60 s avec 5 pas de retard de lecture) ; la sérialisation de l'état pour
`game.saved` ; le pont de types entre `ActorHandle` et des identifiants Rust ; la gestion d'un
appel `await` (les hooks peuvent être asynchrones, rien ne les attend).

---

