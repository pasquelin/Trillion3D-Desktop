# trillion3d-geometrie-et-lod — 7. Réglages … 7.4 Réglages du runtime
Index : [trillion3d-geometrie-et-lod.md](002-etudes-trillion3d-geometrie-et-lod.md)

## 7. Réglages

### 7.1 Réglages de maillage du compilateur (`meshBuild`, extras de maillage, règles `objects`)

Par réglage, le premier qui répond gagne : règle `objects` du job, `meshBuild`, `extras` du maillage,
défaut. Un réglage hors plage refuse le job (`INVALID_OPTIONS`) et change la clé.

| Réglage | Plage | Défaut | Effet |
|---------|-------|--------|-------|
| `storedTangents` | booléen | faux | les pages stockent des tangentes (pondérées 1/16 dans la simplification) |
| `recomputeNormals`, `recomputeTangents` | booléen | vrai, vrai | reconstruire tous les repères |
| `useMikkTSpace` | booléen | vrai | tangentes MikkTSpace |
| `computeWeightedNormals` | booléen | faux | aire × angle |
| `skinnedWeldPosition`, `Normal`, `Texture` | ≥ 0 | 2e-7 ; 2e-5 ; 1/1024 | soudure des maillages à os |
| `keptTriangles` | 0 à 1 | 1 | part de triangles du rognage |
| `trimmedError` | ≥ 0 (% de la taille) | 0 | erreur du rognage |
| `dropNearCollapsed` | booléen | faux | triangles à 200 nm |
| `alwaysResidentKib` | 0 à 4 294 967 295 | 0 | pages racines épinglées |
| `positionPrecision` | −20 à 43 | selon la densité, au moins 4 | cellule de `2^-n` cm |
| `normalPrecision` | 1 à 15 | 8 | bits par axe |
| `tangentPrecision` | 0 à 12 | 7 | bits d'angle |
| `shapePreservation` | `none`, `area`, `voxelize` | `none` | épaisseur du feuillage |
| `edgeLengthBound` | ≥ 0 | 0 | arêtes longues coûteuses |
| `holdTextureCoordinates` | booléen | faux | UV tenues, poids 0 |
| `voxelRays` | 0 à 1024 | 64 | rayons par voxel |
| `voxelLevel`, `voxelBackUp`, `voxelSeparable`, `voxelNdf`, `voxelOpacity` | | 0 ; 0 ; faux ; vrai ; faux | échantillonnage des voxels |
| `allowAssemblies` | booléen | faux | assemblages |
| `distanceField` (+ échelle, densité 0,2 voxel/cm, résolution 256) et `maxMeshCards` 12 | | | hors périmètre |
| `displacementMaps`, `displacementUvChannel` 0, `displacementEdgeSplit` `seams` | | | déplacement cuit |

### 7.2 Réglages de job et de partition

| Réglage | Défaut | Effet |
|---------|--------|-------|
| `scope` | requis (`slice`, `full`) | `slice` garde des instances entières jusqu'au budget |
| `triangleBudget`, `threads`, `ramBudgetMb` | voir 2.10 | |
| `partitionScheme` | `hashSet` | `spatialHash` hérité |
| `partitionGrid` | cellule 128 m, portée 256 m, priorité 0 | `false` : pas de streaming |
| `partitionGrids` | une grille | plusieurs grilles nommées |
| `objectSettings` | tout streame | `spatiallyLoaded`, `drawDistance`, `runtimeGrid`, `farField`, `hlodInclude`, `hlodInstance` |
| `hlod` | aucun | forme simple `{ levels (4), default (hlod0), assign }` ou forme experte |

### 7.3 Réglages d'une couche HLOD

| Réglage | Plage | Défaut | Effet |
|---------|-------|--------|-------|
| `builder` | `instanced`, `approximate`, `merge`, `voxel`, `simplify` | | |
| `parent`, `name`, `spatiallyLoaded` | | aucun ; ; vrai | |
| `cellSize`, `loadingRange` | m, > 0 | 256, 512 (spatialHash) ; selon le niveau (hashSet) | grille propre |
| `accuracy` | m | 1 | voxel de `approximate` |
| `deviation` | m | 0,1 | borne de simplification de la coque |
| `textureSize` | 16 à 8192, puissance de 2 | 1024 | côté d'atlas |
| `textureSizing` | `fixed`, `texelDensity`, `screenSize`, `drawDistance`, `biased`, `manual` | `drawDistance` (forme simple fusionnée) | |
| `lodSelection`, `lodScreenSize` | `calculate`/`lowest` ; 0 à 1 | `calculate` ; 0,25 | LOD par source |
| `clusterDag` | booléen | vrai (`merge`), faux (`approximate`, `simplify`) | un DAG par acteur |
| `disallowClusterDag` | booléen | faux | `instanced` au dernier LOD |
| `collapseEquivalentMaterials`, `mergeMaterials`, `bakeVertexColors` | | vrai ; faux ; faux | |
| `atlasGutter` | ≤ 64 | 2 (`merge`), 4 (`simplify`) | |
| `allowDistanceField` | booléen | vrai (`approximate`) | |
| `translucency`, `emptyTexels` | | `seenThrough`, `nearestChart` | |
| `sizeFilter`, `minExtent`, `minArea`, `minVolume` | | `none` | `instanced` |

