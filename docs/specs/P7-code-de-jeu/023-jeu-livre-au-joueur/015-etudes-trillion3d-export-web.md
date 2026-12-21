# Trillion3D : ce que l'export web d'un jeu Trillion3D Desktop rencontre

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> Référence d'étude, lecture seule de Trillion3D. Rédigée pour l'architecte de Trillion3D Desktop, qui n'a
> pas à ouvrir Trillion3D. Les deux projets appartiennent au même mainteneur : les noms de
> fichiers, de formats et de types de Trillion3D sont cités tels quels.
> Dernière lecture : 2026-11-16 ; complétée le 2026-12-05 (schémas champ par champ, fichiers de tables, exemple complet : §2.6 à 2.8, §3.5). Trillion3D bouge vite : les numéros de version cités sont ceux
> lus ce jour-là (voir « Limites »).
> Ce document décrit. Il ne propose aucune architecture : les exigences (`EX-`) et les questions
> (`Q-`) sont en section 9.

Légende : `[à vérifier]` = non lu, déduit, ou contradictoire entre deux sources. Les chemins sans
préfixe sont relatifs à la racine de Trillion3D (chemin local dans `.ue-ref/chemins.md`). `Motor/` = `Trillion3D-Motor/`,
`Editor/` = `Trillion3D-Editor/`.

---


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [02-01-2-le-document-de-niveau.md](016-etudes-trillion3d-export-web-le-document-de-niveau.md) | 299 | 2. Le document de niveau … 2.8 Exemple complet d'un niveau |
| [03-01-3-les-formats-d-assets.md](017-etudes-trillion3d-export-web-les-formats-d-assets.md) | 146 | 3. Les formats d'assets … 3.5 Les fichiers du cache, champ par champ (lecture du 2026-12-05) |
| [04-01-4-le-sdk-et-le-runtime.md](018-etudes-trillion3d-export-web-le-sdk-et-le-runtime.md) | 141 | 4. Le SDK et le runtime … 4.5 Autres sous-systèmes |
| [05-01-5-la-logique-de-jeu.md](019-etudes-trillion3d-export-web-la-logique-de-jeu.md) | 93 | 5. La logique de jeu … 5.5 Peut-on brancher un module WebAssembly compilé depuis Rust ? |
| [09-01-9-propositions-pour-l-export.md](020-etudes-trillion3d-export-web-propositions-pour-l-export.md) | 197 | 9. Propositions pour l'export … 9.2 Questions pour le design |
| [11-01-10-limites-de-l-etude-et-sources-lues.md](021-etudes-trillion3d-export-web-limites-de-l-etude-et-sources-lues.md) | 99 | 10. Limites de l'étude et sources lues … 10.2 Sources lues |

## 1. Vue d'ensemble de Trillion3D

Trillion3D est un moteur 3D **pour le web** : un compilateur d'assets natif en Rust, un runtime
WebGPU en TypeScript, et, par-dessus, un éditeur de jeu qui tourne dans le navigateur. Le but
déclaré (`Motor/AGENTS.md`) : un monde ouvert sur le web, géométrie dont le détail suit les
pixels, monde streamé, lumière et ombres dynamiques, travail sur GPU. Licence PolyForm
Noncommercial 1.0.0 (usage commercial = licence séparée du détenteur, c'est-à-dire le
mainteneur). Jolt Physics (MIT) est la physique.

### 1.1 Les pièces

