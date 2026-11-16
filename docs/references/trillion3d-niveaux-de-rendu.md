# Niveaux de rendu, réglages et budgets de Trillion3D

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait
> d'Unreal : des noms, des valeurs par défaut, l'architecture de la lumière indirecte et
> des ombres (DEC-037). Ces points ne se reprennent pas. Relire Trillion3D et remettre
> cette étude à jour avant de s'en servir (`docs/regles/11-trillion3d.md`, T3D-11).

Étude de référence pour le chantier P3 (renderer) de Trillion3D Desktop. Source : le moteur Trillion3D
(`Trillion3D-Motor`, état du 16 novembre 2026, dernier commit lu `4fa3b9d2d8`) et son éditeur
(`Trillion3D-Editor`). Trillion3D est le projet du même mainteneur : ses noms peuvent être repris
tels quels. Le document décrit ce qui existe, sans proposer d'architecture. Les valeurs viennent du
code (`qualityLevels.ts` et les tables `*_PRESET_LEVELS`) et du schéma généré de l'éditeur
(`schema.json`, bloc `quality.levelWrites`), qui concordent. Quand la documentation du moteur
contredit le code, le code est retenu et l'écart est signalé en section 8.

Dans les tableaux de la section 2, la colonne `max` est la valeur par défaut du moteur : le niveau
`max` n'écrit rien, il laisse chaque réglage à son défaut.

## 1. Ce qu'est un niveau de rendu dans Trillion3D

### 1.1 Le vocabulaire

Trillion3D n'a pas de « profil » ni de « tier » de qualité sous forme d'objet nommé. Il a un seul
mécanisme, **la qualité du monde** (`world.quality`), fait de quatre éléments.

| Élément | Valeurs | Portée | Fichier |
|---|---|---|---|
| Préréglage (`preset`) | `smooth`, `balanced`, `fine`, `max`, `cinematic` ; plus `auto` ; `custom` en lecture seule | tout le monde : chaque groupe prend le niveau de son nom | `runtime/qualityNames.ts` |
| Niveau d'un groupe (`QualityLevel`) | les mêmes cinq noms ; plus `preset` pour rendre le groupe au préréglage | un groupe | `runtime/qualityLevels.ts` |
| Groupe de qualité (`QualityGroup`) | huit groupes (1.2) | un domaine de rendu | `runtime/renderSettings.ts` |
| Résolution (`QualityResolution`) | cinq modes, une échelle, un drapeau dynamique | l'image, hors groupes | `session/world/quality.ts` |

Il y a donc **cinq niveaux**, du moins coûteux au plus coûteux : `smooth`, `balanced`, `fine`, `max`,
`cinematic`. Le préréglage `auto` n'est pas un niveau : c'est le choix « chaque groupe prend le niveau
que la mesure de la machine lui donne » (section 3). `custom` n'est jamais écrit : `world.quality.preset`
le renvoie quand au moins un groupe posé par la page diffère du préréglage. Les niveaux 0 à 3 de la
mesure sont `smooth` à `max` ; la mesure ne donne jamais `cinematic`.

La table reprend une échelle de qualité à cinq rangs d'un moteur du marché (les commentaires du code
parlent de « la référence » et de ses rangs 0 à 4 : le rang 3 est le défaut, le rang 4 est `cinematic`).
Trillion3D a dévié de cette échelle quand une mesure l'a justifié (section 8).

### 1.2 Les huit groupes

Le code compte **huit groupes**, pas sept : `foliage` a été ajouté le 11 novembre 2026 (commit
`50653f063e`). Un commentaire de l'éditeur (`QualityPanel.tsx`) et `audit-parite.md` disent encore
« sept groupes ».

| Groupe | Ce qu'il règle | Réglages écrits | Indice de la mesure (3.2) |
|---|---|---|---|
| `viewDistance` | distance d'affichage des objets ; héberge aussi, sans niveau, le cut, la diffusion en continu, la résolution dynamique, le raster | 1 | min(CPU, GPU), 18, 42, 105 |
| `edgeSmoothing` | anticrénelage temporel | 2 | GPU, 18, 42, 115 |
| `imageEffects` | flou de mouvement, bloom, flou gaussien, profondeur de champ, film, occlusion ambiante, étalonnage, rayons de lumière | 31 | GPU, 18, 42, 115 |
| `shadows` | ombres (cartes virtuelles), brouillard volumétrique | 17 | min(CPU, GPU), 18, 42, 105 |
| `textures` | anisotropie | 2 | GPU, 18, 42, 115 |
| `effects` | ciel et atmosphère, volume de translucidité, diffusion sous la surface | 17 | min(CPU, GPU), 18, 42, 105 |
| `indirectLight` | sondes d'écran, reflets, cache de surface, GI des translucides, lumière du ciel, rebond | 25 | GPU, 18, 42, 115 |
| `foliage` | densité des instances et de l'herbe | 2 | GPU, 18, 42, 115 |

