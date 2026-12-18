# trillion3d-niveaux-de-rendu — 2. La table complète … 2.11 Résolution
Index : [trillion3d-niveaux-de-rendu.md](../trillion3d-niveaux-de-rendu.md)

## 2. La table complète

« = défaut » : le niveau n'écrit pas ce réglage, qui garde sa valeur par défaut (colonne `max`). Les
valeurs viennent de `QUALITY_LEVELS`. La colonne « Famille » est la famille de réglages (`world.<famille>`).

> **Avertissement général (DEC-071).** Ces tables sont des constats de Trillion3D. La plus grande part de
> leurs valeurs vient des rangées de l'app de référence (le code les appelle « la référence », et le dit dans les
> commentaires de chaque famille de réglages) : elles sont de classe 1, elles ne se reprennent pas, ni par
> commodité ni comme point de départ. Les rares valeurs de classe 3 (écarts déclarés du mainteneur) sont
> nommées dans la note de leur table. Chaque table porte sa propre note de provenance, et la table 10.0
> fait foi. Ce qui reste utile, c'est la forme : quels réglages un niveau écrit, lesquels il laisse au défaut.

### 2.1 Distance d'affichage et géométrie (`viewDistance`)

> Provenance : les échelles 0,4 / 0,6 / 0,8 / 1 et la valeur 10 de `cinematic` sont celles de la référence
> (l'app de référence) selon le code, qui parle de sa « dernière rangée ». Elles ne se reprennent pas.

| Réglage | Famille | smooth | balanced | fine | max (défaut) | cinematic |
|---|---|---|---|---|---|---|
| `cutViewDistanceScale` | cut | 0.4 | 0.6 | 0.8 | 1 | 10 |

- `cutViewDistanceScale` multiplie la distance de dessin de chaque objet. Le groupe n'écrit aucun autre
  réglage du cut : ni l'erreur géométrique (`pixelError`, 1), ni le biais de LOD, ni les plafonds de listes.
  **Aucun niveau ne dégrade la finesse de la géométrie**, en accord avec la règle « aucune perte d'image »
  (section 5).
- Les familles `raster`, `streaming`, `worldStreaming`, `dynamicResolution`, `animation`, `hiz` et
  `tessellation` sont rangées dans ce groupe mais **aucun niveau n'en écrit un réglage**. Leurs défauts
  sont en 5.4.
- `pixelError` n'a des valeurs par niveau que dans le banc de test de la mécanique (`quality.fixture.ts` :
  8, 4, 1 pour `smooth`, `balanced`, `fine`). En production il reste à 1.

### 2.2 Anticrénelage temporel (`edgeSmoothing`)

> Provenance : le message du commit `81a7a3f50b` (20 octobre 2026) dit que la passe temporelle suit les passes
> de la référence (l'app de référence), avec des niveaux de qualité ; le commentaire du code les appelle « les niveaux
> d'échelonnement 0 à 3 » de l'anticrénelage, et dit que chaque réglage de la passe a le défaut de la
> référence. **Classe 1** : les niveaux, leurs boutons et l'écart de `cinematic` (l'historique en
> demi-flottants) ne se reprennent pas. **Classe 2** : les noms `low`, `medium`, `high`, `max` (étiquettes
> des rangs, comme pour les niveaux de rendu, § 10.0). Ce qui est propre au mainteneur dans cette table
> n'a pas été séparé `[à vérifier]`.

| Réglage | Famille | smooth | balanced | fine | max (défaut) | cinematic |
|---|---|---|---|---|---|---|
| `antialiasing` | temporal | low | medium | high | max | max |
| `temporalHistoryPacked` | temporal | = défaut | = défaut | = défaut | oui | non |

Les niveaux sont ceux de la passe temporelle (`TAA_LEVEL_KNOBS`). `off` n'est écrit par aucun préréglage.