| Pièce | Rôle | Où |
|-------|------|----|
| **Compilateur** `trillion3d-compiler` | Exécutable Rust (crate `trillion3d-compiler` 0.8.0). Lit les modèles sources, construit la hiérarchie de clusters (DAG), cuit textures, colliders, lumières, HLOD ; écrit un dossier de cache versionné. Trois flux : événements JSON sur stderr, pointeur sur stdout, annulation sur stdin. | `Motor/packages/asset-compiler-rust` |
| **Compilateur dans le navigateur** | Le même code compilé en `wasm32-wasip1-threads` (`trillion3d-compiler.wasm`, ~17,6 Mo, mêmes options, mêmes événements, même dossier produit). `prepareInBrowser`. Exige une page isolée (COOP/COEP) et jusqu'à 3584 Mo de budget mémoire. | `Motor/docs/compiler/in-a-browser.md` |
| **Runtime** | Le moteur WebGPU : cut du DAG en compute, occlusion Hi-Z en deux phases, visibility buffer, shading différé par classe de matériau, TAA, textures virtuelles, ombres virtuelles. WebGPU seul : un appareil sans WebGPU est refusé par son nom (`WEBGPU_UNAVAILABLE`), jamais dégradé. | `Motor/packages/sdk-browser` |
| **Contrats** | Types, versions, jobs, annulation, politique de sûreté. TypeScript pur, sans DOM. | `Motor/packages/sdk-core` |
| **SDK** `trillion3d` | Façade publique, un seul spécificateur, trois branches (commune, navigateur, Node) + `trillion3d/llm` (outils et schémas pour agents) + `trillion3d/module` (un module ES prêt pour CDN). `SDK_VERSION` 1.0.0, indépendante de `FORMAT_VERSION`. | `Motor/packages/sdk`, `sdk-node` |
| **Modules WebAssembly du moteur** | Codec de pages de géométrie (`page-codec-wasm`), noyaux de calcul (`kernels.wasm` : codec + maths + géométrie), Jolt (`joltPhysics.wasm` et sa variante threadée). Ce sont des pièces internes du moteur, pas un point d'extension pour les jeux. | `Motor/packages/*-wasm`, `geometry-rust` |
| **Éditeur** | Page React (pas d'Electron). Édite un document de niveau, joue, exporte. Pilotable par actions (registre `src/core/actions`), MCP (pont Node sur `127.0.0.1:5198`) et WebMCP. | `Editor/` |
| **Lecteur de jeu (« player »)** | Bundle `player/player.js`, construit depuis `Editor/src/runtime/player.ts`. C'est le même runtime que le mode Jeu de l'éditeur (`createGame`), sans aucun code d'éditeur. | `Editor/src/runtime`, `public/player` |

L'éditeur épingle le moteur par commit (`Editor/package.json` → `trillion3d.commit` =
`ddd6f045a00386da409b7d5d68c54131194fae7e`) ; `pnpm engine` en fait un checkout sous `.engine/`.

### 1.2 Ce qui tourne où

| Étape | Où | Qui |
|-------|----|----|
| Compiler un modèle (glTF, FBX, OBJ, USD…) | Natif (binaire Rust) **ou** navigateur (WASM) | `trillion3d-compiler` |
| Éditer niveau, matériaux, scripts, GUI | Navigateur | Éditeur |
| Compiler les scripts de jeu (TS → JS) | Navigateur, à l'export ou à la volée | `sucrase` (`Editor/src/runtime/compile.ts`) |
| Exporter | Navigateur : l'éditeur assemble les fichiers et les zippe (`export.game`) | `Editor/src/features/export` |
| Jouer / servir | Navigateur du joueur, dossier statique servi en HTTP | player + moteur |
| Physique | Worker Jolt/WASM dans la page du joueur | `Motor/docs/PHYSICS.md` |
| Logique de jeu | Fil principal de la page, scripts TS | section 5 |

Il n'existe **pas de serveur de jeu**. Un jeu exporté est un dossier de fichiers statiques.

---