Chaque réglage du moteur appartient à un groupe, même quand aucun niveau ne l'écrit : la table
`SETTING_FAMILIES` (`runtime/settingFamilies.ts`) range les 53 familles de réglages (`viewDistance` pour
le raster, la diffusion, le cut, la résolution dynamique, l'exposition ; `shadows` pour les lumières
spéciales ; `effects` pour l'eau, les cheveux, les translucides…). La famille `skyQuality` se répartit sur
trois groupes. Un réglage « déclaré par règle » n'est écrit par un niveau que si la table du groupe le
liste (`RULE_FIELDS`) ; les autres ne sont jamais touchés par un préréglage.

### 1.3 Les autres choses qui tiennent lieu de niveau

| Notion | Valeurs | Qui l'écrit | Fichier |
|---|---|---|---|
| Niveau d'anticrénelage (`antialiasing`) | `off`, `low`, `medium`, `high`, `max` ; défaut `max` | `edgeSmoothing` | `post/taa/levels.ts` |
| Niveau des sondes d'écran (`screenProbes`) | `off`, `high`, `ultra`, `cinematic` ; défaut `ultra` | `indirectLight` | `bounce/screenProbeLevels.ts` |
| Niveau des reflets (`reflectionQuality`) | `off`, `medium`, `high`, `ultra`, `cinematic` ; défaut `ultra` | `indirectLight` | `contracts/reflectionLevels.ts` |
| Qualité du brouillard volumétrique | `off`, `low`, `high` (défaut), `ultra` | `shadows` | `contracts/volumetricFogOptions.ts` |
| Mode de résolution | `native` 1, `sharp` 1/1,5, `mixed` 1/1,7, `fast` 1/2, `turbo` 1/3 | page ou éditeur | `runtime/qualityNames.ts` |
| Module (`world.modules`) | actif ou non, avec parties | page, éditeur, qualité, scène | `docs/sdk/modules.md` |
| Profils de banc `desktop`, `mobile` | affichage 4112×2294 ratio 2 ou 2532×1170 ratio 3 ; limites de l'appareil, ou limites minimales de la spécification WebGPU | le banc seul | `bench/dawn/report/profiles.ts` |

Les profils de banc ne sont pas des niveaux : ils décrivent ce que l'appareil accorde pour vérifier que
le moteur s'ouvre sur un appareil modeste. Ils ne fixent aucun réglage.

### 1.4 À quoi s'applique un niveau

- **Global au monde, puis par domaine** : un préréglage fixe tous les groupes ; un groupe peut ensuite
  prendre son niveau propre, qu'aucun préréglage ultérieur ne remplace.
- **Par appareil, indirectement** : seul `auto` dépend de l'appareil, par la mesure gardée par adaptateur.
- **Par projet et par scène, côté éditeur** : le projet porte un jeu de réglages moteur, chaque scène peut
  porter le sien par-dessus (section 4).
- **Par effet** : les particules déclarent une part de débit par niveau du groupe `effects` (2.9).
- **Pas de niveau pour la physique** : elle n'a que des budgets (section 5).

## 2. La table complète

« = défaut » : le niveau n'écrit pas ce réglage, qui garde sa valeur par défaut (colonne `max`). Les
valeurs viennent de `QUALITY_LEVELS`. La colonne « Famille » est la famille de réglages (`world.<famille>`).

### 2.1 Distance d'affichage et géométrie (`viewDistance`)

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
- Les nombres de rayons d'ombre valent 0 partout : aucun lancer de rayons d'ombre par défaut.
- Chaque unité de biais de résolution sous 0 double la résolution. Les biais « en mouvement » s'appliquent
  à une lumière qui bouge ou vient d'être créée, avec retour au biais de repos en 10 images
  (`shadowLightActiveFrameCount`).
- `volumetricFogQuality` vit dans ce groupe. `cinematic` (`ultra`) donne des cellules de 4 pixels, 128
  tranches, 16 échantillons.

### 2.4 Lumière indirecte, sondes, cache de surface (`indirectLight`)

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

## 3. Choix du niveau

### 3.1 Détection de l'appareil

- **Identité de l'adaptateur** : fabricant, architecture, dispositif et description, joints par une barre
  verticale (`adapterKey`). Elle sert à garder la mesure. Sans identité déclarée, aucun résultat n'est lu ni
  gardé : il serait celui de tout adaptateur inconnu.
- **Fonctionnalités** (`gpuCaps.ts`) : le moteur demande quatorze fonctionnalités optionnelles (horodatages,
  sous-groupes et leur contrôle de taille, demi-flottants, contrôle de coupure de profondeur, distances de
  coupe, mélange à double source, filtrage et mélange des flottants 32 bits, formats de textures de rang 1
  et 2, atomiques larges, rendu du format 11-11-10, premier indice d'instance indirect) et trois familles de
  compression (BC, ASTC, ETC2), chacune avec un repli (`nativeOrPolyfill`). **Aucune ne choisit un niveau.**
  Une seule agit sur les niveaux : sans horodatages, la mesure n'a pas d'indice GPU (tous les groupes
  restent à `max`) et la résolution dynamique ne s'adapte pas.
- **Limites** : le pool d'ombres tient compte de la liaison de stockage maximale de l'appareil.

### 3.2 Choix automatique au démarrage

Le préréglage par défaut est `auto`. Séquence :

1. Le monde lit le résultat gardé pour son adaptateur : clé `trillion3d.hardwareBenchmark` du stockage
   local de l'origine (mémoire de la page à défaut), un enregistrement avec version et adaptateur. La
   version courante est **3** ; une autre version, un autre adaptateur ou des indices qui ne sont pas des
   nombres positifs : résultat ignoré.
2. S'il existe, la première image est dessinée à ses niveaux ; rien n'est mesuré.
3. Sinon le monde **s'ouvre tout de suite avec chaque groupe à `balanced`** (`MEASURING_LEVEL`, « sûr sur
   toute machine »), mesure à côté des images (3 s au plus) et dessine ses niveaux à l'arrivée, comme tout
   changement de qualité : l'image n'attend jamais la mesure. Jamais sur une page cachée, dont les images
   ralenties fausseraient la mesure.
4. Cas limites : module `benchmark` éteint, résultat gardé lu sinon `max` partout ; mesure échouée ou
   arrêtée, `balanced` reste (« jamais `max` sur une supposition ») ; pas d'indice GPU, `max` partout.
5. Un préréglage nommé par la page ne lance aucune mesure.

La mesure s'exécute sur l'appareil que le monde utilise, une fois son travail terminé (un appareil propre
seulement si le monde n'en a pas), chaque passe soumise seule pour que les images voisines attendent une
passe au plus. Les mondes d'une page sur un même adaptateur partagent une mesure ; le dernier qui part
l'arrête.

**Contenu de la mesure** (`modules/benchmark`).

| Élément | Valeur |
|---|---|
| Tests processeur (worker) | `rayTriangle` (poids 1, 0,02561 s sur la machine d'indice 100) ; `fractal` (poids 1,5, 0,0286 s) |
| Tests graphiques | `aluNoise` (1 ; 1/4,601 s par milliard de pixels), `texture` (0,1 ; 1/7,447), `dependentTexture` (0,1 ; 1/3,847), `fill` (3 ; 1/25,463), `bandwidth` (1 ; 1/1,072), et deux tests de sommets de poids 0, `vertexAttributes` (1/1,537) et `vertexId` (1/1,767) |
| Taille | cibles carrées de 512 pixels, 200 000 primitives de base, 70 itérations, l'itération i demande (i/10 + 1) fois le travail |
| Travail demandé | 10 par défaut, entier de 1 à 1000 |
| Durée | 3000 ms au plus ; processeur 750 ms au plus ; sonde graphique à 15 % du travail dans le tiers du temps restant ; mesure dans le reste |
| Horloge grossière | le pas de l'horloge est le plus grand commun diviseur des écarts de timestamps ; le travail est multiplié par le pas en microsecondes (1000 au plus), puis borné pour tenir au moins trois itérations |
| Valeur robuste d'une série | premier tiers écarté, reste trié, moyenne d'une fenêtre élargie en dix pas depuis le milieu, gardée tant que son écart ne dépasse pas la moitié de la moyenne |
| Indice | 100 sur la machine d'indice ; moyenne des indices de tests pondérée par les poids |
| Multiplicateurs | `cpuMultiplier`, `gpuMultiplier`, 1 par défaut |

**De l'indice au niveau** (`benchmarkResult.ts`). Chaque groupe lit un indice (le GPU seul, ou le plus bas
des deux ; sans indice CPU, le GPU) et le compare à trois seuils : le niveau est le nombre de seuils que
l'indice atteint (0 à 3 : `smooth`, `balanced`, `fine`, `max`).

| Indice lu | Seuils des niveaux 1, 2, 3 | Groupes |
|---|---|---|
| min(CPU, GPU) | 18, 42, 105 | `viewDistance`, `shadows`, `effects` |
| GPU | 18, 42, 115 | `edgeSmoothing`, `indirectLight`, `imageEffects`, `textures`, `foliage` |

Un indice sous 18 donne `smooth`, de 18 à moins de 42 `balanced`, de 42 à moins de 105 (ou 115) `fine`, au
moins 105 (ou 115) `max`.

### 3.3 Mesure à la demande

`world.quality.benchmark(options)` relance la mesure, la garde pour l'adaptateur, la dessine et passe le
préréglage à `auto`. Le module `benchmark` est actif par défaut ; éteint (`world.modules.set('benchmark',
false)`), il ne récupère aucun code, ne démarre aucun worker, et la demande est refusée par `MODULE_OFF`.
Un monde déjà ouvert en `auto` **ne relit pas** le résultat qu'une autre mesure vient de produire : manque
noté « à ajouter au moteur » dans `ecarts-moteur.md` (une relecture `world.quality.reread()` ou un événement
du magasin des résultats).

### 3.4 Adaptation en cours de jeu

**Les niveaux ne changent pas pendant le jeu.** Après l'ouverture, un niveau change par la page, l'éditeur,
ou l'arrivée d'un résultat de mesure. Il n'y a ni baisse ni remontée automatique de niveau, donc pas
d'hystérésis sur les niveaux. L'adaptation à la charge porte sur la résolution et sur la pression des pools.

**Fraction de résolution par défaut** (`displayResolutionFraction`). Le nombre de pixels calculés suit trois
points, en images 16:9 : un affichage de 720 de haut calcule 720, un de 2160 calcule 1080, un de 4320 calcule
1440 ; entre deux points, interpolation linéaire sur le nombre de pixels ; au-delà des extrêmes, le rapport du
palier. La fraction par axe est la racine carrée du rapport : 1 jusqu'à 720 de haut, environ 0,73 en
1920×1080, 0,5 en 3840×2160 et au-delà. L'image est reconstruite à l'affichage par l'anticrénelage
temporel, ou par interpolation cubique si la passe est éteinte.

**Garde à 30 images par seconde** (commit `8d7370ae9e`, 14 novembre). Sans échelle demandée, l'échelle reste à
la fraction par défaut tant que les images tiennent 30 par seconde. En dessous, la garde baisse l'échelle par
seizièmes entiers de la fraction, le moins qui ramène la médiane des derniers temps GPU sous la cible de 30
images par seconde (son intervalle moins le travail de l'appareil à côté de l'image, avec un dixième de
marge), dès que la médiane la dépasse ; elle rend les seizièmes d'un coup quatre secondes après que le coût a
laissé un dixième de marge. Un pas recommence la fenêtre de jugement (cinq temps au moins). Elle ne
s'exerce jamais quand l'horloge du monde est la sienne (pas fixe, mode référence), ni sur une échelle que la
page nomme. Chaque pas relance l'historique des sondes d'écran (quelques images de grain).

**Résolution dynamique** (échelle `'auto'`, `{ min, max }` ou `quality.resolution.dynamic`) : le contrôleur
ajuste l'échelle d'après le temps GPU de l'image contre un budget.

| Réglage (`world.dynamicResolution`) | Défaut | Borne |
|---|---|---|
| `dynamicResolutionFrameTimeBudgetMs` | 0 : intervalle du plafond d'images, ou le visé s'il est plus lent | ≥ 0 |
| `dynamicResolutionThrottlingMaxPercent` | 0 (aucun) | 0 à 100 |
| `dynamicResolutionHeadroomPercent` | 10 | 0 à 99 |
| `dynamicResolutionOverBudgetHeadroomPercent` | 0 | 0 à 99 |
| `dynamicResolutionHistorySize` | 16 temps GPU | 1 à 4096 |
| `dynamicResolutionFrameWeightExponent` | 0,9 par image en arrière | ≥ 0 |
| `dynamicResolutionChangePeriod` | 8 temps GPU entre deux changements | ≥ 0 |
| `dynamicResolutionIncreaseAmortization` | 0,9 : une hausse va aux neuf dixièmes | 0 à 1 |
| `dynamicResolutionChangePercentThreshold` | 2 % : en dessous, pas de mouvement sauf à une borne | 0 à 100 |
| `dynamicResolutionMaxOverBudgetFrames` | 2 images de suite au-dessus du budget, lu 2 au moins | ≥ 0 |
| `dynamicResolutionUseCpuTimeLogic` | non | booléen |

Mécanique : chaque temps GPU de l'historique propose `fraction × cible / temps` (racine carrée du rapport
pour l'échelle), pondéré par l'exposant, coupé après les images consécutives au-dessus du budget ; la
moyenne pondérée est proposée. La cible est le budget moins la marge. Un historique entièrement au-dessus du
budget est oublié et déplace l'échelle aussitôt. Plancher de `'auto'` : le plus petit de 0,5 et de la moitié
des pixels de la fraction par défaut (environ 0,39 en 2880×1800, 0,35 dès 3840×2160). Le **visé**
(`scaleAim`) : quand le plancher ne tient pas le rafraîchissement, il prend le meilleur diviseur entier du
rafraîchissement que le plancher tient, jamais sous 30 images par seconde (120 Hz : 60, 40 ou 30 ; 60 Hz : 30 ;
144 Hz : 36 au plus lent), commence les images à cet intervalle et monte l'échelle au plus qu'il permet. Il
ralentit dès que le coût du plancher dépasse sa cible, accélère seulement quand un dixième d'une cible plus
rapide reste libre : un coût qui oscille autour d'une cible ne le retourne qu'une fois. **L'échelle ne suit
jamais la caméra** : une vue immobile est dessinée à l'échelle du contrôleur, comme une vue qui bouge. Sans
horodatages GPU, l'échelle reste à la fraction par défaut.

**Cadence** (`framePace.ts`, `world.maxFrameRate`, infini par défaut). Le plafond dessine un nombre entier de rafraîchissements ; au-delà, le coût des images (le plus grand de leur temps GPU et CPU, 1 ms au moins, lu sur deux secondes sans le plus coûteux) les espace en rafraîchissements entiers. Un monde à jour à chaque rafraîchissement n'est jamais ralenti.

**Pression des pools.**

| Pool | Mécanisme | Valeurs |
|---|---|---|
| Géométrie | échelle de l'erreur d'écran du cut, qui divise le seuil de pixels | descente × 0,97 après 2 mises à jour au-dessus de 85 % (`streamingQualityMaxPoolPercent`) ; montée × 1,01 après 30 mises à jour sous 70 % (`streamingQualityMinPoolPercent`) ; plancher `streamingQualityMinScale` 0,3 (plage 0,1 à 1) |
| Ombres | pool refait à la moitié des pages, jusqu'à un huitième ; regrandi quand la place revient (`shadow-pool-regrown`) | biais global de résolution |
| Pool refusé par l'appareil | refait à la moitié des octets, jusqu'au plancher | `gpu-out-of-memory` |

### 3.5 Changement à chaud

- Une écriture ne recharge rien : le registre appelle les crochets du réglage dont la valeur résolue a
  changé, qui écrivent dans la session ouverte et invalident l'image. Les réglages sont relus à chaque image ;
  un changement ne refait que ce dont il a besoin (un programme, une taille de cible).
- Un ensemble d'ombres qui change garde l'ensemble en place pendant que les programmes du suivant se
  compilent hors de l'image, puis l'échange ; un changement dont les programmes sont déjà compilés s'échange
  aussitôt.
- Un changement d'enveloppe physique rouvre la session physique, le monde reporté.
- Quelques réglages sont décidés à l'ouverture (`atOpen`) : une écriture ultérieure est refusée par son nom, la
  valeur reste (la lecture de l'ombre par les surfaces translucides, par exemple, qu'aucun niveau n'écrit).
- Un monde rouvert (perte de l'appareil) reprend le résultat gardé.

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

## 5. Budgets

### 5.1 Principes

Règles du dépôt (`CONTRIBUTING.md`, `AGENTS.md`) :

- **Aucune perte d'image** : jamais une résolution affichée ou une distance de dessin plus basse décidée par
  le moteur ; une image fixe converge vers le plein détail, le grossier est temporaire. Seuls les fluides
  peuvent baisser leur propre qualité pour tenir un budget (règle 1).
- **Budgets fixes, jamais lus de la machine** : la mémoire GPU totale n'est pas lue de l'appareil ; hors
  mémoire, un cran plus grossier, jamais un plantage ; un appareil perdu est reconstruit sans rechargement.
- **Borné par la vue**, pas par la taille du monde ; thread principal borné ; rien reconstruit à chaque image.

### 5.2 Budgets mémoire (`world.budget`)

| Budget | Défaut | Rôle |
|---|---|---|
| `gpu` | 2007 Mio | tous les pools GPU, divisé par `split` ; non réglé il ne fait que diviser, rien ne le plafonne ; réglé, il plafonne les allocations |
| `cpu` | 256 Mio (cache de pages) | ce que le monde garde en mémoire du processeur |
| `geometryPool` | 512 Mio | emplacements de pages de 128 Kio, pages racines dans la région racine ; plafonné par `geometryPoolCeiling` |
| `texturePool` | 512 Mio | tuiles de textures virtuelles, queues résidentes ; plafonné par `texturePoolCeiling` |
| `canvas` | 3840 × 2160 | plus grand tampon de dessin ; les cibles d'effets sont réservées à cette taille |
| `physics` | `DEFAULT_PHYSICS_BUDGET` | 5.5 |

Partage du total GPU : d'abord le pool d'ombres, les sondes de rebond et les cibles d'effets, puis la
géométrie et les textures jusqu'à leurs plafonds, à parts égales. Couverture racine et queues de textures
obligatoires. Le total non réglé finance l'image à pleine résolution avant les pools. Une écriture est bornée
par le plafond du pool et par ce que le total laisse, jamais sous les planchers ; deux écritures avant
l'image suivante donnent un seul rééquilibrage. Un canvas dessiné plus grand que celui déclaré n'est pas
réduit : le diagnostic `effect targets over budget` donne les octets au-delà. Plancher du pool de textures :
toutes les queues (une tuile par texture, 900 par couche) plus une tuile pour diffuser ; il grandit d'une
couche à la fois (`texture-pool-grown`).

### 5.3 Dépassement et refus

**Plus grossier, jamais refusé.** Ce qu'une vue demande au-delà d'un pool est dessiné plus grossier
(`coverageBudgetLimited`, `geometryPoolSaturated`) ; une valeur qui ne peut être tenue est bornée, avec la
raison dans `geometryPoolClamp` ou `texturePoolClamp` (`root-cover`, `scene`, `page-cap`, `minimum`,
`device-limit`, `ceiling`, ou nul). Refusés par nom :

| Code | Cas |
|---|---|
| `INVALID_GPU_BUDGET`, `INVALID_CPU_BUDGET`, `INVALID_GEOMETRY_POOL_BUDGET`, `INVALID_TEXTURE_POOL_BUDGET`, `INVALID_BUDGET_CANVAS` | pas des octets entiers au-dessus de 0, canvas pas en pixels entiers |
| `GPU_BUDGET_UNDER_MINIMUM`, `GPU_BUDGET_UNDER_SHADOW_POOL` | total sous les minima de couverture racine et de queues, ou sous la part fixe des ombres |
| `GEOMETRY_POOL_DEVICE_LIMIT`, `TEXTURE_POOL_DEVICE_LIMIT` | l'appareil ne tient pas la couverture racine ou les queues d'une voie |
| `WEBGPU_GEOMETRY_POOL_REFUSED`, `WEBGPU_TEXTURE_POOL_REFUSED`, `WEBGPU_FRAME_TARGETS_REFUSED` | l'appareil refuse un plancher ou les cibles d'image |
| `GPU_BUDGET_EXCEEDED` | allocation au-delà d'un total réglé : plus de nouvelle image, vidage et capture rejetés, terminal pour la session |
| `SURFACE_DEVICE_LIMIT` | limite de dimension de l'appareil |

**Mémoire insuffisante absorbée.** Aucune exception n'atteint la page : un pool refusé est refait à la moitié
de ses octets, jusqu'à son plancher ; une image qui attend un pool d'ombres est tenue ; des cibles d'une
nouvelle taille que le budget ne peut tenir laissent celles en place dessinées, la taille neuve redemandée
après une attente. `gpu-out-of-memory` nomme le pool, les octets demandés et accordés (`null` si même le
plancher est refusé). Pool d'ombres : moitié des pages, jusqu'à un huitième ; sinon les lumières ne lisent aucune
ombre, par nom, jusqu'au retour de la place. Un appareil perdu est récupéré sans rechargement ; un échec de
contenu est dit une fois (`content-refused`).

### 5.4 Budgets de temps et plafonds de travail

| Budget | Défaut | Application |
|---|---|---|
| Budget GPU de l'image (`dynamicResolutionFrameTimeBudgetMs`) | 0 : intervalle du plafond d'images, ou le visé | la résolution dynamique baisse l'échelle ; sur une échelle numérique, rien n'agit |
| Budget GPU du bord du cut (`cutEdgeScaleBudgetMs`) | 0 ; plancher `cutEdgeScaleMinPercent` 30 % | même historique, quand l'hôte en donne un |
| Dépôt de textures (`maxTextureUploadMsPerFrame`) | 1 ms | borne le temps de chargement de textures par image |
| Résolution dynamique des ombres | `shadowDynamicResolutionTimeBudgetMs` 0, `shadowDynamicResolutionLoadBudget` 0 | inactifs |
| Invalidation différée des ombres | `shadowDeferredInvalidationBudget` -1 | inactif |
| Sondes de rayonnement tracées par image | 100 (défaut du réglage) ; 100, 150, 350 aux niveaux `high`, `ultra`, `cinematic` | plafond par image |
| Cut : nœuds, clusters candidats, clusters visibles | 2 097 152 ; 16 777 216 ; 4 194 304 | au-delà, les clusters restants ne sont ni testés ni dessinés ; avertissement avec le haut-fond |
| Tessellation : patchs candidats et visibles | 2 097 152 chacun (plafond 134 217 727) | idem |
| Diffusion : demandes en attente, installations par image | 128, 128 | plafonds |
| Diffusion : demandes minimale et maximale | 65 536 à 1 048 576 | plage |
| Diffusion : nouvelles tentatives | 3 par URL et par session, puis `degraded` | jamais `fatal` |
| Diffusion : bande passante | -1 (aucune limite) | |
| Mesure du GPU | 3 s | 3.2 |

### 5.5 Budgets de la physique (`world.budget.physics`)

Une clé écrite qui diffère rouvre la session physique à cette taille, le monde reporté. Un dépassement lève
`PHYSICS_BUDGET` sur `world.physics.error` ; une valeur hors bornes lève `RangeError` à l'écriture.

| Clé | Défaut | Borne |
|---|---|---|
| `bodies` | 16 384 | 1 à 16 777 215 |
| `decorative` | 1024 | ≥ 0 |
| `ragdolls` | 8 (les plus proches de l'œil ; les autres sont relâchés) | ≥ 0 |
| `memoryBytes` | 128 Mio (la moitié pour la collision statique) | 32 Mio à 4 Gio |
| `bodyPairs` | 65 536 par pas | ≥ 1 |
| `contactConstraints` | 32 768 par pas | ≥ 1 |
| `contactEvents` | 4096 par pas ; au-delà, `stats.droppedEvents` | ≥ 1 |
| `threads` | 8 sur une page isolée entre origines (1 ailleurs), au plus les cœurs logiques moins ceux de la page | ≥ 1 |
| `softVertices` | 16 384 (quatre tissus de 64 × 64) | ≥ 0 |

### 5.6 Mémoire des ombres

Le pool d'ombres est de taille fixe (`shadowMaxPhysicalPages`, rangées de 128 pages, borné par la liaison de l'appareil) : il ne suit ni la vue ni son remplissage ; un pool plein augmente un biais global de résolution (`shadowResolutionBias`, dit, jamais caché ; au-dessus de 0 le mode référence refuse la capture, `REFERENCE_SHADOWS_REDUCED`). Un ensemble n'est fait que pour ce qui projette une ombre.

## 6. Surface de pilotage

### 6.1 Actions de l'éditeur (`features/engine/actions.ts`)

Chaque action a un nom, un schéma d'entrée vérifié et un risque (`read` ou `edit`) ; elle se joue de la même
façon depuis l'interface, un agent ou un script.

| Action | Entrée | Effet |
|---|---|---|
| `engine.schema` | `family`, `search` (mots), `objects`, `compiler`, `diagnostics`, `collision`, `ragdoll`, `cineCamera` ; sans argument : vue d'ensemble | types, défauts, bornes, unités, sens ; bloc `quality` |
| `engine.getSettings` | aucune | réglages du projet, de la scène, et fusionnés |
| `engine.setSettings` | `scope` (`project` par défaut, ou `level`), `values` (par nom de champ, `null` rend le défaut) | vérifie chaque champ contre le schéma, écrit, applique à chaud aux mondes dessinés et au jeu ; répond `noEffect` pour un champ qu'un groupe à niveau nommé écrase ; refuse un champ d'une famille de module éteint |
| `engine.setQuality` | `scope`, `preset` (`auto` et les cinq), `groups` (groupe vers niveau ou `preset`), `resolution` (`mode`, `scale` de 0,33 à 1 ou `null`, `standard`, `dynamic`), `null` pour la résolution propre | écrit la qualité ; la résolution est fusionnée avec la courante |
| `engine.quality` | `levels` (booléen) | lit ce que le monde dessine : préréglage (`custom` si un groupe diffère), niveau de chaque groupe, résolution, `renderScale`, `renderSize`, affichage, mesure (`hardware`, `gpuIndex`, `cpuIndex`), et si demandé la table `levels()` |
| `engine.benchmark` | `scope`, `workScale` (entier de 1 à 1000, 10 par défaut) | mesure la machine sur le monde de la scène éditée, écrit `auto` à la portée voulue ; un document qui a un préréglage propre le garde |
| `engine.setPhysicsWorld` | `scope`, champs de `physicsWorld` (`simulationRange`, `step`, `restitutionThreshold`, `budget`) | borné par les bornes de la physique ; la gravité est refusée ici |
| `engine.debug`, `engine.metrics` | `stats`, `debug`, `view` | panneau de statistiques, profil d'image, vues diagnostiques, mesures vivantes |

Le panneau « Qualité du rendu » écrit par les mêmes actions et lit par `engine.quality` : ce qu'il fait, un
agent le peut.

### 6.2 API du moteur

`world.quality` : `preset` (lecture et écriture), `get(groupe)`, `set(groupe, niveau ou 'preset')`, `levels()`
(préréglages, valeur de chaque réglage par groupe et niveau, famille de chaque réglage, part de chaque mode
de résolution), `resolution`, `renderSize`, `hardware`, `benchmark(options)`. Autres : `world.renderScale`,
`world.maxFrameRate`, `world.dynamicResolution`, `world.budget` (`gpu`, `cpu`, `geometryPool`, `texturePool`,
`canvas`, `physics`, `split`, plafonds), `world.modules` (`set`, `clear`, `state`, `list`, `editor.set`,
`editor.clear`), et `world.<famille>`. Un monde sans écran (`headless()`) a les mêmes couches et les mêmes
refus.

### 6.3 Outils pour agents du moteur (kit LLM)

70 outils (`TRILLION3D_RUNTIME_TOOLS`) : `trillion3d_create_explorer`, `trillion3d_compile_asset`,
`trillion3d_set_memory_budgets` (`geometryPoolBytes`, `texturePoolBytes`, 64 Mio au moins),
`trillion3d_set_lod_error` (`pixelError`), `trillion3d_set_temporal_antialiasing` (`enabled`),
`trillion3d_set_dynamic_resolution` (les onze champs), un outil `trillion3d_set_<famille>` par famille,
`trillion3d_add_light`, `trillion3d_set_diagnostic`, `trillion3d_get_metrics`. **Le kit n'a aucun outil pour
choisir un préréglage ou un niveau de groupe, ni pour lancer la mesure** : ces gestes passent par
`world.quality` et les actions de l'éditeur. Aucune trace d'UTCP dans Trillion3D ; le pilotage passe par MCP
(paquet `trillion3d-mcp`, pont `bridge/`, `webmcp`).

## 7. Mesure et preuve

### 7.1 Comment le niveau est fixé pendant une mesure

Le banc Dawn (`bench/dawn/run.ts`) joue des scénarios déterministes. Le niveau est une entrée de la mesure :
`BENCH_QUALITY` épingle le préréglage (un nom, ou `auto`, qui lance la mesure du GPU dans Node) ;
`BENCH_QUALITY_GROUPS` donne des niveaux par groupe par-dessus ; chaque jeu imprime le niveau de chaque groupe
(`[bench] quality: … levels`), et le jeu de site imprime la ligne à coller pour rejouer au niveau d'un
navigateur. Un jeu fantôme exige `BENCH_QUALITY` (les deux jeux dessinent un même niveau). Le rapport
d'instruments (`trillion3d-stats/3`) dit à quoi le monde dessine : préréglage (`auto` ou `custom` compris),
mesure du GPU, niveau de chaque groupe, résolution demandée, taille et échelle de la dernière image.

**Scènes de l'audit** : `a-first-world`, `ten-thousand-objects` (10 000 objets), `long-district` (HLOD), `a-walk-down-the-bistro-street` (éclairage et post lourds), `a-walk-across-emerald-square` (10 millions de triangles). Scénario : `settle` 360 images non mesurées, `still` 240, `move` 480, `back` 240, `rest` 360. Métriques : temps GPU par image (médiane, p95, pire), CPU du moteur, intervalle p95 et p99, saccades, appels de dessin, triangles, passes, pipelines, mémoire GPU, tas JS, ramasse-miettes, cause de chaque image.

### 7.2 Non-régression

- À entrée, caméra, qualité et budgets identiques, image et performance égales ou meilleures que `develop`.
- Classe d'épreuve 1 (refactorisation, optimisation pure) : 0 pixel d'écart. Classe 2 (technique de rendu) :
  dans une borne dite d'une image de référence (erreur moyenne et au 99,9e centile, LDR-FLIP moyen), sans
  scintillement, traînée, trou ni perte de détail. Une épreuve exige un A/A stable (0 pixel) ; tolérance 4
  pixels d'A/A sur une capture fixe.
- Règle d'image de l'audit : un changement n'est gardé que si chaque capture de chaque scène est identique
  (0 pixel) ou SSIM ≥ 0,999.
- Enregistrements : entrée, caméra, qualité, machine, budget, DPR et commit dits ; jamais de temps CPU et GPU
  additionnés ; non mesuré vaut `null` ; avant et après entrelacés cinq fois au moins.
- Le jeu de site **refuse** de comparer des passes à niveaux différents (`SITE_PLAY_LEVELS` : ni médiane ni
  écart), signale **LEVELS UNREAD** pour un moteur sans qualité dans son rapport, et **REPLAY** quand la
  médiane ou le p95 de l'intervalle s'écarte de plus de 5 %.
- Images de vérité (`--truth`) : capture en mode référence, au préréglage `cinematic` et aux maxima de
  `truth/settings.ts`, 16 échantillons par pixel, échelle 1 ; mesure fantôme : référence à 64 échantillons,
  sans historique. Refus nommés : `REFERENCE_NOT_HELD`, `REFERENCE_SAMPLE_NOT_DRAWN`,
  `REFERENCE_SHADOWS_REDUCED`.

### 7.3 Chiffres publiés

Il n'existe pas de tableau « une scène, cinq niveaux, tous les temps GPU ». Les chiffres trouvés :

| Mesure | Valeur | Source |
|---|---|---|
| Fluidité par préréglage, `a-first-world`, Chrome (mesure antérieure) | `fine` 57,3 images/s ; `balanced` 66,8 ; `smooth` 99,8 | `AUDIT-PERF.md`, proposition P3 (non appliquée) |
| Référence de l'audit, niveau `fine`, échelle 0,5, affichage 4112×2294 ratio 2, M2 Max, 240 images de chauffe, mouvement | `a-first-world` GPU 21,07 ms, CPU moteur 6,02 ; `long-district` 40,75 et 15,18 ; `a-walk-down-the-bistro-street` 45,61 et 18,57 ; `a-walk-across-emerald-square` 55,27 et 24,17 ; `ten-thousand-objects` 20,32 et 13,23 | `AUDIT-PERF.md`, étape 1 (base `8b43efc6b3`, 5 novembre) |
| Mémoire GPU (cibles d'image) | `a-first-world` 2420 Mio (1141) ; `a-walk-across-emerald-square` 3456 Mio (1169) | idem |
| Plancher d'échelle en mouvement à 0,25 (P1, rétabli par le mainteneur) | `a-first-world` 56,7 à 70,6 images/s ; `long-district` 27,9 à 36,5 | idem |
| Échelle de rendu suivant le budget (Chrome, 120 Hz Retina) | `a-first-world` 45,0 à 56,0 images/s ; `long-district` 22,9 à 28,0 ; `floating-crates` 36,4 à 44,0 ; `a-map-of-what-the-engine-draws` 10,6 à 15,9 | commit `d68e29fa00` |
| Reflets : `medium` à `high` au niveau `balanced` | + 0,1 à 0,9 ms | commit `de21e23e0f` |
| Reflets `medium` au niveau `balanced`, `orbit-around-a-clockwork` | 0,62 ms | commit `80ea2bcf2f` |
| Coûts proposés, non appliqués | bloom à demi-échantillons 0,3 à 0,4 ms ; sondes d'écran moins nombreuses 1 à 2,5 ms sur 2,3 à 5,2 ; flou de mouvement éteint 0,47 ms en mouvement ; filtre doux d'ombre 2×2 environ 0,5 ms sur 1,2 à 1,5 | `AUDIT-PERF.md`, P4 à P8 |
| Durée de la mesure du GPU | 3 s au plus ; avant correction, première visite sans image pendant 21 à 29 s | commits `4c3d764889`, `5fa5181315` |

## 8. Histoire des réglages

Dates 2026. Premier commit du dépôt le 12 septembre ; la table de qualité arrive le 6 octobre (`8cee1c7701`,
avec les ombres virtuelles).

| Date | Changement | Pourquoi |
|---|---|---|
| 28 oct. | La qualité est décidée avant la première image (`d29b69b7e4`) ; la mesure se lance avant l'ouverture de la première session, gardée pour la page | un monde ne baisse plus ses réglages en route ; deux mondes d'une même vue doivent donner une image |
| 30 oct. et 1er nov. | `shadowResolutionLodBiasLocal` à -1 dès `balanced` ; `shadowResolutionLodBiasDirectional` à -1,5 pour `fine` | plus fins que la rangée d'origine (1, 0, 0 ; 0) : les ombres de spots et d'arêtes basses marchaient en texels |
| 31 oct. | Niveau de reflets `medium`, que `balanced` prend (`80ea2bcf2f`) | `balanced` ne donnait aucun reflet : les métaux ne montraient que la lumière rugueuse des sondes, terne et granuleuse |
| 31 oct. | `balanced` passe à `high` (`de21e23e0f`) ; `medium` reste disponible | ce qui sort de l'écran (un pont sur l'eau) n'était pas reflété ; coût mesuré 0,1 à 0,9 ms |
| 2 nov. | L'échelle de rendu suit le budget par défaut (`d68e29fa00`) | à 3840×2160 la fraction par défaut valait déjà 0,5, le plancher de `'auto'` : rien à baisser ; gains jusqu'à + 24 % d'images/s |
| 3 nov. | L'échelle ne suit plus la caméra (`edb4bf62cc`) ; absente, elle est la fraction par défaut, fixe | une caméra qui s'arrêtait rendait l'image plus sombre d'un coup puis granuleuse : chaque bascule redimensionnait les cibles et les sondes d'écran jetaient leur historique |
| 3 nov. | `standard` : une page sans échelle se lit comme la résolution propre du moteur (`479876013c`) | le panneau montrait Native 100 % alors qu'il dessinait à 50 % |
| 9 nov. | Chaque mode de résolution est dessiné à sa part propre, `turbo` au tiers, borne de page 1/3 (`b59b99182a`) | modes jusque-là mal tenus |
| 11 nov. | Le groupe `foliage` : densité 0, 0,4, 0,8 sous `max` (`50653f063e`) | huitième groupe, lu par la mesure avec ses seuils GPU 18, 42, 115 |
| 13 nov. | `hardware` est rendu en copie (`14ef51bbef`) | une copie superficielle livrait au lecteur les tableaux du résultat gardé : un script qui écrivait `hardware.groups.shadows` changeait le niveau dessiné |
| 14 nov. | Garde à 30 images par seconde (`8d7370ae9e`) | la fraction par défaut fixe ne tenait pas 30 images/s sur les scènes lourdes |
| 15 nov. | La mesure devient un module actif par défaut (`c4362b94da`) | un hôte peut ne jamais mesurer la machine ; `auto` lit alors le résultat gardé ou `max` |
| 16 nov. | La mesure tient en 3 s sur toute horloge (`5fa5181315`) | l'horloge de 100 µs de Chrome avait poussé le travail à 660 : la mesure durait 20 s en tenant chaque image du monde |
| 16 nov. | `auto` sans résultat gardé ouvre à `balanced`, mesure à côté et bascule à l'arrivée (`4c3d764889`) | la première visite ne montrait rien pendant 21 à 29 s |

**Pièges rencontrés.**

1. **Réglage sans effet.** Un réglage écrit à la main sur un groupe à niveau nommé est réécrit par le niveau
   (`noEffect`, 4.4).
2. **Combinaison à vide.** Au niveau `smooth` : rebond coupé, sondes d'écran éteintes, occlusion ambiante à 0,
   `shadowQuality` à 0. Rien d'autre que la lumière directe. L'aide de l'éditeur promet des « ombres courtes ».
3. **Niveau trop coûteux par défaut.** `max` est le défaut de tous les réglages : un monde sans mesure possible
   (module éteint, pas d'horodatages) se dessine à `max` partout. C'est pourquoi `auto` ouvre à `balanced`
   quand une mesure est en cours, et à `max` seulement quand aucune ne peut tourner.
4. **Mesure faussée.** Une page cachée ralentit les images : la mesure attend que la page soit visible ; une
   horloge de 100 µs exige un travail multiplié par le pas, d'où les 20 s corrigées en 3 s.
5. **Monde ouvert et nouvelle mesure.** Il ne relit pas le résultat (`ecarts-moteur.md`).
6. **Dérive de la documentation.** `docs/sdk/lights/sky-module.md` intitule « Group settings at `max` » une
   liste qui est celle de `cinematic` (distance de vue 10, résolution d'ombre 4096, 4 rayons, `lutSize` 64…)
   et dit « textures : aucun réglage câblé » alors que le groupe en écrit deux. Le code est juste : `max`
   n'écrit rien. L'éditeur dit « sept groupes » et décrit un `smooth` aux « ombres courtes ».
7. **Réglages rangés ailleurs que leur sujet.** `lightShafts` (ciel) est dans `imageEffects`,
   `volumetricFogQuality` dans `shadows`, `skyLightIntensityScale` dans `indirectLight`, `skyQuality` sur
   trois groupes.
8. **Niveaux de test seulement.** Le banc de la mécanique écrit des erreurs géométriques (8, 4, 1) que la
   production n'écrit pas.

**Réglages jamais écrits ou revenus.** `medium` des reflets (existe, aucun préréglage ne le prend) ;
`pixelError` ; la lecture des ombres par les translucides ; les réglages de nuages ; la résolution dynamique :
« aucun niveau ne les écrit ». Les groupes « ombrage » et « paysage » de l'échelle d'origine n'ont pas de
groupe ici (`benchmarkResult.ts`). La proposition d'un plancher d'échelle à 0,25 en mouvement a été
revenue par le mainteneur (`81e86aec39`).

## 9. Web ou natif

### 9.1 Ce qui tient aux limites du web

- **Horloge grossière** : les timestamps sont arrondis à 100 µs ; la mesure détecte le pas et en tient compte.
- **Mémoire GPU non lisible** : le moteur ne la lit pas ; il suppose 2007 Mio et des planchers.
- **Une seule API** (WebGPU) ; quatorze fonctionnalités optionnelles avec replis.
- **Rafraîchissement inconnu** : le visé et la cadence le déduisent par mesure (diviseurs entiers).
- **Stockage** de la mesure dans le stockage local de la page, repli en mémoire.
- **Threads** : un worker pour le processeur ; la physique n'a plus d'un thread que sur une page isolée entre
  origines.

### 9.2 Ce qui se transpose tel quel

La table `QUALITY_LEVELS` (cinq niveaux, huit groupes, valeurs ci-dessus) ; le registre à cinq sources ; la
validation par type et bornes ; le schéma généré ; la mesure par indices à seuils (18, 42, 105 ou 115) ; la
garde à 30 images par seconde ; la résolution dynamique et ses onze réglages ; le visé sur diviseurs du
rafraîchissement ; la pression de pool (× 0,97, × 1,01, 70 % et 85 %) ; les refus nommés ; « plus grossier,
jamais refusé » ; les actions de lecture et d'écriture ; les parts d'effets par niveau ; la preuve par niveau
épinglé.

### 9.3 À ajouter pour un ordinateur natif

Ces points ne sont pas dans Trillion3D ; ils sont déduits de ses manques.

- **GPU puissants** : aucun niveau au-dessus de `cinematic` ; la mesure plafonne à `max` (indice 105 ou 115,
  calibré sur la machine d'indice 100) et ne donne jamais `cinematic` ; un GPU de bureau haut de gamme est
  classé `max` comme un GPU moderne de milieu de gamme. Les budgets par défaut (512 Mio de géométrie, 512 Mio de
  textures, 2007 Mio, canvas 3840 × 2160) sont d'un portable.
- **Écrans à haute fréquence** : le visé couvre jusqu'à 165 Hz et ne descend jamais sous 30 images par
  seconde ; pas de cible par défaut à 120 ou 240 Hz ; pas de fréquence variable.
- **Plusieurs API graphiques** : les niveaux écrivent des réglages indépendants de l'API, mais certaines
  valeurs dépendent de l'appareil (liaison de stockage de 512 Mio pour 8192 pages d'ombre, formats de texture,
  atomiques larges, horodatages). Pas de table de capacités ni d'indice de mesure par API.
- **Mesure** : l'indice 100 est celui d'une machine de la mesure, sans lien avec le M2 Max de Trillion3D Desktop : les
  seuils sont à recalibrer.
- **Mémoire unifiée, VRAM, bande passante** : aucun budget n'en dépend.

## 10. Ce que Trillion3D Desktop doit reprendre

Aucune solution d'architecture : des comportements et des valeurs.

- **EX-1.** Trillion3D Desktop doit offrir cinq niveaux nommés `smooth`, `balanced`, `fine`, `max`, `cinematic`, du
  moins coûteux au plus coûteux, et un préréglage `auto` ; `custom` est un état en lecture seule quand un
  groupe diffère du préréglage.
- **EX-2.** Trillion3D Desktop doit avoir huit groupes : `viewDistance`, `edgeSmoothing`, `imageEffects`, `shadows`,
  `textures`, `effects`, `indirectLight`, `foliage`, chacun pouvant prendre un niveau propre par-dessus le
  préréglage, ou revenir au préréglage.
- **EX-3.** Trillion3D Desktop doit tenir la table de la section 2 comme donnée pure : valeurs exactes par groupe, niveau
  et réglage ; `max` n'écrit rien ; un réglage qu'un niveau ne liste pas n'est pas touché par lui.
- **EX-4.** Trillion3D Desktop doit résoudre chaque réglage par cinq sources, du plus faible au plus fort : défaut,
  scène, qualité, page (application), éditeur ; une valeur de l'application tient à travers tout changement de
  préréglage ; un préréglage ne l'écrase jamais ; un groupe posé à un niveau nommé l'écrase ; le rendre au
  préréglage la retire.
- **EX-5.** Trillion3D Desktop doit appeler un crochet une fois par changement de la valeur résolue, jamais pour une
  écriture qu'une source plus forte cache.
- **EX-6.** Trillion3D Desktop doit valider chaque écriture par type, bornes ou noms, refuser par un code nommé (valeur,
  inconnu, éditeur seul, préréglage, groupe, niveau, résolution) ; `null` rend le défaut ; une qualité refusée
  l'est avant toute création d'appareil ou de mesure.
- **EX-7.** Trillion3D Desktop doit générer un schéma de tous les réglages (famille, groupe, type, défaut, bornes, unité,
  description, module) et la table exacte `levelWrites`, d'où l'éditeur tire ses formulaires et les agents
  leur vocabulaire ; les descriptions longues sont séparées du schéma de démarrage.
- **EX-8.** Trillion3D Desktop doit dire la même chose dans le code et dans les aides sur ce que fait `smooth` (aucune
  ombre, aucun rebond, aucun reflet tracé, aucune occlusion), ou décider le contraire (Q-2).
- **EX-9.** Trillion3D Desktop doit mesurer la machine par adaptateur : deux tests processeur (poids 1 et 1,5), cinq tests
  graphiques pondérés (1, 0,1, 0,1, 3, 1) et deux tests de sommets de poids 0, en 3 s au plus (processeur 750
  ms), un indice 100 sur la machine d'indice, gardé par clé d'adaptateur versionnée ; une autre version ou un
  autre adaptateur impose de mesurer à nouveau.
- **EX-10.** Trillion3D Desktop doit convertir les indices en niveaux par seuils : 18, 42, 105 sur le plus bas des deux
  indices pour `viewDistance`, `shadows`, `effects` ; 18, 42, 115 sur l'indice GPU pour les cinq autres ; ne
  jamais donner `cinematic` ; donner `max` sans indice GPU.
- **EX-11.** Trillion3D Desktop doit, sous `auto` sans mesure gardée, ouvrir sans attendre à `balanced` partout, mesurer à
  côté des images, ne jamais mesurer sur une fenêtre cachée, appliquer le résultat comme tout changement de
  qualité ; `max` si la mesure ne peut pas tourner, `balanced` si elle échoue.
- **EX-12.** Trillion3D Desktop doit changer un niveau à chaud, sans rechargement ni image vide : un changement d'ombres, de
  cibles ou de programmes garde l'ensemble en place jusqu'à ce que le suivant soit prêt.
- **EX-13.** Trillion3D Desktop doit offrir une résolution dynamique à onze réglages et mêmes défauts (historique 16,
  exposant 0,9, période 8, seuil 2 %, amortissement 0,9, marge 10 %, 2 images au-dessus du budget), un plancher
  `min(0,5 ; moitié des pixels de la fraction par défaut)`, une borne de page de 1/3 à 1, et suivre le temps de
  l'image, jamais la caméra.
- **EX-14.** Trillion3D Desktop doit calculer la fraction de résolution par défaut sur trois paliers (affichage de 720,
  2160, 4320 de haut vers 720, 1080, 1440) par la racine du rapport de pixels, la garder à 30 images par seconde
  au moins (seizièmes, retour après 4 s) et nommer cinq modes (1, 1/1,5, 1/1,7, 1/2, 1/3).
- **EX-15.** Trillion3D Desktop doit ne dégrader la finesse de la géométrie à aucun niveau : `pixelError` reste à 1 ;
  seul `cutViewDistanceScale` (0,4, 0,6, 0,8, 1, 10) change la portée.
- **EX-16.** Trillion3D Desktop doit exposer les budgets mémoire GPU et CPU, les pools de géométrie et de textures, le
  canvas déclaré et la physique, avec les défauts, planchers et plafonds de 5.2 et 5.5 ; le total GPU non réglé
  ne refuse rien, réglé il plafonne ; un dépassement donne un dessin plus grossier, jamais un refus (hors les
  codes de 5.3) ; un pool refusé est refait à moitié jusqu'à son plancher.
- **EX-17.** Trillion3D Desktop doit tenir la pression de pool : échelle de l'erreur d'écran × 0,97 après 2 mises à jour
  au-dessus de 85 %, × 1,01 après 30 sous 70 %, plancher 0,3.
- **EX-18.** Trillion3D Desktop doit offrir les parts de débit de particules par niveau du groupe `effects`, avec refus
  nommé d'une part invalide, et la densité de végétation (0, 0,4, 0,8, 1).
- **EX-19.** Trillion3D Desktop doit rendre pilotables depuis un terminal, par MCP et par UTCP (règle 3) : la lecture de la
  qualité (préréglage, niveaux, résolution, mesure), l'écriture du préréglage, des niveaux et de la résolution,
  le lancement de la mesure, la lecture et l'écriture de chaque réglage par nom, la lecture du schéma, des
  budgets et leur écriture. Trillion3D n'a pas d'outil de kit pour le préréglage ni pour la mesure : Trillion3D Desktop en
  a besoin.
- **EX-20.** Trillion3D Desktop doit prouver un niveau par un banc qui l'épingle, imprime le niveau de chaque groupe,
  refuse de comparer des passes à niveaux différents, et publie ses chiffres avec machine, commande et commit ;
  0 pixel d'écart pour un refactor, une borne dite pour une technique.
- **EX-21.** Trillion3D Desktop doit reprendre les noms de Trillion3D : `QUALITY_PRESETS`, `QUALITY_GROUPS`,
  `QUALITY_LEVELS`, `levelWrites`, les noms de réglages (`shadowQuality`, `cutViewDistanceScale`,
  `screenProbes`, `reflectionQuality`, `dynamicResolution*`…), les codes de refus et les actions
  `engine.setQuality`, `engine.quality`, `engine.benchmark`, `engine.setSettings`, `engine.getSettings`,
  `engine.schema`.

Questions pour les designs.

- **Q-1.** Garde-t-on les huit groupes et le rangement des réglages par groupe, ou range-t-on par domaine de
  Trillion3D Desktop (géométrie, ombres, lumière indirecte, reflets, textures, post, résolution, physique, végétation,
  particules) ? Les reflets n'ont pas de groupe chez Trillion3D.
- **Q-2.** `smooth` sans ombre ni occlusion : est-ce voulu pour un moteur natif dont la machine de référence est
  un M2 Max ? Quel est le plus petit niveau qu'un jeu livré peut proposer ?
- **Q-3.** Faut-il un niveau au-dessus de `cinematic` pour les GPU de bureau, que la mesure puisse donner ?
  Faut-il des seuils par API graphique ?
- **Q-4.** Les niveaux changent-ils en cours de jeu (baisse et remontée automatiques avec hystérésis), ce que
  Trillion3D ne fait pas, ou seule la résolution s'adapte-t-elle ?
- **Q-5.** Un natif lit la mémoire GPU et le mode d'affichage : les budgets restent-ils fixes ou deviennent-ils des
  défauts dérivés de l'appareil ? Quelle machine d'indice 100, quels seuils ?
- **Q-6.** Où persister la mesure (adaptateur, version, fichier de profil) ? Un joueur a-t-il une sixième source
  de préférences au-dessus de l'éditeur ?
- **Q-7.** Les valeurs de `balanced` et `fine` qui s'écartent de l'échelle d'origine (reflets, biais de
  résolution des ombres) restent-elles ? Faut-il une mesure de coût par niveau sur la machine de référence
  avant de les geler ?
- **Q-8.** La physique reçoit-elle des niveaux ou reste-t-elle sur des budgets seuls ?
- **Q-9.** Les particules : `qualityShare` par émetteur suffit-il, ou faut-il un budget global ?
- **Q-10.** Faut-il l'événement « le résultat de mesure a changé » qui manque à Trillion3D (relecture d'un monde
  ouvert) ?
- **Q-11.** Aligne-t-on les noms de code des modes de résolution (`native`, `sharp`, `mixed`, `fast`, `turbo`)
  sur ceux de l'éditeur français (Native, Qualité, Équilibrée, Performance, Ultra performance) ?
- **Q-12.** Comment signaler à l'utilisateur et à l'agent un réglage sans effet (écrit sur un groupe à niveau
  nommé) ?

## 11. Limites de l'étude et sources lues

### 11.1 Limites

- **Non lu : l'application des réglages dans les passes de rendu** (WGSL et passes). Seuls les tables de
  valeurs, le registre et la mesure l'ont été ; l'effet de chaque réglage sur le coût n'est pas vérifié
  `[à vérifier]`.
- **Pas de table de coûts par niveau** : les seuls chiffres sont ceux de 7.3 `[à vérifier]` pour toute estimation.
- **Menu de qualité du jeu exporté** : non trouvé dans `runtime/` ; l'absence d'une préférence de joueur est
  une lecture partielle `[à vérifier]`.
- **UTCP** : aucune occurrence trouvée par recherche de mots `[à vérifier]`.
- **Seuils chiffrés de non-régression du banc** (hors règles d'image et rejeu de 5 %) : non trouvés dans
  `bench/core/` `[à vérifier]`.
- **Historique git** : seuls les commits qui touchent la table, la mesure et l'échelle ont été lus ; le dépôt
  a des commits de sauvegarde qui peuvent cacher des changements intermédiaires.
- **Site** (`Trillion3D-Site`) et pages d'exemples (`choose-your-quality`) : non lus.
- **Cohérence** : table du code et schéma de l'éditeur concordent ; les textes de documentation dérivent
  (section 8, point 6).
- **Source tierce** : les commentaires du code citent les rangées d'un autre moteur ; leurs noms n'ont pas été
  repris.

### 11.2 Sources lues

Moteur, `Trillion3D-Motor/packages/sdk-core/src` :

- `runtime/qualityLevels.ts`, `qualityNames.ts`, `renderSettings.ts` : table des niveaux, noms, modes de résolution, registre à cinq sources.
- `runtime/settingFamilies.ts`, `contracts/settingRules.ts` : 53 familles et leur groupe, types, plages, refus.
- `contracts/cutOptions.ts`, `shadowOptions.ts`, `shadowMapOptions.ts`, `volumetricFogOptions.ts`, `reflectionLevels.ts` : niveaux de distance, d'ombres, de brouillard, de reflets.
- `contracts/bloomRules.ts`, `gaussianBlurRules.ts`, `motionBlurOptions.ts`, `depthOfFieldRules.ts`, `filmOptions.ts`, `ambientOcclusionOptions.ts`, `colorGradingOptions.ts` : niveaux des effets d'image.
- `contracts/subsurfaceScatteringOptions.ts`, `translucencyGiOptions.ts`, `translucencyVolumeOptions.ts`, `textureFilteringOptions.ts`, `foliageOptions.ts`, `poolBudgets.ts` : niveaux et budgets restants.
- `bounce/screenProbeLevels.ts`, `modules/sky/qualityPresets.ts` : sondes d'écran, cache de surface, ciel.
- `modules/benchmark/benchmarkResult.ts`, `hardwareBenchmark.ts`, `benchmarkSeries.ts`, `benchmarkProcessor.ts` : seuils, tests, indices, version 3.
- `llm/runtimeToolsSchema.ts` : outils pour agents.

Moteur, `Trillion3D-Motor/packages/sdk-browser/src` :

- `session/world/quality.ts`, `qualityHardware.ts`, `settings.ts`, `switches.ts`, `budget.ts` : `world.quality`, `auto`, registre du monde, budgets.
- `session/world/quality.test.ts`, `quality.fixture.ts`, `qualityGroups.test.ts` : tests de la mécanique.
- `modules/benchmark/hardwareBenchmark.ts`, `benchmarkSource.ts` : exécution et stockage de la mesure.
- `post/taa/levels.ts`, `geometry/residency/poolPressure.ts`, `frame/scale/displayResolutionFraction.ts` : anticrénelage, pression de pool, fraction par défaut.
- `gpu/core/gpuCaps.ts`, `textureFormatsTier.ts` : fonctionnalités de l'appareil.
- `modules/particles/gpu/qualityShare.ts`, `modules/stats/drawnQuality.ts`, `modules/stats/panel/qualityRows.ts` : particules, rapport de qualité.
- `session/memory/memoryBudget.ts`, `shadowBudgetBytes.ts` : budget GPU par défaut, part des ombres.

Moteur, documentation et banc :

- `AGENTS.md`, `CONTRIBUTING.md` : règles (aucune perte d'image, budgets fixes, preuves).
- `docs/sdk/memory-budgets.md`, `docs/RESIDENCY.md`, `docs/shadows/memory.md` : budgets et mémoire insuffisante.
- `docs/sdk/canvas-camera-and-teardown/render-scale-and-frame-rate.md`, `docs/engine/temporal-antialiasing.md` : échelle, résolution dynamique, cadence.
- `docs/sdk/lights/sky-module.md`, `docs/sdk/modules.md`, `docs/PHYSICS.md`, `docs/AUDIT-PERF.md`, `docs/TESTS.md` : préréglages, mesure, modules, physique, chiffres publiés.
- `docs/sdk/canvas-camera-and-teardown/texture-filtering-settings.md`, `ambient-occlusion.md`, `particles-emitters-spawning-with-the-worlds-frames.md`, `instanced-meshes.md`, `docs/sdk/terrain.md` : niveaux des textures, de l'occlusion, des particules, du feuillage.
- `bench/runner/README.md`, `bench/dawn/report/profiles.ts`, `bench/core/baseline.ts` : banc, profils, lignes de base.
- Historique git en lecture seule : `4c3d764889`, `5fa5181315`, `d68e29fa00`, `edb4bf62cc`, `8d7370ae9e`, `b59b99182a`, `479876013c`, `d29b69b7e4`, `80ea2bcf2f`, `de21e23e0f`, `50653f063e`, `14ef51bbef`.

Éditeur, `Trillion3D-Editor` :

- `public/engine/schema.json`, `scripts/engine-schema.ts` : schéma généré et son générateur.
- `src/engine/engineSettings.ts`, `src/model/level.ts`, `src/runtime/gameSettings.ts` : fusion, application en quatre phases, structure persistée.
- `src/features/engine/actions.ts`, `quality.ts` : actions de réglages et de qualité.
- `src/features/quality/QualityPanel.tsx`, `QualityResolutionSection.tsx`, `useLiveQuality.ts`, `src/features/settings/Engine/QualitySettings.tsx`, `gates/settingFacts.ts` : panneau, fenêtre de réglages, `noEffect`.
- `src/i18n/fr/panels.json` : noms et aides des niveaux, groupes et modes.
- `docs/fr/audit-performances.md`, `ecarts-moteur.md`, `audit-parite.md` : performances de l'éditeur, relecture de la mesure, parité de la qualité.