| Bouton du niveau | low | medium | high | max |
|---|---|---|---|---|
| Rejet du scintillement | non | non | oui | oui |
| Échantillons de l'anticrénelage spatial par côté | 0 | 3 | 3 | 8 |
| Noyau qui déplace son voisin lointain | non | non | oui | oui |
| Résolution de l'historique, % de l'affichage | 100 | 100 | 100 | 200 |
| Résurrection de l'historique après désocclusion | non | oui | oui | oui |
| Champ de reprojection | non | non | oui | oui |
| Détection de la géométrie fine | non | non | non | non |

La détection de la géométrie fine (`temporalThinGeometry`) est un réglage hors niveau, éteint partout.
Trois réglages (`temporalResurrection`, `temporalReprojectionField`, `temporalShadingRejectionFlickering`)
valent `level` par défaut : ils suivent le niveau, ou le forcent (`on`, `off`). `cinematic` garde
l'historique en demi-flottants (`temporalHistoryPacked` non) au lieu du format 11-11-10 ; son autre
différence d'origine, un préfiltre, n'a pas de réglage.

### 2.3 Ombres et brouillard volumétrique (`shadows`)

| Réglage | Famille | smooth | balanced | fine | max (défaut) | cinematic |
|---|---|---|---|---|---|---|
| `shadowDistanceScale` | shadows | 0.6 | 0.7 | 0.85 | 1 | 1 |
| `shadowNearLevels` | shadows | 1 | 1 | 4 | 10 | 10 |
| `shadowOverlapScale` | shadows | 0 | 0.25 | 0.8 | 1 | 1 |
| `shadowFarField` | shadows | non | non | oui | oui | oui |
| `shadowMarkCoarsePagesLocal` | shadows | 2 | 2 | 2 | 1 | 1 |
| `shadowResolutionLodBiasDirectional` | shadows | 0 | 0 | -1.5 | -1.5 | -1.5 |
| `shadowResolutionLodBiasDirectionalMoving` | shadows | 0 | 0 | 0 | -1.5 | -1.5 |
| `shadowResolutionLodBiasLocal` | shadows | 1 | -1 | -1 | -1 | -1 |
| `shadowResolutionLodBiasLocalMoving` | shadows | 2 | 2 | 1 | 1 | 0 |
| `shadowRayCountDirectional` | shadows | 0 | 0 | 0 | 0 | 0 |
| `shadowSamplesPerRayDirectional` | shadows | 2 | 2 | 4 | 4 | 8 |
| `shadowRayCountLocal` | shadows | 0 | 0 | 0 | 0 | 0 |
| `shadowSamplesPerRayLocal` | shadows | 2 | 2 | 4 | 4 | 8 |
| `shadowMaxPhysicalPages` | shadows | 512 | 512 | 2048 | 4096 | 8192 |
| `shadowMaxResolution` | shadows | 512 | 1024 | 1024 | 2048 | 4096 |
| `shadowQuality` | shadows | 0 | 3 | 5 | 5 | 5 |
| `volumetricFogQuality` | volumetricFog | off | off | low | high | ultra |

- `shadowQuality` est le portail unique : à 0, **aucune ombre n'est faite** (ni carte, ni page, ni trace,
  ni pool ; les ombres de contact et de capsule disparaissent avec). `smooth` écrit 0 : pas d'ombre du tout.
  Le texte d'aide de l'éditeur dit « ombres courtes » : inexact (section 8).
- Le pool est de 4096 pages au défaut ; 8192 demande une liaison de 512 Mio, et un appareil qui en accorde
  moins reçoit le plus grand pool qui tient.
