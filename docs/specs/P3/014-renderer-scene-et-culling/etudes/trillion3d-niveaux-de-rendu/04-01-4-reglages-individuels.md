# trillion3d-niveaux-de-rendu — 4. Réglages individuels … 4.5 Schéma généré
Index : [trillion3d-niveaux-de-rendu.md](../trillion3d-niveaux-de-rendu.md)

## 4. Réglages individuels

### 4.1 Le registre à cinq sources

`createRenderSettings` (`runtime/renderSettings.ts`) est un registre typé : chaque réglage a un type (`flag`,
`int`, `float`, `choice`, `text`), un défaut qui référence la constante du moteur (jamais une copie), des
bornes et un groupe.

| Rang | Source | Qui l'écrit |
|---|---|---|
| 0 | défaut | la table |
| 1 | `scene` | le manifeste de la scène chargée (aujourd'hui le niveau d'anticrénelage seulement) |
| 2 | `quality` | un préréglage, ou un groupe rendu à `preset` |
| 3 | `page` | l'application : réglage direct, ou groupe posé à un niveau nommé |
| 4 | `editor` | l'éditeur seul (`editorOnly`) |

La première source qui tient une valeur la donne (`STRONGEST_FIRST` : éditeur, page, qualité, scène). Une
écriture cachée par une source plus forte n'appelle aucun crochet. `source(nom)` dit qui décide, `holds` dit si
une couche tient une valeur, `clear` retire la valeur d'une couche. Les modules ont leur ordre : éditeur,
page, qualité, scène, défaut (`world.modules.state(nom).by`).

**Écriture d'un groupe à un niveau nommé** (`qualityWriter`). Le groupe écrit **tous** ses réglages listés
dans au moins un de ses niveaux, avec la valeur du niveau ou, à défaut, le défaut. Pour la source `quality`,
un réglage absent du niveau est retiré ; pour la source `page`, il est écrit à son défaut. Conséquence : un
groupe posé à un niveau nommé **écrase** ce que la page a posé à la main sur ces réglages ; un préréglage ne
l'écrase jamais (test « a value the page set by hand is not overwritten by a preset »). Rendre le groupe au
préréglage retire les valeurs de la couche page. Les réglages déclarés par règle ne sont écrits que s'ils sont
listés par la table du groupe.

Trois réglages n'appartiennent à aucune famille de règles : `pixelError`, `antialiasing`, `bounce`
(`WORLD_SETTING_PLACES`), rangés dans la famille qui couvre leur sujet.

### 4.2 Validation et bornes

- Une valeur est vérifiée à l'écriture (`settingFits`) : entier entier et dans sa plage, nombre fini dans sa
  plage, choix parmi ses noms, texte, vecteur dans sa plage. Refus nommés : `RENDER_SETTING_VALUE`,
  `RENDER_SETTING_EDITOR_ONLY`, `RENDER_SETTING_UNKNOWN`, `QUALITY_PRESET`, `QUALITY_GROUP`, `QUALITY_LEVEL`,
  `QUALITY_RESOLUTION`. `null` ou `undefined` rend le défaut.
- La qualité demandée à `createWorld` est vérifiée avant que le monde ne soit fait : un monde refusé ne demande
  aucun appareil et ne lance aucune mesure.
- Un test impose que chaque réglage d'un niveau appartienne au groupe de ce niveau et tienne dans ses bornes,
  et que `max` n'écrive rien dans aucun groupe.
- Un réglage de niveau (choix dont le premier nom est `off`) accepte aussi un booléen (`true` le niveau par
  défaut, `false` `off`) ; un réglage de distance accepte `true` (distance par défaut) ou `false` (aucune).

### 4.3 Exposition

Chaque famille (53) est exposée comme un membre du monde (`world.shadows`, `world.film`…), une option de
`createWorld` et un outil `trillion3d_set_<famille>`. Une écriture nomme les réglages qu'elle change, `null`
rend le défaut. Les familles qui n'agissent que par un module (`skyQuality`) sont refusées tant que le
projet éteint ce module. Les options du monde hors famille (bloc `world` du schéma) :