## 2. Le document de niveau
[02-01-2-le-document-de-niveau.md](016-etudes-trillion3d-export-web-le-document-de-niveau.md)
### 2.1 Fichier, version, conventions
[02-01-2-le-document-de-niveau.md](016-etudes-trillion3d-export-web-le-document-de-niveau.md)
### 2.2 Structure du niveau
[02-01-2-le-document-de-niveau.md](016-etudes-trillion3d-export-web-le-document-de-niveau.md)
### 2.3 Références d'assets
[02-01-2-le-document-de-niveau.md](016-etudes-trillion3d-export-web-le-document-de-niveau.md)
### 2.4 Autres documents du projet
[02-01-2-le-document-de-niveau.md](016-etudes-trillion3d-export-web-le-document-de-niveau.md)
### 2.5 Versionnement et migration
[02-01-2-le-document-de-niveau.md](016-etudes-trillion3d-export-web-le-document-de-niveau.md)
### 2.6 Les blocs du niveau, champ par champ (lecture du 2026-12-05)
[02-01-2-le-document-de-niveau.md](016-etudes-trillion3d-export-web-le-document-de-niveau.md)
### 2.7 Les autres documents du projet, champ par champ
[02-01-2-le-document-de-niveau.md](016-etudes-trillion3d-export-web-le-document-de-niveau.md)
### 2.8 Exemple complet d'un niveau
[02-01-2-le-document-de-niveau.md](016-etudes-trillion3d-export-web-le-document-de-niveau.md)
## 3. Les formats d'assets
[03-01-3-les-formats-d-assets.md](017-etudes-trillion3d-export-web-les-formats-d-assets.md)
### 3.1 Entrées acceptées par le compilateur
[03-01-3-les-formats-d-assets.md](017-etudes-trillion3d-export-web-les-formats-d-assets.md)
### 3.2 Ce que le compilateur produit
[03-01-3-les-formats-d-assets.md](017-etudes-trillion3d-export-web-les-formats-d-assets.md)
### 3.3 Cache et réutilisation
[03-01-3-les-formats-d-assets.md](017-etudes-trillion3d-export-web-les-formats-d-assets.md)
### 3.4 Invocation
[03-01-3-les-formats-d-assets.md](017-etudes-trillion3d-export-web-les-formats-d-assets.md)
### 3.5 Les fichiers du cache, champ par champ (lecture du 2026-12-05)
[03-01-3-les-formats-d-assets.md](017-etudes-trillion3d-export-web-les-formats-d-assets.md)
## 4. Le SDK et le runtime
[04-01-4-le-sdk-et-le-runtime.md](018-etudes-trillion3d-export-web-le-sdk-et-le-runtime.md)
### 4.1 L'API
[04-01-4-le-sdk-et-le-runtime.md](018-etudes-trillion3d-export-web-le-sdk-et-le-runtime.md)
### 4.2 Rendu
[04-01-4-le-sdk-et-le-runtime.md](018-etudes-trillion3d-export-web-le-sdk-et-le-runtime.md)
### 4.3 Budgets mémoire (`Motor/docs/sdk/memory-budgets.md`)
[04-01-4-le-sdk-et-le-runtime.md](018-etudes-trillion3d-export-web-le-sdk-et-le-runtime.md)
### 4.4 Physique (Jolt en WebAssembly)
[04-01-4-le-sdk-et-le-runtime.md](018-etudes-trillion3d-export-web-le-sdk-et-le-runtime.md)
### 4.5 Autres sous-systèmes
[04-01-4-le-sdk-et-le-runtime.md](018-etudes-trillion3d-export-web-le-sdk-et-le-runtime.md)
## 5. La logique de jeu
[05-01-5-la-logique-de-jeu.md](019-etudes-trillion3d-export-web-la-logique-de-jeu.md)
### 5.1 Langage et chaîne de compilation
[05-01-5-la-logique-de-jeu.md](019-etudes-trillion3d-export-web-la-logique-de-jeu.md)
### 5.2 Cycle de vie
[05-01-5-la-logique-de-jeu.md](019-etudes-trillion3d-export-web-la-logique-de-jeu.md)
### 5.3 API offerte
[05-01-5-la-logique-de-jeu.md](019-etudes-trillion3d-export-web-la-logique-de-jeu.md)
### 5.4 Isolation
[05-01-5-la-logique-de-jeu.md](019-etudes-trillion3d-export-web-la-logique-de-jeu.md)
### 5.5 Peut-on brancher un module WebAssembly compilé depuis Rust ?
[05-01-5-la-logique-de-jeu.md](019-etudes-trillion3d-export-web-la-logique-de-jeu.md)
## 6. Mode Play et export

### 6.1 Mode Play

`features/play/play.ts` : l'état de l'éditeur dit « un jeu tourne » ; `PlayOverlay` construit le jeu
au-dessus du viewport à partir du niveau **tel qu'il est maintenant, modifications non
enregistrées comprises**. Les autres scènes sont relues depuis leur fichier enregistré. C'est le
même `createGame` que le lecteur exporté (`player.test.ts` compare les deux pour un même projet).
`game.saved` a sa propre sauvegarde (efface : action `play.clearSave`). Pause, ralenti
(`world.clock.timeDilation`, 0,0001 à 20), pendant le chargement l'horloge du monde est arrêtée
(`world.clock.paused`) puis repart quand les `onStart` sont passés. Un sol sans corps physique est
traversé : une ligne du panneau Problèmes le signale avant de jouer (`playerGround.ts`).

### 6.2 Construction d'un jeu exporté