- Les nombres de rayons d'ombre valent 0 partout : aucun lancer de rayons d'ombre par défaut (écart déclaré du mainteneur).
- Provenance : le commentaire de la table des réglages d'ombre dit que chaque réglage porte le nombre de la référence (l'app de référence) et les rangées de ses niveaux (`smooth` la première, `max` la quatrième, `cinematic` la cinquième), et que, quand le défaut de la référence diffère de la quatrième rangée, le défaut du réglage est celui de la rangée. **Classe 1** : les rangées de cette table, **pool de 4 096 pages compris** (la quatrième rangée ; l'arrondi en rangées de 128 pages est dit « règle de la référence »). **Classe 3**, écarts déclarés du mainteneur : les biais de résolution locaux dès `balanced` (30 octobre), le biais directionnel de `fine` (1er novembre), aucun rayon d'ombre par défaut (§ 8, § 10.0). Rien ne s'en reprend d'autre que la leçon des écarts.
- Chaque unité de biais de résolution sous 0 double la résolution. Les biais « en mouvement » s'appliquent
  à une lumière qui bouge ou vient d'être créée, avec retour au biais de repos en 10 images
  (`shadowLightActiveFrameCount`).
- `volumetricFogQuality` vit dans ce groupe. `cinematic` (`ultra`) donne des cellules de 4 pixels, 128
  tranches, 16 échantillons.

### 2.4 Lumière indirecte, sondes, cache de surface (`indirectLight`)

> Provenance : les commentaires du code disent que les niveaux des sondes d'écran et du cache de surface sont
> « les rangées d'échelonnement de la référence » (l'app de référence), de la plus basse rangée de l'éclairage global à
> sa rangée cinématique, et que les niveaux des reflets sont les rangées d'échelonnement de ses reflets.
> **Classe 1** : ces rangées et leurs valeurs ne se reprennent pas. **Classe 3** : les niveaux `balanced` et
> `fine` de reflets en `high`, un cran au-dessus de la rangée de la référence, écarts mesurés par le
> mainteneur (§ 8). **Classe 2** : les étiquettes `high`, `ultra`, `cinematic`, `medium`, et les lignes
> `skyLightIntensityScale` et les valeurs `bounce` hors niveau le plus bas, dont aucun commentaire lu ne dit
> l'origine `[à vérifier]`.

| Réglage | Famille | smooth | balanced | fine | max (défaut) | cinematic |
|---|---|---|---|---|---|---|
| `screenProbes` | indirectLight | off | high | high | ultra | cinematic |
| `bounce` | indirectLight | non | = défaut | = défaut | oui | = défaut |
| `skyLightIntensityScale` | skyQuality | 0.8 | 1 | 1 | 1 | 1 |
| `reflectionQuality` | reflections | off | high | high | ultra | cinematic |
| `finalGatherMethod` | indirectLight | = défaut | irradianceField | = défaut | screenProbes | = défaut |
| `screenProbeShortRangeAODownsampleFactor` | indirectLight | = défaut | 1 | = défaut | -1 | = défaut |
| `screenProbeOcclusionSlices` | indirectLight | = défaut | 1 | = défaut | -1 | = défaut |
| `screenProbeOcclusionFoliageStrength` | indirectLight | = défaut | 1 | = défaut | -1 | = défaut |
| `surfaceCacheAtlasSize` | surfaceCache | = défaut | 2048 | = défaut | 4096 | = défaut |
| `surfaceCacheCardTexelDensityScale` | surfaceCache | = défaut | 50 | = défaut | 100 | = défaut |
| `surfaceCacheCardMinResolution` | surfaceCache | = défaut | 2 | = défaut | 2 | = défaut |
| `surfaceCacheCardMaxResolution` | surfaceCache | = défaut | 256 | = défaut | 512 | = défaut |
| `surfaceCacheDirectLightingMaxLightsPerTile` | surfaceCache | = défaut | 4 | = défaut | 8 | = défaut |
| `surfaceCacheDirectLightingUpdateFactor` | surfaceCache | = défaut | 128 | = défaut | 32 | = défaut |
| `surfaceCacheRadiosityUpdateFactor` | surfaceCache | = défaut | 128 | = défaut | 64 | = défaut |
| `surfaceCacheRadiosityProbeSpacing` | surfaceCache | = défaut | 4 | = défaut | 4 | = défaut |
| `surfaceCacheRadiosityHemisphereProbeResolution` | surfaceCache | = défaut | 3 | = défaut | 4 | = défaut |
| `translucencyGiGridPixelSize` | translucencyGi | = défaut | 128 | 64 | 32 | = défaut |
| `translucencyGiTraceFromVolume` | translucencyGi | = défaut | non | non | oui | = défaut |
| `translucencyGiShareRadianceCacheWithOpaque` | translucencyGi | = défaut | oui | = défaut | non | = défaut |
| `translucencyGiSpatialFilter` | translucencyGi | = défaut | non | = défaut | oui | = défaut |
| `translucencyGiRadianceCacheGridResolution` | translucencyGi | = défaut | 12 | = défaut | 24 | = défaut |
| `translucencyGiRadianceCacheNumProbesToTraceBudget` | translucencyGi | = défaut | 30 | 70 | 100 | 350 |
| `translucencyGiTracingResolution` | translucencyGi | = défaut | = défaut | = défaut | 3 | 4 |
| `translucencyGiRadianceCacheProbeResolution` | translucencyGi | = défaut | = défaut | = défaut | 8 | 16 |