Réglages de l'approximation (`approximation`), en bref : `voxelClamp` 64–1290 (1024),
`thicknessMultiplier` 1,5, `tinyPartMultiplier` 0,05, `windingThreshold` 0,01–0,99 (0,5),
`gapDistance` 0,1, `trianglesPerSquareMetre` 0,01 à max (2), `triangleCount` 16–2 147 483 647 (2000),
`hardNormalAngle` 60°, `uvAtlasStretch` 0–1 (0,1), `initialPatches` 250, `mergingThreshold` 1,5,
`maxAngleDeviation` 45°, capture `captureAnisotropy` 8. Réglages de `simplification` : `voxel` ≥ 0,001,
`gapWidth` 0, `hardAngle` 130, `gapSteps` 0–64 (7), `transferRays` `nearest`, `atlasGutter` 4.

### 7.4 Réglages du runtime

| Réglage | Plage | Défaut | Effet |
|---------|-------|--------|-------|
| `pixelError` | ≥ 0 | 1 | seuil en pixels |
| `cutViewDistanceScale` | ≥ 0 | 1 (0,4 smooth ; 0,6 balanced ; 0,8 fine ; 10 cinematic) | distances de dessin : seul réglage de géométrie lié au niveau de qualité |
| `cutFrustumCulling`, `cutOcclusionCulling`, `cutTwoPassOcclusion`, `cutMinLodCulling`, `cutDrawDistanceCulling`, `cutDistanceCullToSphereEdge`, `cutClipPlaneCulling` | booléens | vrai | |
| `cutLodBiasFollowsUpscale` / `Offset` / `Min` | | vrai / 0 / −2 | |
| `cutEdgeScaleBudgetMs`, `cutEdgeScaleMinPercent` | | 0 ; 30 | |
| `cutMaxNodes`, `cutMaxCandidateClusters`, `cutMaxVisibleClusters` | 1 à 2³¹−1 | 2 Mi ; 16 Mi ; 4 Mi | |
| `hardwareRasterEdgePixels`, `softwareRaster`, `depthBucketing` | | 32, vrai, vrai | |
| `streamingMaxPendingPages` / `MaxInstallsPerFrame` | ≥ 1 | 128 / 128 | |
| `streamingQualityMinPoolPercent` / `Max` / `MinScale` | 10–100 ; 10–100 ; 0,1–1 | 70 / 85 / 0,3 | |
| `streamingNumRetries`, `streamingMinRequests`, `streamingMaxRequests`, `streamingBandwidthLimit` | | 3 ; 65 536 ; 1 048 576 ; −1 | |
| `worldStreamingMaxLoadingCells` | | 4 | |
| `worldStreamingRadius`, `worldStreamingPriority`, `worldStreamingAngleWeight` | | 100 m ; 128 ; 0,4 | |
| `hlodEnabled`, `hlodForcedLevel`, `hlodWarmup` / `Frames` | | vrai ; −1 ; vrai / 5 | |
| `hlodWarmupTextureScale`, `hlodWarmupTextureClamp` | | 2 ; 2048 | |
| `geometryPoolBytes`, `texturePoolBytes`, `world.budget.gpu` | | 512 Mio, 512 Mio, 2 007 Mio | |

**Liens avec le niveau de qualité** : seul `cutViewDistanceScale` suit les niveaux : `smooth` 0,4, `balanced` 0,6, `fine` 0,8, `max` 1 (le défaut, rien d'écrit) et `cinematic` 10 (`qualityLevels.ts`). Ces échelles sont de classe 1, reprises de l'app de référence (12.0) ; les noms de niveaux sont de classe 2 (étude des niveaux de rendu, 10.0). Le seuil `pixelError` a ses préréglages propres (`source`, `high`, `balanced`). Le
benchmark matériel (`auto`) choisit un niveau mais n'a pas été lu en détail `[à vérifier]`.

---