Actions `export.game` (zip `<projet>-web.zip`, téléchargé) et `export.gameToFolder`
(`features/export/actions.ts`, `buildGame.ts`). L'export est **purement l'assemblage de fichiers
déjà produits** : il ne compile pas de modèle (la compilation a lieu à l'import) ; il compile les
scripts TS, et s'arrête avec fichier et ligne si l'un échoue.

Disposition (`features/export/layout.ts`) :

```
index.html            la page : canvas plein écran, calque HUD, chargeur
engine/               le moteur tel que l'éditeur le sert (moins les fichiers des modules éteints)
engine/schema.json    pour qu'un changement de scène applique les réglages moteur
player/player.js      le runtime de jeu (bundle)
game/project.json     le manifeste du projet (copié tel quel ; sans point : certains hébergeurs
                      statiques refusent les fichiers cachés)
game/<chemins projet> tout le contenu du projet (Scenes/, Models/<X>/native/…, Images/…, Audio/…)
game/scripts/Scripts/X.js   chaque script compilé
game/scenes.json, gui.json, controls.json, sequences.json, tables.json, data.json   index des documents par genre
fonts/                polices embarquées des interfaces
README.txt, serve.json, _headers
```

Sont exclus : le manifeste historique `project.json`, les `.d.ts`, la corbeille et les fichiers
cachés de l'éditeur. Les clips d'animation de la bibliothèque nommés par un graphe ou un script
sont copiés (`libraryClipsFor`). Les modules du moteur éteints dans le projet ne sont pas
emportés (liste `modules.json` de la construction du moteur ; si elle est illisible, tout le moteur
part et une note le dit).

### 6.3 Service et lancement dans un navigateur

- Servir le dossier en **HTTP statique** (file:// refusé). Tout hébergeur statique convient
  (GitHub Pages, Netlify, Cloudflare Pages, itch.io « HTML »). Les pages de géométrie sont lues par
  **requêtes Range** : l'hôte doit les honorer `[inférence de §3.2 ; non testée sur ces hôtes]`.
- En-têtes `Cross-Origin-Opener-Policy: same-origin` et `Cross-Origin-Embedder-Policy:
  credentialless` fournis par `serve.json` (pour `npx serve`) et `_headers` (Netlify/Cloudflare) ;
  `.wasm` servi en `application/wasm`. Sans isolation : la physique tourne sur un seul worker.
- Navigateurs : Chrome ou Edge récents, ou Safari 26+ (README exporté). WebGPU obligatoire.
- `index.html` charge `./player/player.js` (module) : le lecteur lit `game/project.json`, la
  scène de départ (ou la scène sauvegardée du visiteur : `resume`), vérifie `navigator.gpu`
  (sinon affiche une erreur dans le chargeur), charge le moteur depuis `engine/` (`loadEngine`),
  construit `createGame` avec les sources de scènes/scripts/documents lues par `fetch`, applique la
  langue du visiteur (15 langues), met la partie en pause quand l'onglet est caché.
- Le jeu exporté retient la scène et le départ courants ; une nouvelle visite reprend là.
- **Politique de sécurité de la page (journal des difficultés, lu le 2026-12-05).** Une page qui interdit `connect-src` à l'origine des fichiers du moteur les voit refusés : le moteur entend l'événement de violation, refuse la lecture aussitôt (pas d'attente, pas de sondes) et répond par un code d'erreur propre. Les fichiers dont il a besoin au démarrage (le noyau de calcul, la table de peaux, le bruit bleu) existent aussi en copie sous forme de module JavaScript, importée à la place quand la lecture est refusée ; les modules de la physique et les fichiers de nuages (16 Mio) n'en ont pas. Une page sans `'wasm-unsafe-eval'` dans `script-src` ne peut compiler aucun module WebAssembly (noyau, physique, compilateur du navigateur) : l'erreur nomme la source à ajouter. À l'export web : l'hébergeur doit donc servir `connect-src` pour l'origine des fichiers et autoriser `'wasm-unsafe-eval'` (`Motor/docs/sdk/create-a-world.md`).

### 6.4 Où se fait la compilation des modèles

À l'**import** d'un modèle dans l'éditeur : soit dans la page (compilateur WASM, un job à la fois,
tous les cœurs et jusqu'à 3,5 Go), soit par le pont Node qui lance le binaire natif (`bridge/
compile.ts` : le client envoie les fichiers, le compilateur écrit le cache, la page le rapatrie
dans le projet). Le dossier `native/` est donc déjà dans le projet au moment de l'export.

---

## 7. Ce que le moteur ne fait pas

Source : `Editor/docs/fr/ecarts-moteur.md` (liste vivante des écarts ouverts, une entrée
« Constat / En attendant / À ajouter au moteur / Statut »), les `audit-*.md` (datés, 5-7
novembre 2026, parfois **dépassés par le moteur**), `couverture-exemples.md`.
Rappel de lecture : ces écarts sont ceux d'un éditeur « aussi bon qu'un éditeur de référence » ;
beaucoup concernent l'éditeur, pas ce qu'un export exige. Je ne retiens ci-dessous que ce qui
touche un jeu exporté.

**Contradictions à connaître.** `audit-audio.md` (début novembre) dit « le moteur n'a aucun son » ;
`Motor/docs/sdk/sound.md` décrit aujourd'hui un module `audio` complet (écouteur, atténuation,
occlusion, classes) et `ecarts-moteur.md` dit que l'éditeur joue encore ses sons sur **son propre**
contexte audio (`Editor/src/runtime/audio/`) et que le moteur ne lui sert qu'en lecture. De même
`audit-parite.md` (5 nov.) dit « séquenceur : absent », « UI : absent », alors que
`Motor/docs/sdk/sequencer.md` existe et que `ecarts-moteur.md` parle d'« un Sequencer sur les séquences
du moteur ». Règle de lecture : le moteur du dépôt `Motor/` est plus récent que les audits. **Constat (par git, lecture
seule) : l'éditeur épingle un commit du moteur plus ancien que celui lu ici** : le commit épinglé
(`ddd6f045a0`, 15 novembre 2026, 23 h 44) est un ancêtre de la tête lue de `Motor/` (`4fa3b9d2d8`,
16 novembre 2026, 15 h 57), dont il est séparé de **930 commits**, soit environ seize heures de travail du
moteur ; ce que dit l'éditeur du moteur reste donc vrai du commit épinglé, pas forcément de la tête.

| Domaine | État constaté |
|---------|---------------|
| **Audio** | Moteur : module Web Audio (écouteur, sons, atténuation, occlusion, classes, volumes, horloge). Éditeur : mixeur propre, atténuations « de l'éditeur de référence » en mètres ; pas de HRTF ; pas de courbe d'atténuation sur mesure ; l'occlusion suit `world.raycast` (ce qui est dessiné), pas le canal de visibilité de la physique ; pause du jeu = contexte audio suspendu. Formats : wav, ogg, mp3, m4a, flac, aac, opus selon le navigateur ; tampon décodé en entier (musique longue lourde). |
| **Animation, personnages** | Moteur : mixeur, graphe (`animation.graph`), fondus, couches, masques d'os, montages, événements de clip, root motion de graphe, déformation GPU, `twoBoneIK` seulement. Manque : **reciblage de clip** (fait dans la page par l'éditeur), compilation d'un **clip sans maillage** (`IMPORT_EMPTY`), aide « squelette », sockets, IK chaînes (FABRIK), blend spaces 2D natifs, `hold`/`lockedBy`/`onFinished`/`timeScale` du graphe (l'éditeur joue ses graphes par **sa propre machine**), première personne « réaliste » (os cachés par vue). |
| **Particules** | Moteur : pools GPU, forces (vent, curl, attracteur, vortex), maillages de forme. Manque : plusieurs émetteurs dans un pool (≈0,08 ms par pool vide passé une douzaine), espace local, maillage de particule pris d'un modèle chargé. |
| **Végétation** | `EXT_mesh_gpu_instancing` et instances, HLOD instancié, `windClip`. Manque : herbe **générée sur GPU** (aujourd'hui sur CPU, cellule par cellule, près de l'œil). Le feuillage peint est un document de l'éditeur. |
| **Terrain** | Existe (`terrain.create`). Manque (côté moteur, lu par l'éditeur le 2d50a600) : LOD et `loadingRange` à l'échelle du nœud, `surfaceAt` borné, impact nommant le terrain, **pas d'éclairage indirect** (géométrie dynamique : ni champ de distance ni triangles tracés), nombre d'échantillons libre, promesse « construit », couches réglables après création, poids de la couche dans `surfaceAt`, hauteur par couche. |
| **Séquenceur** | Moteur : pistes, courbes, lecteur, caméra ciné (`sdk/sequencer.md`). L'éditeur en tire un format `.seq.json` et plusieurs écarts ouverts (profondeur de champ par caméra, post-traitement animé, fondu de caméra, caméra visant une liaison…). |
| **Interface en jeu** | **Aucune dans le moteur** (« aucun texte »). L'éditeur rend ses `.ui.json` (13 widgets, liaisons) en **DOM** au-dessus du canvas (`runtime/ui`, `hud.ts`) : l'interface fait donc partie du lecteur, pas du moteur. |
| **Véhicules** | Voiture seulement. Avion (portance, décrochage), bateau, sous-marin, fusée, propulseurs : **absents** ; l'éditeur fait voler l'avion par un modèle de vol qui lui est propre (`aerodynamics.ts`). |
| **Physique** | Pas de rattrapage au-delà de 4 pas par image : à rythme ×4+ la physique avance moins vite que l'horloge. Un modèle compilé est un sol **statique par défaut** (option `collision: false` par modèle). Pas de destruction, pas de navmesh/pathfinding, pas de foules. |
| **Matériaux** | Pas d'interrupteur statique natif (résolu côté éditeur). Pas d'IBL spéculaire. Paramètres de matériau ignorés d'un matériau de page. Le graphe est en code, pas en MaterialX complet (l'éditeur garde l'état dans un attribut du studio). |
| **Réseau, localisation, sauvegarde** | Pas de réseau. Pas de localisation de jeu. Sauvegarde de scène `toJSON` partielle ; `game.saved` est du JSON dans le stockage du navigateur. |
| **Compilateur** | Pas d'N-API ; seul macOS arm64 construit ; messages en anglais ; progression figée dans une grosse primitive ; défaut de `scope` (slice) mauvais pour un lot. |
| **Rendu** | WebGPU seul ; pas de lancer de rayons matériel ; pas d'IBL spéculaire ; TAA et résolution dynamique par défaut. |
| **Prefabs** | Aucun (une scène Unity est aplatie à la cuisson). |

---

## 8. Correspondance Trillion3D Desktop → Trillion3D

Du côté Trillion3D Desktop, je n'ai lu que `AGENTS.md`, « Choix du mainteneur » des specs, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/013-risques-reponses-et-attendus.md`, `P7-code-de-jeu.md`,
`docs/regles/04-stack-imposee.md` et `docs/specs/A-FAIRE-DANS-L-ORDRE.md` : le détail des specs (`docs/specs/`)
n'est pas lu. Les lignes « côté Trillion3D Desktop » sont donc génériques `[à vérifier contre les designs
quand ils existent]`. « Sous-ensemble exportable » = ce qui a un équivalent à gauche de « Forme ».

| Domaine | Trillion3D accepte | Sous quelle forme | Sans équivalent |
|---------|--------------------|-------------------|-----------------|
| **Géométrie** | Maillages triangulés indexés, jusqu'à 8 UV, normales, tangentes, couleurs, peaux (4 influences), morph targets, instances | glTF 2.0/GLB (ou FBX, OBJ, USD…) → compilateur → cache `native/`. En code : `geometry.*` primitives, `createBuffer`, splines. Dans un niveau : 7 formes primitives, ou un `model` compilé | **Géométrie virtualisée propre à Trillion3D Desktop** (clusters, formats de pages) : non importable, il faut la **source** triangulée ; points et lignes ignorés ; positions quantifiées (`KHR_mesh_quantization`) refusées ; pas de NURBS/CSG/brosses |
| **Matériaux** | PBR métal-rugosité (`standard`, `physical`), non éclairés, cartoon ; graphe de nœuds du moteur | Champs de `MaterialDesc` + cartes (chemins) ; extensions glTF `KHR_materials_*` ; graphes `.mtlx` (éditeur) → code de graphe du moteur | **Shaders Slang** de Trillion3D Desktop (règle : seule exception « tout en Rust ») : aucun chemin de Slang vers WGSL côté Trillion3D ; matériaux spécialisés (cheveux, eau, œil) seulement par les modèles d'ombrage existants |
| **Textures** | Images listées §3.1, cuites en BC7/ASTC/ETC2, mips auto | Fichiers image du projet, `extras.compression` | Textures virtuelles/streaming propres à Trillion3D Desktop (le moteur a les siennes) ; formats exotiques (HEIC) |
| **Lumières** | directional, point, spot, rect, ambient, hemisphere, probe ; unités physiques (lux, candela, lumen, nit, EV) ; profils IES ; fonctions de lumière ; ombres par lumière | `light` (niveau) ou `SceneLight` v4 (moteur) ; `KHR_lights_punctual` | Lumières de zone non rectangulaires (disque, tube) ; IBL spéculaire par carte HDR ; lumières cuites par UV (lightmaps UV absentes, seule la lightmap volumétrique) |
| **Ombres** | Cartes virtuelles (pool fixe), classiques, contact, translucides | `castShadow`, `castsShadowMaps`, `shadowQuality`, réglages `shadow*` | Ombres lancer de rayons ; réglages d'ombre de Trillion3D Desktop sans équivalent nom pour nom |
| **GI / ciel** | Sondes écran, surface cache, réservoirs, lightmap volumétrique cuite, AO, atmosphère, nuages, brouillard | `settings.sky` par partie, `engine.settings.values`, cuisson `--lightmap-bake` | La lumière indirecte de Trillion3D Desktop, quelle que soit sa technique : la cible n'a que ses sondes d'écran, son cache de surface et sa lightmap cuite, donc le résultat est approché et visuellement différent |
| **Physique** | Jolt (WASM) : corps, formes, joints, véhicules (voiture), ragdoll, tissus, personnage, eau | `physics` sur le maillage, `physics.json` cuit, acteurs `constraint` | **Réglages de la physique de Trillion3D Desktop** : l'export les traduit par une table de correspondance, sans les reprendre tels quels ; moteur de physique différent si Trillion3D Desktop n'utilisait pas Jolt (risque R-8 : « bindings Jolt en 0.3 ») ; avions, bateaux ; déterminisme inter-moteurs (voir Q) |
| **Monde / streaming** | Partition en cellules (grilles nommées, priorité, plage de chargement), HLOD, sources de streaming, terrain, feuillage | `partition`, `--partition-grid(s)`, `objectSettings`, `streamingSource`, `world.partition()` | Data layers ; partition avec règles propres à Trillion3D Desktop ; mondes à coordonnées 64 bits `[à vérifier]` ; terrains à plusieurs grains |
| **Audio** | Fichiers wav/ogg/mp3… ; sons placés, atténuations (sphère/capsule/boîte/cône ; 5 courbes), classes (Master/Music/SFX/Voice), volumes de réverbération | `ambientSound`, `audioVolume`, `game.playSound` | Graphes audio/DSP, synthèse, moteur audio natif de Trillion3D Desktop ; HRTF ; courbes sur mesure |
| **Animation** | Clips glTF, graphes `.anim.json` (états, transitions, blend 1D/2D), fondus, montages, root motion « sur place/avec déplacement », ragdoll, banques GPU | glTF `animations` + `extras.events` ; `.anim.json` | Graphe d'animation de Trillion3D Desktop (format propre) ; IK avancé ; retargeting automatique hors reciblage de l'éditeur ; clip seul sans maillage |
| **Interface** | `.ui.json` (13 widgets, liaisons, `onUiAction`), HUD texte/message | Données `.ui.json` rendues en DOM | Toute interface dessinée par code dans le moteur Trillion3D Desktop ; texte 3D dans le moteur |
| **Logique de jeu** | Scripts TypeScript `defineScript`, API `@game`, bus d'événements, séquences | `components[].script` + `Scripts/*.ts` ; `game.*` | **Logique en Rust** : aucun chemin existant ; voir §5.5 |
| **Caméra, post** | perspective/orthographique, ciné, exposition, tone mapping, bloom, DoF, vignette, matériaux de post-traitement | `camera`, `settings.post` | Pile de post de Trillion3D Desktop (upscaling temporel de Trillion3D Desktop : le moteur a sa TAA et sa résolution dynamique) |
| **Cinématiques** | `.seq.json` : pistes, coupes de caméra, événements, audio | `sequencePlayer` | Séquenceur de Trillion3D Desktop, s'il existe |
| **Particules** | `.particles.json` → pools GPU | `particleEffect` | Particules à simulation sur GPU propres à Trillion3D Desktop, collisions |
| **Terrain, végétation** | Heightmap EXR + couches, splines, dispersion, feuillage | `world`, `landscape`, `foliage` | — |
| **Réseau** | rien | — | Tout (P9 réseau de Trillion3D Desktop) : non exportable |
| **Pilotage** | Actions de l'éditeur par MCP ; SDK `trillion3d/llm` ; compilateur en CLI | — | Règle 3 de Trillion3D Desktop (« tout est pilotable » : terminal, MCP, UTCP) : l'UTCP n'existe pas côté Trillion3D |

---

## 9. Propositions pour l'export
[09-01-9-propositions-pour-l-export.md](020-etudes-trillion3d-export-web-propositions-pour-l-export.md)
### 9.1 Exigences
[09-01-9-propositions-pour-l-export.md](020-etudes-trillion3d-export-web-propositions-pour-l-export.md)
### 9.2 Questions pour le design
[09-01-9-propositions-pour-l-export.md](020-etudes-trillion3d-export-web-propositions-pour-l-export.md)
## Ce qui vient de l'app de référence : ne se reprend pas (T3D-10)

Trillion3D tient de l'app de référence une part de son vocabulaire, de ses dispositions et de ses valeurs. Ce que le code ou les audits de l'éditeur établissent ne se reprend pas dans Trillion3D Desktop (DEC-037, DEC-071, T3D-10) ; Trillion3D est d'ailleurs en train de renommer ce vocabulaire. L'export produit ces noms parce que la cible les attend. Le source lu ne désigne pas lui-même toutes ces origines : ce qui est établi est dit « établi », ce qui ne l'est pas porte « origine à établir » et est un indice permis, à mesurer (T3D-9), pas une chose venue de l'app de référence ; Desktop nomme de toute façon ses propres notions, et la table de correspondance relève de l'export.

- **Établi** (audits de l'éditeur, qui comparent à « l'éditeur de référence » en citant des dossiers du source de l'app de référence) : le vocabulaire du paysage (dont les « Layer Infos », le mode Landscape, ses réglages), du feuillage et du séquenceur ; les courbes « à tangentes de l'app de référence » du séquenceur, écrites ainsi dans le source de Trillion3D (valeurs et conventions de l'app de référence).
- **Origine à établir** : `playerStart`, `springArm`, `killZ`, le mot « pion » (Pawn) et les documents de pion ; les modèles d'ombrage `defaultLit`, `subsurface`, `preintegratedSkin`, `subsurfaceProfile`, `twoSidedFoliage`, `eye` et, dans le graphe, les noms d'entrées d'un matériau comme `worldPositionOffset` ; en animation, « notifies », « montages », root motion, mixeur à couches et masques d'os. Plusieurs sont des noms publics de l'app de référence d'après ma connaissance, ce que le source ne dit pas.
- **Valeurs par défaut** : (1) **établi par les audits de l'éditeur** : les formules d'atténuation des sons et les classes de son Master/Music/SFX/Voice (audit du son, qui les compare à l'éditeur de référence), et les valeurs d'une nouvelle lampe dans l'éditeur, en candelas (8 cd, portée 10 m), et du soleil à 10 lux, « comme l'éditeur de référence » (audit des détails) ; ces valeurs ne se reprennent pas. (2) **Origine à établir** : les défauts du moteur lui-même (lampe sans unité à 5 000 = 8 cd, soleil à 10 lux) : le commentaire du code et la page de documentation des lumières déclarées les donnent sans en nommer l'origine, et l'étude de la lumière ne trouve aucun commentaire non plus ; ce sont des indices, à mesurer (T3D-9), mais leur identité avec les valeurs de (1) pèse à leur détriment. Les valeurs que je n'ai pas recoupées sont à établir.
- **Vocabulaire des actions** de l'éditeur : voir l'étude des actions et du pont MCP.
- **Renommage fini en code (lu le 2026-12-05)** : Trillion3D a remplacé en code, avec une table d'environ mille entrées lue à la volée, une grande part du vocabulaire du moteur (réglages, familles, modules, profils de collision, modes de vue) et, dans l'éditeur, `springArm` par `armCamera`, `lightFunction` par `lightPattern`, `pawn` par `avatar`, `physicsAsset` par `ragdollAsset`. Ce qui reste d'« origine à établir » ci-dessus est donc en partie périmé : la liste des noms encore en usage se relit dans cette table au début du chantier.

Conséquence pour l'export : une table de correspondance entre les noms de Desktop et ceux de la cible relève de l'export ; Desktop ne reprend jamais le nom d'origine.

---

## 10. Limites de l'étude et sources lues
[11-01-10-limites-de-l-etude-et-sources-lues.md](021-etudes-trillion3d-export-web-limites-de-l-etude-et-sources-lues.md)
### 10.1 Limites
[11-01-10-limites-de-l-etude-et-sources-lues.md](021-etudes-trillion3d-export-web-limites-de-l-etude-et-sources-lues.md)
### 10.2 Sources lues
[11-01-10-limites-de-l-etude-et-sources-lues.md](021-etudes-trillion3d-export-web-limites-de-l-etude-et-sources-lues.md)