Trois réglages pilotent des tables de boutons internes, qui sont le vrai contenu de chaque niveau.

**Niveaux des sondes d'écran** (`SCREEN_PROBE_LEVEL_KNOBS`). `off` n'éclaire rien.

| Bouton | high | ultra (défaut) | cinematic |
|---|---|---|---|
| Côté de la tuile d'une sonde, en pixels | 32 | 16 | 8 |
| Sondes adaptatives par tuile | 16 | 8 | 4 |
| Rayons par côté de l'octaèdre | 8 | 8 | 16 |
| Format de l'irradiance | octaédrique | harmoniques sphériques 3 | harmoniques sphériques 3 |
| Interpolation stochastique | oui | non | non |
| Largeur de gigue, en tuiles | 1 | 1 | 0,5 |
| Occlusion de courte portée : réduction | 2 | 1 | 1 |
| Occlusion de courte portée : pyramide de profondeur | oui | non | non |
| Occlusion de courte portée : puissance du premier plan | 1,5 | 1 | 1 |
| Occlusion de courte portée : tranches | 2 | 2 | 2 |
| Occlusion de courte portée : force sur le feuillage | 0,7 | 0,7 | 0,7 |
| Normale courbée | non | oui | oui |
| Résolution de la carte de rayonnement d'une sonde mondiale | 16 | 32 | 32 |
| Sondes du cache de rayonnement tracées par image | 100 | 150 | 350 |
| Lumière de la face arrière du feuillage | non | oui | oui |

`balanced` écrit en plus la méthode de rassemblement `irradianceField` (le champ d'irradiance rassemble la
lumière des surfaces opaques sur les sondes du niveau `high`) et un cache de surface plus petit. `smooth`
écrit `screenProbes` à `off` et `bounce` à non.

**Rangées du cache de surface** (`SURFACE_CACHE_LEVEL_ROWS` et le préréglage `balanced`).

| Réglage | défaut (`ultra`, `cinematic`) | rangée `high` | écrit par `balanced` |
|---|---|---|---|
| `surfaceCacheAtlasSize` | 4096 | 3584 | 2048 |
| `surfaceCacheCardTexelDensityScale` | 100 | 100 | 50 |
| `surfaceCacheCardMinResolution` | 2 | 4 | 2 |
| `surfaceCacheCardMaxResolution` | 512 | 512 | 256 |
| `surfaceCacheDirectLightingMaxLightsPerTile` | 8 | 4 | 4 |
| `surfaceCacheDirectLightingUpdateFactor` | 32 | 64 | 128 |
| `surfaceCacheRadiosityUpdateFactor` | 64 | 128 | 128 |
| `surfaceCacheRadiosityProbeSpacing` | 4 | 8 | 4 |
| `surfaceCacheRadiosityHemisphereProbeResolution` | 4 | 3 | 3 |