| Option | Défaut | Borne |
|---|---|---|
| `geometryPoolBytes` | 536 870 912 (512 Mio) | ≥ 64 Mio |
| `texturePoolBytes` | 512 Mio | ≥ 64 Mio |
| `maxTextureUploadMsPerFrame` | 1 | 0 à 16 |
| `temporalAntialiasing` | `max` | `off`, `low`, `medium`, `high`, `max`, ou booléen |
| `pixelError` | 1 | ≥ 0 |
| `bounce` | oui | booléen |
| `importedLights` | oui | booléen |
| `preload` | `visible` | `visible` ou `all` |
| `replicaCount` | 1 | 1, 4, 9 ou 12 |
| `stageProfile`, `diagnosticDetail` | non, `summary` | diagnostic |

### 4.4 Priorités entre niveau, projet, scène, utilisateur

Dans le **moteur** : défaut, scène, qualité, page, éditeur. Dans l'**éditeur** (`mergedSettings`) : le projet
(`project.engine`) puis la scène par-dessus (`level.settings.engine`), fusionnés champ par champ ; les groupes
de la scène l'emportent sur ceux du projet ; la résolution de la scène remplace celle du projet. La
structure persistée est `EngineSettings` : `values` (réglages par nom de champ), `quality` (`preset`,
`groups`, `resolution`), `physics`, écrite dans le fichier du projet ou celui de la scène.

Application sur un monde vivant (`applyEngineSettings`), en quatre phases dans cet ordre : (1) le préréglage
(un préréglage que la dernière écriture posait et que celle-ci omet rend le monde à `auto`), (2) les groupes
qui suivent le préréglage, (3) les valeurs, (4) les groupes à niveau propre. Puis la résolution, seulement si
elle a changé (la réécrire relancerait le budget d'image). Ce que la dernière écriture posait et que celle-ci
omet retourne à son origine : réglage de famille au préréglage, option du monde à son défaut du schéma, préréglage
à `auto`, groupe à son préréglage.

**Piège connu** : un réglage de `values` dont le groupe est sur un niveau nommé est enregistré mais sans
effet (la phase 4 le réécrit). `engine.setSettings` le dit dans `noEffect` ; l'éditeur calcule la liste
(`levelWritten`, `settingFacts.ts`).

**Utilisateur final.** Aucune préférence de qualité de joueur n'est persistée par le moteur ni par le jeu
exporté (`runtime/gameSettings.ts` lu ; menu d'options de jeu `[à vérifier]`). Seuls états gardés hors projet :
la mesure du GPU (stockage local, par adaptateur) et les réglages de l'éditeur. La couche `editor` du registre
est celle de l'éditeur hôte, jamais celle d'un joueur.

### 4.5 Schéma généré

`scripts/engine-schema.ts` (`pnpm engine:schema`) écrit `public/engine/schema.json` à partir des tables du
moteur, de sorte qu'il ne dérive pas.

| Bloc | Contenu |
|---|---|
| `families` (53) | nom, membre du monde, groupe de qualité, module éventuel, champs avec type, défaut, bornes, unité |
| `world` | options du monde hors famille |
| `quality` | `presets` (`auto` plus cinq), `groups` (8), `levels` (`preset` plus cinq), `resolutionModes` (5), `levelWrites` (table exacte par groupe, niveau, réglage) |
| `diagnostics` (85), `compiler`, `tools` (70), `objectDefaults`, `ragdoll`, `cameraPostProcess`, `sky`, `collision`, `objects`, `vehicleKinds`, `modules` (10) | le reste de la surface |

Les phrases d'aide anglaises (environ 500 Kio) sont écrites à part (`schema-descriptions.json`, nommé par le
schéma avec son empreinte) : le schéma de démarrage passe de 738 à 215 Kio (163 à 32 Kio compressé). L'éditeur
en tire ses formulaires : la page `QualitySettings` de la fenêtre de réglages (préréglage, puis un menu par
groupe avec « Préréglage (niveau) »), le panneau `QualityPanel` (préréglage et mesure, résolution, groupes,
débogage), la fenêtre de 1 800 champs. Les aides de chaque niveau, groupe et mode sont dans
`i18n/*/panels.json`.

**Modules.** Le schéma liste dix modules (`sky`, `stats`, `physics`, `terrain`, `particles`, `audio`,
`animation`, `effects` avec parties `bloom`, `depthOfField`, `motionBlur`, `outline`, `benchmark`, `guides`) ;
la documentation en cite d'autres (`ambientOcclusion`, `fog`, `reflections`, `sampledLights`,
`pathTracing`, `worldPartition`). Éteints par défaut : le ciel, les statistiques, la physique, le tracé de
chemin, l'éclairage échantillonné. Un module éteint est gratuit et ne récupère aucun fichier ; la source
`quality` peut en allumer un.