La rangée `high` n'est pas écrite par le niveau `fine` (qui n'écrit que `screenProbes: high`) : elle est lue
quand le niveau des sondes vaut `high` et que la page ne nomme pas le réglage. Seul `balanced` écrit des
valeurs de cache dans le registre.

**Reflets** (`REFLECTION_LEVEL_KNOBS`). Les reflets n'ont pas de groupe propre : `reflectionQuality` est un
réglage de `indirectLight`. `smooth` écrit `off`, `balanced` et `fine` `high`, `max` laisse `ultra`,
`cinematic` écrit `cinematic`. `off` ne trace rien.

| Bouton | medium | high | ultra (défaut) | cinematic |
|---|---|---|---|---|
| Côté du bloc de pixels qui trace un rayon | 2 | 2 | 1 | 1 |
| Rayons voisins lus à la reconstruction | 3 | 3 | 5 | 5 |
| Poids minimal des voisins | 1 | 1 | 0 | 0 |
| Rugosité maximale du feuillage tracé | 0,2 | 0,2 | 0,4 | 0,4 |
| Rugosité maximale, spéculaire rugueux des sondes, feuillage | 0,4 | 0,4 | 0,8 | 0,8 |
| Couche avant des transparents autorisée | non | oui | oui | oui |
| Couche avant tracée quoi qu'en dise le projet | non | non | non | oui |
| Rayons au-delà de l'écran (champ de distance, trace d'écran lointaine, cache de rayonnement) | non | oui | oui | oui |

`medium` (reflets d'écran seuls) reste utilisable par un projet mais aucun préréglage ne l'écrit depuis
le 31 octobre 2026.

**GI des translucides** (`TRANSLUCENCY_GI_PRESET_LEVELS`, tableau ci-dessus). `smooth` n'écrit rien (ses
sondes d'écran sont éteintes). `balanced` : cellules de 128 pixels, pas de marche depuis le volume, pas de
filtre, cache partagé avec l'opaque, grille de 12, 30 sondes par image. `fine` : cellules de 64 pixels, pas
de marche, 70 sondes. `cinematic` : résolution de tracé 4, sonde de 16 texels, 350 sondes.

### 2.5 Textures et mémoire (`textures`)

> Provenance : le commentaire du code dit que ces niveaux sont les rangées 0 à 2 de la qualité des textures
> de la référence (l'app de référence), les rangées haute et `cinematic` gardant les défauts. Ne se reprennent pas.

| Réglage | Famille | smooth | balanced | fine | max (défaut) | cinematic |
|---|---|---|---|---|---|---|
| `textureMaxAnisotropy` | textureFiltering | 1 | 2 | 4 | 8 | = défaut |
| `virtualTextureMaxAnisotropy` | textureFiltering | 4 | 4 | 8 | 8 | = défaut |

Le groupe ne règle que l'anisotropie. `textureMaxAnisotropy` borne le sampler des textures non diffusées en
continu (les nuages) ; `virtualTextureMaxAnisotropy` borne les lectures et les demandes de tuiles des
textures virtuelles, arrondi à la puissance de deux inférieure. Une anisotropie basse demande aussi moins
de tuiles. `cinematic` écrit `{}` : 8, le défaut, que le réglage peut monter à 16. **Aucun niveau ne règle
la taille des pools mémoire ni la résolution des textures** : cela relève des budgets (section 5).

### 2.6 Post-traitement (`imageEffects`)

> Provenance : les commentaires du code disent, famille par famille, que chaque réglage a le défaut de la
> référence (l'app de référence) et que les niveaux écrivent ses propres rangées d'échelonnement : le bloom (nombre de
> flous gaussiens 3 / 3 / 4 / 5 / 6, « la dernière rangée de la référence » pour `cinematic`), le flou
> gaussien, le flou de mouvement (échantillons 4 / 8 / 12 / 16), la profondeur de champ, la courbe filmique
> et ses réglages, l'occlusion ambiante, l'étalonnage. **Classe 1** pour toute la table : elle ne se
> recopie pas. Aucune ligne n'est un écart déclaré du mainteneur.

| Réglage | Famille | smooth | balanced | fine | max (défaut) | cinematic |
|---|---|---|---|---|---|---|
| `motionBlurQuality` | motionBlur | off | high | high | veryHigh | veryHigh |
| `motionBlurHalfResGather` | motionBlur | oui | oui | non | non | non |
| `bloomQuality` | bloom | high | high | highest | highest | highest |
| `bloomScreenPercentage` | bloom | 25 | 35.355 | 50 | 50 | 100 |
| `gaussianFastBlurThreshold` | gaussianBlur | 0 | 2 | 3 | 100 | 100 |
| `gaussianSampleScale` | gaussianBlur | 0.6 | 0.7 | 0.8 | 1 | 1 |
| `depthOfFieldQuality` | depthOfField | off | = défaut | = défaut | on | on |
| `tonemapperQuality` | film | 0 | 2 | 5 | 5 | 5 |
| `chromaticAberrationQuality` | film | off | off | high | high | high |
| `ambientOcclusionLevels` | ambientOcclusion | 0 | -1 | -1 | -1 | -1 |
| `ambientOcclusionMaxQuality` | ambientOcclusion | 0 | 60 | 100 | 100 | 100 |
| `ambientOcclusionMipLevelFactor` | ambientOcclusion | 1 | 1 | 0.6 | 0.4 | 0.4 |
| `ambientOcclusionRadiusScale` | ambientOcclusion | 1.2 | 1.5 | 1.5 | 1 | 1 |
| `lightShafts` | skyQuality | non | non | oui | oui | oui |
| `depthOfFieldGatherDivisor` | depthOfField | = défaut | 2 | 2 | 2 | 1 |
| `depthOfFieldAccumulator` | depthOfField | = défaut | low | low | high | high |
| `depthOfFieldPostfilter` | depthOfField | = défaut | max | max | median | median |
| `depthOfFieldGatherBokeh` | depthOfField | = défaut | non | non | non | oui |
| `depthOfFieldRingCount` | depthOfField | = défaut | 3 | 4 | 4 | 5 |
| `depthOfFieldForegroundScatter` | depthOfField | = défaut | off | additive | additive | additive |
| `depthOfFieldBackgroundScatter` | depthOfField | = défaut | off | additive | occlusion | occlusion |
| `depthOfFieldRecombine` | depthOfField | = défaut | off | off | low | high |
| `depthOfFieldTemporalQuality` | depthOfField | = défaut | low | low | high | high |
| `depthOfFieldMaxForegroundRadius` | depthOfField | = défaut | 0.006 | 0.012 | 0.025 | 0.025 |
| `depthOfFieldMaxBackgroundRadius` | depthOfField | = défaut | 0.006 | 0.012 | 0.025 | 0.025 |
| `depthOfFieldScatterBokeh` | depthOfField | = défaut | = défaut | non | oui | oui |
| `depthOfFieldScatterMaxRatio` | depthOfField | = défaut | = défaut | 0.04 | 0.1 | 0.25 |
| `depthOfFieldRecombineBokeh` | depthOfField | = défaut | = défaut | = défaut | non | oui |
| `ambientOcclusionHorizonAngles` | ambientOcclusion | = défaut | = défaut | = défaut | 2 | 4 |
| `lutSize` | colorGrading | = défaut | = défaut | = défaut | 32 | 64 |
| `lutShaper` | colorGrading | = défaut | = défaut | = défaut | log | pq |

- `depthOfFieldQuality` n'est écrit qu'à `off` (`smooth`) et à `on` (`cinematic`) ; `balanced` et `fine`
  gardent `on` et écrivent les réglages d'une passe qui reste active.
- `tonemapperQuality` va de 0 à 5 ; le commentaire du code décrit `smooth` sans vignette, grain ni
  frange, `balanced` avec vignette seule, `fine` et au-delà avec les trois.
- `lightShafts` (rayons de lumière du ciel) est un réglage de la famille `skyQuality` rangé dans ce groupe.
- `ambientOcclusionLevels` à 0 : aucune occlusion dessinée. L'occlusion ne se dessine que là où le rebond est
  coupé ; `smooth` coupe le rebond et éteint aussi l'occlusion : ce niveau n'a ni rebond ni occlusion.
- `cinematic` écrit en plus la taille de la table de couleurs (`lutSize` 64), son adressage (`lutShaper`
  `pq`) et les deux réglages du flou gaussien.

### 2.7 Ciel, atmosphère, translucides, sous-surface (`effects`)

> Provenance : le code dit que les niveaux du ciel sont les rangées 0, 1, 2 et la cinquième de la référence
> (l'app de référence), que les niveaux du volume de translucidité sont ses rangées d'effets 0 et 1 (24 et 32), et que
> ceux de la diffusion sous la surface sont ses propres rangées. **Classe 1** pour toute la table : elle ne
> se recopie pas.

| Réglage | Famille | smooth | balanced | fine | max (défaut) | cinematic |
|---|---|---|---|---|---|---|
| `aerialFastOnOpaque` | skyQuality | oui | oui | oui | oui | non |
| `skyTableFast` | skyQuality | oui | oui | oui | oui | non |
| `transmittanceSamples` | skyQuality | 10 | 10 | 10 | 10 | 30 |
| `multiScatterSamples` | skyQuality | 15 | 15 | 15 | 15 | 20 |
| `aerialSamplesPerSlice` | skyQuality | 1 | 1 | 2 | 4 | 8 |
| `aerialDepthSlices` | skyQuality | 8 | 16 | 16 | 16 | 32 |
| `skyTableSamplesMin` | skyQuality | 2 | 4 | 4 | 4 | 4 |
| `skyTableSamplesMax` | skyQuality | 16 | 32 | 64 | 128 | 256 |
| `atmosphereSamplesMin` | skyQuality | 2 | 4 | 4 | 4 | 8 |
| `atmosphereSamplesMax` | skyQuality | 16 | 32 | 64 | 128 | 256 |
| `transmittanceSmallFormat` | skyQuality | oui | non | non | non | non |
| `translucencyVolumeDim` | translucencyVolume | 24 | 32 | = défaut | 64 | = défaut |
| `translucencyVolumeBlur` | translucencyVolume | non | non | = défaut | oui | = défaut |
| `subsurfaceScale` | subsurfaceScattering | 0 | 0.75 | 1 | 1 | 1 |
| `subsurfaceSampleSet` | subsurfaceScattering | 0 | 0 | 1 | 2 | 2 |
| `subsurfaceRecombineQuality` | subsurfaceScattering | 0 | 0 | -1 | 1 | 1 |
| `subsurfaceHalfResolution` | subsurfaceScattering | oui | oui | oui | non | non |

`cinematic` marche le ciel et la brume sur les surfaces opaques au lieu de lire leurs tables
(`aerialFastOnOpaque` et `skyTableFast` à non), avec plus d'échantillons et des tables plus fines. Aucun
niveau n'écrit un réglage de nuage. Les niveaux écrivent onze réglages de l'atmosphère, le volume de
translucidité (`smooth` et `balanced` seuls) et quatre réglages de la diffusion sous la surface.

### 2.8 Végétation (`foliage`)

> Provenance : groupe, noms de réglages et valeurs 0 / 0,4 / 0,8 repris du groupe de qualité de végétation
> de l'app de référence (message du commit `50653f063e`, et commentaire du code : « les rangées de la référence »). Ils ne
> se reprennent pas ; seule la mécanique (une densité qui n'écrit que les copies concernées) est une notion.

| Réglage | Famille | smooth | balanced | fine | max (défaut) | cinematic |
|---|---|---|---|---|---|---|
| `foliageDensityScale` | foliage | 0 | 0.4 | 0.8 | 1 | = défaut |
| `grassDensityScale` | foliage | 0 | 0.4 | 0.8 | 1 | = défaut |

- `foliageDensityScale` : part des copies d'un modèle (celles qui acceptent la mise à l'échelle par densité,
  `enableDensityScaling`) qui est dessinée ; la copie `i` l'est seulement si son nombre aléatoire n'est pas
  au-dessus de la densité. Un changement de densité réécrit ces copies seules.
- `grassDensityScale` : densité de l'herbe du terrain, multipliée par la densité propre de l'herbe.
- `viewDistance` met aussi à l'échelle les distances de coupe des copies.

### 2.9 Particules

> Provenance : le message du commit `74ce5e6b0c` (10 novembre 2026) dit que la part de débit par niveau de
> qualité reprend le mécanisme d'échelle de nombre d'émissions du système de particules de l'app de référence, et celui de
> `c6adb51d7d` que la coupe par distance reprend sa mise à l'échelle par appareil. Ce sont des mécanismes
> d'origine de l'app de référence : l'idée d'une part par niveau peut s'étudier ; ni les noms ni l'exemple chiffré ne se
> reprennent.

Les particules n'ont pas de groupe. Chaque émetteur peut porter une table `qualityShare` : la part de son
débit et de ses rafales émise à chaque niveau du **groupe `effects`**. Absent, 1 (tout) partout. Une rafale
émet sa part arrondie vers le bas, une particule au moins. Le niveau est relu à chaque image, de sorte qu'un
changement de qualité ou de mesure agit à l'image suivante. Une part qui ne nomme pas un niveau ou n'est pas
un nombre fini d'au moins 0 refuse le pool à l'image suivante (`PARTICLE_QUALITY`). Exemple documenté : un
quart du débit à `smooth`, la moitié à `balanced`, tout à `fine`, `max`, `cinematic`. La coupe par distance
(`cull` : `asleepAndClear`, `asleep`, `pause`) est une échelle d'effet distincte, hors niveau.

### 2.10 Physique

**Aucun niveau.** La physique ne se règle que par des enveloppes (5.5) et quelques options vivantes
(`simulationRange`, `fixedStep` 1/60, `restitutionThreshold` 10, `penetrationSlop` 0,02). Seuls s'adaptent à
la distance le LOD des ragdolls (8 simulés à la fois, les plus proches de l'œil) et le gel des corps
au-delà de `simulationRange`.

### 2.11 Résolution

> Provenance : les rapports 1,5 / 1,7 / 2 / 3 sont ceux, publics, des suréchantillonneurs du marché ; le
> choix de chaque part, la borne de 1/3 et le défaut sont réglés par le mainteneur (commits `b59b99182a`,
> `edb4bf62cc`, `d68e29fa00`). Classe 3 : ce choix des parts, la borne et le défaut sont du mainteneur, des
> notions à peser, à mesurer en natif (T3D-9) ; les rapports eux-mêmes sont publics.

La résolution n'est pas un groupe mais fait partie de la qualité (`world.quality.resolution`).

| Mode | Part de l'affichage par axe | Nom dans l'éditeur français | Pixels calculés |
|---|---|---|---|
| `native` | 1 | Native | 100 % |
| `sharp` | 1/1,5 = 0,667 | Qualité | 44 % |
| `mixed` | 1/1,7 = 0,588 | Équilibrée | 35 % |
| `fast` | 1/2 = 0,5 | Performance | 25 % |
| `turbo` | 1/3 = 0,333 | Ultra performance | 11 % |
| `standard` (résolution propre du moteur, défaut) | fraction par défaut de l'affichage (3.4) | Selon la vue | variable |

Chaque mode se dessine à sa part propre, fixe ou comme plafond d'une échelle dynamique. La borne basse
d'une page est 1/3 (`MIN_RENDER_SCALE`). Les noms de code reprennent les rapports publics des
suréchantillonneurs (1,5, 1,7, 2, 3). L'éditeur écrit l'échelle libre en pour cent entier de 33 à 100.

