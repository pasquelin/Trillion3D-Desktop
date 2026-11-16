# Trillion3D : la lumière, les ombres, l'illumination globale et les reflets

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait
> d'Unreal : des noms, des valeurs par défaut, l'architecture de la lumière indirecte et
> des ombres (DEC-037). Ces points ne se reprennent pas. Relire Trillion3D et remettre
> cette étude à jour avant de s'en servir (`docs/regles/11-trillion3d.md`, T3D-11).

Fiche de référence pour les designs `renderer.md`, `eclairage.md`, `upscaling.md`, `ombres-virtuelles.md` et `illumination-globale.md`. Elle décrit ce que fait Trillion3D (moteur du mainteneur, runtime WebGPU en TypeScript, compilateur d'assets en Rust), pour que les designs de Trillion3D Desktop pèsent ce qui s'y est appris sans rouvrir Trillion3D. Les noms de Trillion3D sont cités tels quels : ce sont des repères et la correspondance à l'export ; ils n'engagent pas Trillion3D Desktop, dont les noms l'emportent (DEC-060).

> **Trois classes, partout dans cette étude (décision du mainteneur du 2026-11-16).** Chaque élément de
> Trillion3D (nom, valeur, architecture, code) tombe dans une seule de ces classes, et l'étude dit laquelle.
> 1. **Établi repris d'Unreal** : un commit, un commentaire ou un audit de Trillion3D le dit. Jamais repris
>    (DEC-071, T3D-10). Ce n'est pas un indice : la valeur native se mesure sans partir de celle-là.
> 2. **Origine à établir** : rien dans le source ne le dit. C'est un **indice permis**, un point de départ
>    possible, à mesurer avant tout usage (T3D-9). Cela ne se traite pas comme venu d'Unreal.
> 3. **Du mainteneur** : il l'a mesuré, corrigé ou réglé lui-même. Une notion à peser (T3D-2).
>
> « Selon toute vraisemblance » n'est pas une classe : ou le source le dit (classe 1), ou il ne le dit pas
> (classe 2). Le § 12.0 donne la classe de chaque élément de lumière ; **pour les niveaux de rendu (noms,
> échelle), l'anticrénelage temporel, les sondes d'écran et leurs niveaux, et la résolution dynamique, la
> table 10.0 de l'étude des niveaux de rendu fait foi** (`trillion3d-niveaux-de-rendu.md`).

Trois mises en garde.

- **Filiation.** Les commentaires et les messages de commit de Trillion3D disent que la plupart des réglages de lumière ont « le défaut de la référence », c'est-à-dire d'un moteur tiers : Unreal. Les écarts volontaires sont déclarés « deviation » dans ses commentaires ; la section 9 les relève (classe 3). Les rangs des niveaux de rendu et leurs échelles de distance sont repris de cette même référence (classe 1, étude des niveaux de rendu, 10.0) ; les étiquettes `smooth`, `balanced`, `fine`, `max`, `cinematic` sont d'origine à établir (classe 2) et ce n'est pas à reprendre pour autant : Desktop a ses noms. Les noms cache de surface, cache de radiance, sondes écran, cartes d'ombre virtuelles sont établis venir de cette filiation : le contrôle de noms du mainteneur (commit `f5db77aa6f`, 16 novembre) les refuse parmi ceux qu'un autre moteur a forgés. Le § 12.0 la détaille élément par élément et dit ce qui ne se reprend pas (T3D-10). Voir Q-1.
- **Deux époques.** Du 14 au 16 septembre 2026, l'éclairage indirect était un proxy de triangles avec grille de sondes en harmoniques sphériques. Il a été remplacé fin octobre par l'architecture actuelle (de classe 1 : § 12.0). Cette fiche décrit l'actuelle ; l'ancienne n'apparaît que dans le journal des difficultés, parce qu'elle explique des choix.
- **Chiffres.** Tout chiffre de coût vient de `docs/AUDIT-PERF.md` ou du journal d'orchestration (récupéré par `git show`). Machine d'audit : Apple M2 Max, macOS, Node/Dawn, la même famille que la machine de référence de Trillion3D Desktop.

## 1. Vue d'ensemble d'une frame

Une image WebGPU est un seul command buffer, encodé dans l'ordre ci-dessous. Exception : une image qui « remplit » (champ de distance global composé en entier, pages d'ombre redessinées depuis zéro) est coupée en au plus quatre command buffers, soumis dans l'ordre, parce que macOS interrompt un command buffer trop long et perd le device (`imageCut.ts`, compteurs `imagesCut`, `imageCutParts`). Toute lumière écrite est pré-multipliée par une pré-exposition connue du CPU (section 6).

| # | Passe (étiquette ou module) | Lit | Écrit | Résolution | Coût publié |
|---|---|---|---|---|---|
| 1 | Garde de frame : copie caméra, test « image tenue », demande de pipelines | caméra, révisions | rien | n/a | n/a |
| 2 | Poses du monde, déformation GPU, composition des placements | matrices | tables de placement | par instance | n/a |
| 3 | Coupe GPU : `DAG selection`, `cluster measure`, rejet par pyramide de profondeur | DAG de clusters, pyramide | liste de clusters visibles | par cluster | 0,31 à 2,16 ms selon la scène |
| 4 | Raster de visibilité en deux phases : `raster binning`, `occluder depth`, `tested depth`, `identifiers`, `occluder hiz`, `resolve`, `depth export` | clusters | identifiants + profondeur | échelle de rendu (0,5 en audit) | `occluder depth` 0,14 à 6,44 ms ; `identifiers` 0,12 à 3,54 ms |
| 5 | Surfaces matière : `material bins and shading`, un dispatch par classe de matériau | identifiants, textures | 3 couches `rgba16float` (couleur de base + métal ; normale + rugosité ; émission + occlusion) et `r32uint` de drapeaux | rendu | 0,61 à 7,67 ms |
| 6 | Champs de distance : mise à jour des cartes de pages du champ global | placements | clipmaps de distance | 4 clipmaps | n/a |
| 7 | Cache de surface : capture des pages de cartes, puis éclairage des texels (après le buffer de lumières) | cartes, lumières | atlas 4096² (albédo, normale, émission, profondeur, lumière finale) | atlas | non isolé |
| 8 | Buffer de lumières, grille de lumières (`light tiles v1`), ombres (invalidation, plan, marquage de pages, allocation, raster, projection, débruitage) | profondeur, lumières | masque d'ombre par pixel, pool de pages | pool de pages ; masque au rendu | `vsm.projection` 1,2 à 1,5 ms ; `vsm render cull` 0,31 à 3,61 ms ; `vsm.denoise` 2,0 ms par itération (mesure à qualité max) |
| 9 | Pyramide de profondeur (Hi-Z) | profondeur | pyramide | rendu | n/a |
| 10 | Pré-éclairage : sondes monde (`bounce`), placement des sondes écran, `screen probes`, occlusion à courte portée, réflexions (`reflection trace`, `reflection scene`, `reflection resolve`, `temporal`, `bilateral`), occlusion ambiante si le rebond est coupé | surfaces, dernière image éclairée, cache de surface, champ global | historique écran `rgba32uint` (4 mots), image de réflexion | sondes : tuiles de 16 px ; réflexions : 1 rayon par pixel (2×2 au niveau `high`) | `screen probes` 2,29 à 5,16 ms ; `reflection scene` 0,01 à 5,08 ms |
| 11 | Image éclairée : classification de tuiles 8×8 (3 classes), `surface colour`, soleil, lumières locales, indirect + reflet | surfaces, listes de lumières, masque d'ombre, historiques | image HDR | rendu | inclus dans « material bins and shading » et ci-dessus |
| 12 | Diffusion sous la peau (`subsurface scattering`), cheveux | image éclairée | image éclairée | demi-résolution aux niveaux bas | n/a |
| 13 | Ciel, brouillard de hauteur (`height fog`), volume de brouillard (`fog volume`, `fog temporal`, `fog upsample`), nuages | profondeur, lumières | image HDR | grille de cellules de 8 px, 128 tranches (niveau `high`) | n/a |
| 14 | Transparents : passe avant, volume d'éclairage des translucides, volume GI, distorsion, eau, particules, tri par pixel optionnel | image, buffers | cibles de translucidité et de modulation | rendu | n/a |
| 15 | Résolution temporelle (suréchantillonnage) : `dilate velocity`, `decimate history`, `measure flickering luma`, `reject shading`, `spatial anti-aliasing`, `update history`, `resolve history` | image, vecteurs, historique | image à la résolution d'affichage | affichage | 5,47 à 6,15 ms dans toutes les scènes |
| 16 | Exposition : histogramme (64 cases), exposition locale, table de tonalité | image à demi-taille | buffer d'exposition | demi-taille | n/a |
| 17 | Finition (frange, teinte, vignette, grain), chaîne d'effets (bloom), composition, présentation | image | écran | affichage | `bloom` 0,81 à 0,82 ms |

Résolutions utiles : l'audit tourne à l'échelle de rendu 0,5 sur un affichage de 4112×2294, soit environ 2056×1147 pour les passes de rendu ; le suréchantillonnage temporel est à la résolution d'affichage (historique à 100 % du côté, 200 % au niveau `max`). Le cache de surface est à 4096², le champ global à 4 clipmaps de 128 voxels. Les résolutions des passes 12, 13, 14 sont [à vérifier] hors celles citées.

Une scène et une caméra immobiles ne paient rien : la frame est « tenue » après convergence (motifs `held`, `taaConverging`, `screenProbes` dans le champ `drawnBecause` du banc). Une scène à lumières immobiles ne redessine aucune page d'ombre.

## 2. Éclairage direct

> *Rappel (DEC-071, T3D-10) : la grille de lumières, les unités et les conventions d'éclairage décrites ici ne se reprennent pas quand le source les dit de la référence (classe 1 : § 12.0) ; ce dont l'origine reste à établir (classe 2) est un indice permis ; seuls le journal des difficultés et les mesures du mainteneur (classe 3) sont des notions (12.0).*

**Principe.** Seule une lumière déclarée éclaire une surface opaque : ni ambiance fixe, ni ciel constant. Une vue sans lampe déclarée sort l'albédo brut (vue `unlit`, un diagnostic). L'émission s'ajoute toujours. Cette règle a été imposée le 15 septembre 2026 après avoir supprimé deux ambiances codées en dur (voir D-18).

**Types.** `directional` (soleil, lux, 10 par défaut), `point`, `spot`, `rect` (rectangle, 64 cm de côté par défaut), plus des formes d'émetteur (tube et sphère : `emitterLength`, `emitterRadius`, `emitterSoftRadius`). Aussi : fonctions de lumière (matériau), profils de lumière (type IES), images de lumière rectangle, canaux d'éclairage, rayon de dessin maximal (`lightMaxDrawDistanceScale` 1, `lightMinScreenRadius` 0,03).

**Unités.** `intensityUnits` : `candelas`, `lumens` (point 4π, spot 2π(1 − cos cône extérieur), rect π), `nits` (luminance × surface de la source), `ev` (2^ev candelas), `unitless` (16 candelas par 10 000 ; défaut 5 000 = 8 cd). Soleil : disque angulaire de rayon 0,5357°/2 (le soleil du module ciel : 0,7357°).

**Atténuation.** Carré inverse avec `+ 1 cm²`, fenêtrée à zéro à `distance` ; hors carré inverse : `(1 − d²/R²)^exposant`, exposant 8 par défaut. Cône de spot : carré d'une rampe linéaire en cosinus entre cône intérieur (0 par défaut) et extérieur ; demi-angle maximal 88,9°. Tube et sphère : intégrale de source avec enveloppe d'horizon. Rectangle : intégrale de polygone × part d'ombre × couleur laissée par les casseurs translucides ; un rectangle éclaire une surface translucide comme un point en son centre, sauf `translucentRectLights`.

**Découpage.** Grille de lumières `lighting/tiles/` : cellules de 64 pixels, 32 tranches en profondeur, tranche = `log2(profondeur·B + O) · 4,05`, première tranche à 9,5 cm du plan proche, dernière à 10 cm au-delà de la portée de la lumière locale la plus lointaine (planchers et plafonds : au moins 10 m et deux fois le plan proche, au plus 2 097 m). Chaque cellule liste au plus 64 lumières (`tileLights`) ; une cellule sans place dans le pool (cellules × 32 liens, `lightGridMaxCulledLightsPerCell`) parcourt toutes les lumières. Le nombre de lumières suit la scène (buffer qui grandit, testé par lots de 256). Un banc de 300 lumières existe.

**Passes de l'image éclairée.** 1. Classification en tuiles 8×8 en trois classes (`simple` : modèle physique seul ; `single` : autre modèle ; `complex` : lobe anisotrope ou vernis) ; 2. couleur de surface (fond, émission sous occlusion) ; 3. soleil, par rang, avec masque d'ombre, ombre des nuages, fonction de lumière ; 4. lumières locales de la cellule ; 5. indirect (sections 4 et 5). Les passes 3 à 5 dessinent des quads de tuiles, un dessin indirect par classe, avec des programmes qui ne portent que le code de leur classe. Les passes s'ajoutent en mélange un-un ; chacune pré-expose son terme ; la somme n'est pas bornée (peut dépasser 65504, la résolution temporelle la borne par `LARGEST_SCENE_COLOR`).

**Matériau.** Métal-rugosité GGX. La distribution est calculée avec le sinus par produit vectoriel, parce que la forme usuelle en f32 donnait des anneaux en escalier dans un reflet net : 2 685 valeurs distinctes pour 5 000 directions à la rugosité plancher, 9 % d'erreur au pire (`standardLighting.ts`). Diffuse rugueux énergétiquement conservatif (`diffuseEon`, part de rugosité 0,4 ; `shadingRoughDiffuse` vrai). Fresnel de Schlick à cinquième puissance sans `pow`. F0 diélectrique 0,08 × spéculaire, 0,04 sans spéculaire. Compensation d'énergie par tables (`ggxMaxSpec`, `shadingEnergy`, `glassEnergy`). Autres modèles : diffus pur, toon, vernis, anisotrope, transmission mince à deux faces (couleur × énergie × cosinus enveloppé `(½ − N·L)/(3/2)²` × lobe GGX α² 0,36 ; crête 0,589), peau et diffusion sous la peau, cheveux, œil.

**Termes d'ombre par lumière** (`shadowTermsOf`) : une ombre de surface qui pondère les lobes (occlusion par pixel là où la lumière n'a pas d'ombre, son ombre sinon), une ombre de transmission qui pondère les termes transmis, et l'ombre de contact qui multiplie les deux. Bits d'ombre par lumière : 3 si elle projette et que les ombres dynamiques sont actives, 1 si statique.

**Ombres de contact** (`lighting/contactShadow/`) : rayon court écran par pixel vers chaque lumière à travers la profondeur, 8 pas, premier pas jitteré par bruit de gradient entrelacé à la phase temporelle, marge de profondeur double d'un pas, premier impact décide. Réglages : `contactShadowSurfaceThickness` 0,005, `contactShadowMaxLights` 8, longueur par lumière `contactShadowLength` (0 : aucune), intensité qui passante `1 − intensité`, fondu 1 600 puis 800 (mode 0). Œil : 0,5 cm. Cheveux : un cinquième de la demi-hauteur d'écran. Le rayon va vers le centre de la lumière, tube compris.

**Surfaces translucides.** Voir section 7. **Lumières échantillonnées** (module `sampledLights`, désactivé par défaut) : éclairage stochastique par tuile guidé par l'historique ; il s'agit d'une évolution du premier essai du 20 septembre (quatre tirages par pixel en mouvement, exact à l'arrêt, 39,9 → 17,9 ms GPU à 32 lumières sur Emerald, caméra mobile).

## 3. Ombres

> *Rappel (DEC-071, T3D-10) : cette architecture d'ombres (cartes virtuelles par pages, clipmaps, pool), reprise d'Unreal, ne se reprend pas ; seuls le journal des difficultés et les mesures du mainteneur sont des notions (12.0).*

**Technique.** Cartes d'ombre virtuelles : table de pages au-dessus d'un pool physique fixe en deux tranches (dynamique, statique). Page de 128×128 texels (64 Kio) ; niveau 0 de 128×128 pages (16 384 texels de côté), 8 mips. Aucune lumière ne prend de page d'elle-même : les pixels marquent les pages qu'ils lisent, seules celles-ci sont allouées et dessinées, une page que personne ne marque est évincée par rang de pool. Pool par défaut `shadowMaxPhysicalPages` 4 096 (256 Mio ; 128 Mio à 2 048, 512 Mio à 8 192), arrondi à des rangées de 128 pages et borné par la taille de liaison du device. Un pool plein relève le biais de résolution global au lieu de refuser (`shadowDynamicResolutionMaxPagePoolLoadFactor` 0,85, `…MaxResolutionLodBias` 2).

**Une frame d'ombres**, dans l'ordre : 1. invalidation (une diff des boîtes monde et des mots de mobilité des placements ; les boîtes de ce qui bouge périment les pages de leur ancienne et nouvelle place ; immobile depuis `shadowCacheFramesStaticThreshold` 100 images : couche statique) ; 2. plan (cartes de soleil, lumières locales, identifiants) ; 3. report d'adresses de pages ; 4. marquage depuis la profondeur (pas de 2 px en X et Y, dilatation de bordure 0,05) ; 5. allocation ; 6. raster d'ombre (une coupe pour tous les casseurs et toutes les vues, chaque vue choisissant son niveau de détail ; garde d'occlusion par pyramide) ; 7. projection : masque par pixel, un mot de quatre bits par lumière jusqu'à `shadowOnePassProjectionMaxLightsPerPixel` 16, au-delà un échantillon de la carte propre ; 8. pénombre et débruitage. `shadowQuality` 0 s'arrête au plan : aucune carte.

**Soleil.** Clipmaps : niveaux 3 à 22 par défaut (`shadowClipmapFirstLevel` 3 = texel de 16 cm, `…LastLevel` 22), clipmap de première personne séparé (niveaux 8 à 18, `shadowFirstPersonClipmap`). Pages par côté d'un niveau : 64 ; seize niveaux couvrent un rapport lointain/proche de 2^15. Biais de résolution `shadowResolutionLodBiasDirectional` −1,5 (en mouvement −1,5). Plan classique en repli (`shadowVirtualEnable` faux) : distance 400 m × `shadowDistanceScale`, au plus 4 cascades (`shadowCsmMaxCascades`), chacune trois fois plus longue, fondu d'un dixième ; résolution `shadowMaxCsmResolution` 2 048 ; biais `shadowCsmDepthBias` 10, `…SlopeScaleDepthBias` 3, `…ReceiverBias` 0,9.

**Lumières locales.** Quatre portes dans l'ordre : `shadowPointLightShadows`, `shadowResolutionScaleZeroDisables`, `shadowPointLightCubemaps`, puis un fondu par résolution : rayon en pixels × texels par pixel (`shadowTexelsPerPixelPoint` 1,27324 ; spot 2,54648 ; rect 1,27324), borné par `shadowMaxResolution` 2 048 ; entier au-dessus de `shadowFadeResolution` 64, éteint sous `shadowMinResolution` 32, exposant 0,25 entre les deux. Lumière « lointaine » (dont le mip fin tient une page) : une seule page dessinée une fois, rafraîchie à tour de rôle (`shadowDistantLightMode` 1, `shadowMaxDistantUpdatePerFrame` 1). Biais de résolution local −1 (en mouvement +1).

**Filtrage.** Par défaut aucun rayon (`shadowRayCountDirectional` et `…Local` à 0 à tous les niveaux) : la carte est lue par un filtre doux de 4×4 texels, chacun comparé au plan du récepteur reporté au centre du texel et relevé de la moitié de la montée du texel, pente tenue à tan 87°. Un texel au-delà du bord de carte lit le bord, pour qu'une couture de cube ne laisse pas passer de lumière. Les tuiles de bords (bornes 4×4 de chaque page) évitent de lire les prises là où la réponse est certaine. Pour le soleil, une recherche de pénombre en spirale sur l'écran élargit le bord en proportion de la distance à l'occulteur et du rayon angulaire du soleil. Avec des rayons (valeur ≥ 1) : échantillons jitterés par pixel, bruit bleu, débruitage spatial (`shadowDenoiseIterations` 2, 1 pour le soleil), ce qui coûte environ 2,0 ms par itération.

**Biais.** Décalage du point de lecture le long de la normale : un demi-texel (`shadowNormalOffsetTexels`), marge de profondeur couvrant la pente sur l'étendue du filtre, décalage supplémentaire au-delà de 45°. La décision du 14 septembre : biais en mètres, jamais en profondeur normalisée (D-2). `shadowNormalBias` 0,5. Plan classique seulement : `shadowSpotLightDepthBias` 3, point 0,02.

**Ombres de contact** : section 2. **Translucides** : un échantillon de la carte du soleil par défaut, la trace complète en qualité 1 (`shadowTranslucentQuality`). **Cache.** Pages en couche statique conservées tant que rien ne change ; durée de vie d'une page non demandée 1 000 images (`shadowCacheMaxPageAgeSinceLastRequest`), d'une lumière 10 images. Le suivi des lumières immobiles est exigé : une scène sans mouvement redessine zéro page.

## 4. Lumière indirecte

> *Rappel (DEC-071, T3D-10) : cette architecture de lumière indirecte (cache de surface, cache de radiance, sondes écran, champs de distance), reprise d'Unreal, ne se reprend pas ; seuls le journal des difficultés et les mesures du mainteneur sont des notions (12.0).*

**Choix.** Illumination globale dynamique sans rien cuire, en logiciel (aucun rayon matériel en WebGPU), par un assemblage de cinq éléments : champ de distance de chaque maillage (cuit par le compilateur) composé en clipmaps globaux ; cache de surface (radiance sortante de cartes plaquées sur les maillages) ; cache de radiance (sondes monde en cascades) ; sondes écran avec filtrage temporel ; occlusion à courte portée. Le niveau `screenProbes` vaut `ultra` par défaut. Variantes sélectionnables par `finalGatherMethod` : `screenProbes` (défaut), `irradianceField` (sondes d'irradiance placées autour des pixels, niveau `balanced`), `reservoirs` (un rayon par tuile, rééchantillonnage temporel et spatial, 2 passes de 4 voisins).

**Représentation de la scène.** (a) Champ de distance par maillage : briques de 8×8×8 octets (7 voxels propres), distance dans ±4 voxels, trois mips dont le plus grossier toujours chargé. (b) Champ global : 4 clipmaps de 128 voxels, étendue de vue 20 000 cm sur 8 pour le premier, doublant ensuite, deux clipmaps mis à jour par image, statiques composés à part ; en mode de traçage il passe à 252 voxels, étendue 2 500 cm doublant jusqu'à 80 000 cm. Pas de rayon : au plus 256 par clipmap, surface dilatée de ½ voxel × couverture. (c) Cartes de surface : 6 axes par maillage, résolution suivant la taille à l'écran (puissance de deux, 8 à 512 texels), atlas 4096² en pages de 128 (454 Mio en sept couches 32 bits ; 311 Mio compressé BC7/BC5/BC6H, absent sur WebGPU de base).

**Mise à jour dans le temps.** Cache de surface : au plus 300 captures de cartes par image, retrait des pages non lues après 256 images, retour GPU « feedback » d'un pixel par tuile de 16 qui demande les pages plus fines. Éclairage des texels sous budget : buckets de priorité par ancienneté et distance ; direct = atlas/32 texels par image (530 000 à 4096), radiosité = atlas/64 ; 8 lumières par tuile de 8×8 ; une sonde de radiosité tous les 4 texels, 16 rayons (4²), biais 10 cm ; moyenne sur 4 images. Tout se stabilise en 256 images. Sondes monde : 4 niveaux de 48 cellules centrés sur l'œil, 25 m à 1,04 m pour le premier, doublant ; pool de 16 384 sondes allouées seulement là où l'image lit (marquage depuis les points écran) ; budget par image 100, 150 ou 350 sondes selon le niveau × `screenProbeUpdateSpeed` ; une sonde non lue depuis 8 images est rendue ; file de nouvelles sondes max(1/6 du pool, 4 × budget). Mise à jour complète si la couleur du soleil ou du ciel change de plus de 4×.

**Sondes écran** (`ultra`) : tuile de 16 px, 8 sondes adaptatives, 8×8 rayons par octaèdre, irradiance en harmoniques d'ordre 3, rayon maximal 200 m (`screenProbeMaxTraceDistance`), intensité maximale 10, importance par l'éclairage entrant. Le rayon passe d'abord par l'écran (dernière image éclairée), puis le champ global depuis où l'écran perd le rayon, puis le cache de radiance, puis le ciel. Niveaux : `high` (tuile 32, 16 adaptatives, octaèdre 8, 100 sondes) ; `cinematic` (tuile 8, 4 adaptatives, octaèdre 16, 350 sondes).

**Accumulation et débruitage.** Historique `rgba32uint` par pixel : lumière diffuse, spéculaire rugueux, dos d'une feuille, occlusion et direction ouverte. `screenProbeMaxFramesAccumulated` 10, long compteur jusqu'à 127 images de plus au repos. Filtre spatial des sondes : 3 passes, pondéré par profondeur et angle de l'impact. Près d'un objet mobile (`screenProbeFastUpdateFraction` 0,1, `…MaxFastUpdate` 0,9) : mise à jour rapide, lumière tenue 7 images, pré-flou, filtre d'historique jeune (taps de 4 à 16 sur un disque de tuile/√(n+1)), mémoire courte de luminance (coupure à 3 bruits sur 2 images, à 6 sur 1). Détail en section 9.

**Fuites.** Une sonde derrière la surface « se tient dans le mur » : on garde les sondes du côté de la surface (`spCacheKeepFacing`) et la correction de parallaxe les traite comme dans le plan. Un rayon épuisé (pile de traversée pleine, borne atteinte) pèse zéro, « jamais une fuite ni un assombrissement ». Un rayon qui quitte sa surface et la retrouve dans la zone de fondu est traité comme sans impact (`spMetOwnSurface`). Un hit sans carte n'est jamais noir (`reflectionUncarded`) : image éclairée si elle tient le point, sinon éclairage diffus du ciel × albédo moyen 0,25. Fuite du ciel `reflectionSkylightLeaking` 0 (aucune). Anneaux de niveau de cascade : niveau tracé et lu tiré par le bruit bleu de la tuile (sous 0,99).

**Occlusion ambiante.** Courte portée dans les sondes : recherche d'horizon, 2 tranches × 3 pas, normale cassée (niveaux `ultra`, `cinematic`), `screenProbeOcclusionIntensity` 1, albédo maximal 0,5. L'occlusion ambiante classique (disque ou horizon, `ambientOcclusion`) n'est pas dessinée quand le rebond est actif ; elle sert quand il est coupé (`smooth`), avec occlusion par champ de distance du ciel (9 cônes, historique 0,85) quand le ciel est dynamique.

**Ciel et environnement.** Cube de ciel capturé en temps réel (tranches de 2 faces par image, `skyLightResolutionOverride`), neuf harmoniques, lumière du ciel lue sur la normale pour le diffus, sur le vecteur de réflexion au mip de rugosité pour le spéculaire. Ciel clampé à 32 256 par canal après pré-exposition. Une lumière, un ciel ou une surface émissive qui éclaire le monde arme les sondes (D-31, D-32). Cube ambiant à fournir (`ambientCubemap`), captures de réflexion (cube de 128, sphère ou boîte), lightmap volumétrique cuit pour le brouillard seul.

## 5. Reflets

> *Rappel (DEC-071, T3D-10) : la chaîne de reflets et ses noms de niveaux, en partie repris d'Unreal, ne se reprend pas ; seuls le journal des difficultés et les mesures du mainteneur sont des notions (12.0).*

Ordre des replis pour un rayon réfléchi, dans une seule chaîne :

1. **Écran** : marche sur la pyramide de profondeur (`hizTrace`), 50 pas (`reflectionScreenSteps`), épaisseur supposée 4 pixels, lit la dernière image éclairée. Rejet des impacts non fiables (bordure, derrière un autre pixel).
2. **Champs par maillage** autour du pixel, jusqu'à 1,8 m, activés là où le champ global (voxel de 36 cm au plus fin) tient la route et le sol pour un seul solide ; sinon un miroir sous une voiture montrait le ciel.
3. **Champ global** : marche depuis où l'écran a perdu le rayon, reculée de 4 demi-voxels, jusqu'à `reflectionMaxTraceDistance` 2 000 m. L'impact est lu dans la lumière finale du cache de surface, page la plus fine (`reflectionHiResSurface`).
4. **Triangles** pour les miroirs : rugosité de la couche supérieure ≤ 0,1, rien au-delà de 0,15, la part tracée baisse du bruit de 50 à 150 m ; la marche est un arbre parcouru en compute (fichier de rayons `rayTracing.bin`, un arbre par primitive) et s'arrête après 512 boîtes testées pour laisser la réponse du champ.
5. **Écran lointain** depuis la sortie du champ (16 pas, 2 000 m).
6. **Cache de radiance** pour les lobes rugueux : bande de rugosité 0,2 à 0,35, distances 1 000 à 5 000 cm, fondu 0,05.
7. **Environnement** : cube du ciel, capture de réflexion, cube ambiant.

**Par rugosité** : jusqu'à 0,05 miroir (limite à écart nul du lobe échantillonné) ; jusqu'à `reflectionMaxRoughnessToTrace` 0,4 un rayon est tracé (fondu `reflectionRoughnessFadeLength` 0,1) ; au-delà, le spéculaire rugueux des sondes écran (jusqu'à 0,8, 0,4 pour feuillage, quatre échantillons du lobe) ou l'environnement. Rugosité tirée vers un miroir sous `reflectionSmoothBias` 0,1, **écart déclaré** : la référence n'en a pas. Une rugosité traitée comme miroir de 0,05 à 0,1 est une zone de fondu pour que le plancher ne montre pas d'anneau.

**Niveaux** (`reflectionQuality`) : `off` ; `medium` (écran seul) ; `high` (2×2 pixels par rayon, 3 voisins, face avant des transparents permise mais pas tracée d'office) ; `ultra` (défaut : 1 rayon/pixel, 5 voisins, filtre seulement si un rayon n'a rien trouvé) ; `cinematic` (front layer tracé). Les préréglages `balanced` et `fine` prennent `high`, un cran au-dessus de la référence (`medium`), car au-delà de l'écran cela coûte 0,1 à 0,9 ms et conserve ce qui sort de l'écran.

**Hors écran brillant.** Les surfaces brillantes dont le reflet sort de l'écran sont traitées par les étages 2 à 7. Hit sans carte : jamais noir (section 4). Transparents : face avant tracée comme un opaque si le niveau le permet (`reflectionFrontLayer`) ; sinon cache de radiance, environnement, et en option 12 pas sur la dernière image (`reflectionTranslucencyScreenQuality`).

**Débruitage et stabilité temporelle.** Reconstruction depuis 3 ou 5 voisins ; accumulation `reflectionMaxFramesAccumulated` 12 en loi courte (2 images pour un miroir ; jusqu'à 96 images pour un miroir au repos, car 8 tours de bruit × 12 images) ; l'historique est lu à la surface ou, pour un lobe étroit, à l'impact, par plan miroir ; rejet des texels d'un autre objet, projection d'image courbe pour les miroirs en mouvement ; boîte d'écrêtage = moyenne ± étendue (rugueux) ou min/max de 3×3 (miroir), `reflectionNeighborhoodClampScale` 1 ; mélange tonemappé par `denoiserTonemapRange` 10, linéaire pour un miroir (sinon une lueur vue une image sur deux perd son énergie) ; dernier filtre bilatéral (`reflectionBilateralRadius` 8, 4 échantillons, rayon = empreinte du lobe) seulement sur pixel bruyant ou jeune. Voir D-19 à D-25.

## 6. Anticrénelage, mise à l'échelle et post-traitement

> *Rappel (DEC-071, T3D-10) : le post-traitement (bloom, courbe filmique, exposition, étalonnage) a, selon les commentaires des réglages, « le défaut de la référence » : classe 1, il ne se reprend pas ; seuls le journal des difficultés et les mesures du mainteneur sont des notions (12.0).*

**Suréchantillonnage temporel** (défaut `max`, niveaux `off`, `low`, `medium`, `high`, `max`). Image jitterée, vecteurs depuis le buffer de visibilité, mise à jour d'historique avec rejet de l'ombrage (tuiles de 32 avec chevauchement de 3), anticrénelage spatial avant la mise à jour, tout en compute. `low` : noyau en croix, rien d'autre. `medium` : trois échantillons spatiaux par côté, résurrection. `high` : noyau à voisin lointain mobile, rejet du scintillement, champ de reprojection. `max` : huit échantillons par côté, historique à 200 % du côté (quatre échantillons par pixel d'historique, 16 par pixel d'affichage). Historique de 16 échantillons à l'affichage, 4 à 200 %. Un pixel qui bouge de plus d'un demi-pixel garde au plus 4 échantillons (`temporalVelocityWeightClampingSampleCount`) parce que la lecture bicubique d'historique perd du détail à chaque déplacement (0,884 conservé par lecture sur l'axe). Résurrection : `temporalResurrectionFrames` 2, intervalle 31. Remise à zéro d'historique sur coupure : caméra à plus de 100 m ou axe tourné de plus de 75°. Les formats d'historique sont `rg11b10ufloat` si le device stocke ce format, sinon demi-flottants. Dither de la dernière étape sur l'indice de tirage de l'image, pour qu'un pixel ne bute pas sur les mêmes huit tirages.

**Résolution dynamique.** Modes `native` 1, `sharp` 1/1,5, `mixed` 1/1,7, `fast` 1/2, `turbo` 1/3 ; plancher 1/3. Fraction par défaut de l'affichage : 1 pour 720 px de haut, environ 0,73 en 1080p, 0,5 à partir de 4K. Garde : si 30 images par seconde ne tiennent plus, baisse par seizièmes, remonte en un coup 4 s après. `auto` suit le budget de frame (`dynamicResolutionFrameTimeBudgetMs`, marge `dynamicResolutionHeadroomPercent` 10, historique 16, période 8) ; but : le meilleur diviseur entier du rafraîchissement, jamais sous 30 images par seconde. Chaque pas redémarre l'historique des sondes écran (quelques images de grain, D-37).

**Exposition.** Lumière linéaire pré-exposée ; composition multiplie par l'exposition. Mode `histogram` (défaut) : 64 cases en log2 de luminance sur 30 diaphragmes (−10 à +20), moyenne des logs entre le 10e et le 90e percentile, cible `2^biais · 0,18 / moyenne`, vitesse de montée 3, de descente 1, distance de transition 1,5. Modes `basic` et `manual` (EV100 physique : ISO 100, obturateur 1/60, atténuation de l'objectif 0,78). Courbe de compensation d'exposition cuite en 64 échantillons. Adaptation au temps du monde. **Pré-exposition** : une seule valeur par image connue du CPU (retour du GPU en retard de quelques images), toute lumière écrite × elle, clip à 32 256 par canal à l'écriture finale d'une surface ; les historiques sont remis à l'échelle par `pré.maintenant / pré.avant` ; les captures de ciel utilisent 2^−4 (`cachedLightingPreExposure` 4).

**Tonalité.** Courbe filmique cuite dans une table de 3D lisible en une fois : sRGB → large gamut, élargissement des saturés, courbe par canal en log luminance (pente 0,88, pied 0,55, épaule 0,26, noir 0, blanc 0,04), deux désaturations. Exposition locale (grille bilatérale 32 bandes sur demi-image + flou 50 % de largeur, contrastes 0,8 et 0,8).

**Bloom.** Six flous gaussiens de la chaîne de scène (demi-taille puis 4×4 en moyenne), tailles 0,3, 1, 2, 10, 30, 64 % × 4, teintes 0,3465, 0,138, 0,1176, 0,066, 0,066, 0,061, intensité 0,675 (halo ≈ 9 % de la lumière), noyau `exp(−16,7 (x/rayon)²)`, 32 lectures au plus par passe. `bloomScreenPercentage` 50 (25 `smooth`, 35,355 `balanced`, 100 `cinematic`). Coût 0,82 ms à la résolution d'audit.

**Brouillard et volumétrie.** Brouillard de hauteur : densité `baseDensity · 2^(−falloff·(y − baseHeight))` (0,002 et 0,02 par défaut), couleur par le ciel, lobe solaire (exposant 4, départ 100 m). Volume de brouillard par niveau : `low` cellules 16 px × 64 tranches, `high` 8 px × 128 (défaut), `ultra` 4 px × 128 avec 16 échantillons ; historique 0,9, distribution des tranches 32, lecture trilinéaire. Brouillard séparé en cibles propres si diffusion écran. Atmosphère calculée par tables (transmittance 256×64) et perspective aérienne (16 tranches par défaut). Nuages tracés par rayons dans un volume de bruit. Rayons de lumière : demi-résolution, 3 passes de flou.

**Finition.** Frange chromatique, teinte, vignette (cosinus puissance quatre), grain 128×128 appliqué avant le dither, dither triangulaire.

## 7. Transparence, eau, végétation, peau

> *Rappel (DEC-071, T3D-10) : les réglages de l'eau, de la peau et de la translucidité ont, selon les commentaires, « le défaut de la référence » : classe 1, ils ne se reprennent pas ; le vocabulaire de notions (eau, peau, translucidité) dont rien ne dit l'origine est de classe 2 ; seuls le journal des difficultés et les mesures du mainteneur sont des notions (12.0).*

- **Transparents** : dessinés du plus loin au plus près (tri GPU), éclairés avec les listes de la passe opaque ou, par choix du matériau, avec un volume d'éclairage de translucidité autour de la caméra (`translucencyLighting` : `volumetricNonDirectional` défaut en code, `volumetric`, `volume`, `forward`). Cibles séparées de translucidité (lumière ajoutée, transmittance en alpha) et de modulation. Tri par pixel optionnel (`oitSortedPixels`, faux par défaut). Distorsion avant les couches pour les surfaces transmissives.
- **Volume GI de translucidité** : grille fixée à la vue, cellules de 32 px (`translucencyGiGridPixelSize`), 4 tranches par doublement de profondeur, fin à 80 m, 3 cônes par côté, intensité maximale 20, reprise du cache de radiance. Sans sondes écran, une surface translucide lit l'irradiance du ciel seule.
- **Eau à couche unique** : copie de la scène sans l'eau, profondeur d'eau, ombrage sur la copie, réfraction, volume intégré analytiquement (diffusion du soleil, absorption), reflet de la face avant tracée sur 50 cm d'eau au-dessus de la scène.
- **Peau** : diffusion sous la peau en deux méthodes (échantillonnée à cinq niveaux de mip, ou séparable), demi-résolution aux niveaux bas, six mips.
- **Cheveux** : brins rastérisés en compute avec visibilité, éclairage, composition, ombre sur les surfaces ; voxels d'occlusion du ciel. [détail non lu]
- **Végétation** : feuilles à deux faces (dos éclairé par les sondes ou par l'irradiance du ciel), force d'occlusion `screenProbeOcclusionFoliageStrength` 0,7, seuils de rugosité plus bas pour le feuillage (0,2/0,4 à `high`), découpe par masque dans les ombres et les rayons.

## 8. Réglages

> *Rappel (DEC-071, T3D-10) : ce catalogue de valeurs par défaut, dont la plus grande part est établie celle de la référence (classe 1, § 12.0), ne se reprend pas ; ses écarts déclarés et le journal des difficultés sont des notions du mainteneur (classe 3).*

L'inventaire complet vit dans le registre `SETTING_FAMILIES` (`packages/sdk-core/src/runtime/settingFamilies.ts` : 53 familles, 1 818 réglages ; valeurs et plages sont des données, lisibles en chargeant le module par Node 22 et plus avec la suppression de types). Il est trop grand pour ce document : seuls sont donnés ci-dessous les réglages qui pilotent l'éclairage, avec leur lien aux niveaux de qualité. La source de vérité d'un niveau est `packages/sdk-core/src/runtime/qualityLevels.ts`. Les groupes de qualité sont `viewDistance`, `edgeSmoothing`, `imageEffects`, `shadows`, `textures`, `effects`, `indirectLight`, `foliage`. Cinq préréglages : `smooth`, `balanced`, `fine`, `max` (défaut, n'écrit rien), `cinematic`. Priorité d'une valeur : défaut, scène, qualité, page, éditeur.

**Ombres**

| Réglage | Défaut | Plage | Effet | Coût | Niveaux |
|---|---|---|---|---|---|
| `shadowQuality` | 5 | 0 à 5 | 0 : aucune carte | grand | smooth 0, balanced 3, fine/max/cinematic 5 |
| `shadowMaxPhysicalPages` | 4096 | ≥ 1 | pool de pages | mémoire | 512, 512, 2048, défaut, 8192 |
| `shadowMaxResolution` | 2048 | 1 à 8192 | côté max d'une lumière locale | pool | 512, 1024, 1024, 2048, 4096 |
| `shadowDistanceScale` | 1 | 0 à 2 | portée du soleil | pool | 0,6, 0,7, 0,85, 1, 1 |
| `shadowNearLevels` | 10 | 0 à 10 | niveaux proches | pool | 1, 1, 4, 10, 10 |
| `shadowFarField` | vrai | | ombre du lointain | faible | faux, faux, vrai, vrai, vrai |
| `shadowResolutionLodBiasDirectional` | −1,5 | ±16 | biais de résolution soleil | pool | 0, 0, −1,5, −1,5, −1,5 |
| `shadowResolutionLodBiasLocal` | −1 | ±16 | idem locales | pool | 1, −1, −1, −1, −1 |
| `shadowRayCountDirectional` / `Local` | 0 | 0 à 16 | rayons par pixel (0 : filtre doux) | fort | 0 à tous les niveaux |
| `shadowSamplesPerRayDirectional` | 4 | 0 à 64 | échantillons par rayon | fort | 2, 2, 4, 4, 8 |
| `shadowDenoise`, `shadowDenoiseIterations` | vrai, 2 | 0 à 4 | débruitage | 2 ms/itération | |
| `shadowCache` | vrai | | cache de pages | gain | |
| `shadowCacheFramesStaticThreshold` | 100 | | images avant couche statique | | |
| `contactShadows` | vrai | | ombres de contact | faible | |
| `contactShadowMaxLights` | 8 | 1 à 16 | lumières par pixel | faible | |
| `volumetricFogQuality` | `high` | off, low, high, ultra | grille du brouillard | moyen | off, off, low, défaut, ultra |

**Illumination globale et cache de surface**

| Réglage | Défaut | Effet | Niveaux |
|---|---|---|---|
| `screenProbes` | `ultra` | off, high, ultra, cinematic | off (smooth), high (balanced, fine), défaut, cinematic |
| `finalGatherMethod` | `screenProbes` | méthode de rassemblement | `irradianceField` à `balanced` |
| `screenProbeQuality`, `…UpdateSpeed` | 1, 1 | échelle de rayons, vitesse de mise à jour du cache | |
| `screenProbeMaxTraceDistance` | 200 m | portée des rayons | |
| `screenProbeMaxRayIntensity` | 10 | borne un impact lumineux | |
| `screenProbeMaxFramesAccumulated` | 10 | longueur d'historique | |
| `screenProbeSpatialFilterPasses` | 3 | filtre spatial | |
| `screenProbeFastUpdateFraction`, `…MaxFastUpdate` | 0,1 ; 0,9 | réaction près d'un mobile | |
| `screenProbeRadianceCacheFramesToKeepProbes` | 8 | durée de vie d'une sonde | |
| `screenProbeRadianceCacheDownsampleDistance` | 40 m | au-delà, sonde à demi-résolution | |
| `screenProbeMaxRoughnessToEvaluateRoughSpecular` | 0,8 | limite du spéculaire rugueux | 0,4 à `high` |
| `surfaceCacheAtlasSize` | 4096 | côté de l'atlas | 2048 (balanced), 3584 (high) |
| `surfaceCacheCardMinResolution`, `…MaxResolution` | 2, 512 | résolutions de cartes | 2 et 256 (balanced) |
| `surfaceCacheDirectLightingUpdateFactor` | 32 | texels éclairés = atlas/facteur | 64 (high), 128 (balanced) |
| `surfaceCacheRadiosityUpdateFactor` | 64 | idem radiosité | 128 |
| `surfaceCacheRadiosityProbeSpacing` | 4 | sonde tous les N texels | 8 (high) |
| `surfaceCacheRadiosityHemisphereProbeResolution` | 4 | 16 rayons | 3 (high, balanced) |
| `surfaceCacheDirectLightingMaxLightsPerTile` | 8 | lumières par tuile | 4 |
| `surfaceCacheNumFramesToKeepUnusedPages` | 256 | | |
| `globalDistanceFieldClipmaps`, `…Resolution`, `…ViewDistance` | 4, 128, 20 000 cm | clipmaps globaux | |
| `globalDistanceFieldUpdatesPerFrame` | 2 | clipmaps mis à jour par image | |
| `translucencyGiGridPixelSize` | 32 | volume GI des translucides | 128 (balanced), 64 (fine) |
| `ambientOcclusionMethod` | `disc` | `disc` ou `horizon` | |
| `ambientOcclusionIntensity`, `…Radius`, `…FadeDistance` | 0,5 ; 2 ; 80 | AO classique | niveau 0 à `smooth` |

**Reflets**

| Réglage | Défaut | Effet |
|---|---|---|
| `reflectionQuality` | `ultra` | off, medium, high, ultra, cinematic (smooth off, balanced et fine high) |
| `reflectionMaxRoughnessToTrace` | 0,4 | au-delà : plus de rayon |
| `reflectionRoughnessFadeLength` | 0,1 | fondu |
| `reflectionSmoothBias` | 0,1 | écart déclaré |
| `reflectionMaxFramesAccumulated` | 12 | historique |
| `reflectionNeighborhoodClampScale` | 1 | écrêtage de l'historique |
| `reflectionScreenSteps` | 50 | pas de la marche écran |
| `reflectionMaxTraceDistance` | 2 000 m | portée |
| `reflectionMaxRayIntensity` | 40 | bornage des impacts |
| `reflectionBilateralRadius`, `…Samples` | 8, 4 | dernier filtre |
| `reflectionFrontLayer` | vrai | transparents tracés (high et au-dessus selon niveau) |
| `reflectionCaptureResolution` | 128 | cube de capture |

**Exposition, tonalité, post**

| Réglage | Défaut | Plage | Niveaux |
|---|---|---|---|
| `exposureMethod` | `histogram` | histogram, basic, manual | |
| `exposureBias` | 1 | | |
| `exposureMinBrightness`, `…MaxBrightness` | −10, 20 | | |
| `exposureLowPercent`, `…HighPercent` | 10, 90 | 1 à 99 | |
| `exposureSpeedUp`, `…SpeedDown` | 3, 1 | | |
| `cachedLightingPreExposure` | 4 | −16 à 16 | |
| `bloomQuality` | `highest` | off à highest | high (smooth, balanced), highest |
| `bloomScreenPercentage` | 50 | | 25, 35,355, 50, 50, 100 |
| `tonemapperQuality` | 5 | 0 à 5 | 0, 2, 5, 5, 5 |
| `antialiasing` | `max` | off, low, medium, high, max | low, medium, high, défaut, max |
| `temporalHistorySampleCount` | 16 | 8 à 32 | |
| `temporalResurrection`, `temporalReprojectionField`, `temporalShadingRejectionFlickering` | `level` | level, on, off | |
| `lightShafts` | vrai | | faux, faux, vrai, vrai, vrai |
| `skyLightIntensityScale` | 1 | | 0,8 à `smooth` |

Réglages liés aux niveaux d'effets (`effects`) : nombre d'échantillons du ciel (`skyTableSamplesMax` 16, 32, 64, 256), tranches de perspective aérienne (8, 16, 16, défaut, 32), échelle de diffusion sous la peau (0, 0,75, 1, 1, 1). Les niveaux d'image (`imageEffects`) règlent aussi le flou de mouvement, la profondeur de champ, le niveau de l'AO (`ambientOcclusionLevels` 0 à `smooth`).

## 9. Journal des difficultés

La partie la plus utile : chaque ligne donne le symptôme, la cause trouvée, la correction retenue et, quand elle est connue, ce qui a été essayé puis abandonné. Sources : journal d'orchestration (septembre), messages de commits (octobre et novembre, numéros d'issue), tests GPU nommés, audit de performance. La colonne « Test » donne le test ou le banc que l'étude ou le source nomme pour la difficulté ; « aucun test relevé » veut dire que la lecture n'en a pas trouvé, pas qu'il n'existe pas.

**Couverture par des tests : faible.** Sur 38 difficultés, 30 portent « aucun test relevé » et 8 un test ou un banc (D-1, D-7, D-10, D-14, D-19, D-25, D-26, D-27). La règle T3D-4 demande, pour chaque difficulté qui concerne aussi le natif, un cas de test ou un banc : ces tests sont à définir par les designs (`eclairage.md`, `illumination-globale.md`, `ombres-virtuelles.md`, `upscaling.md`), à partir des symptômes et des causes ci-dessous. Les difficultés propres au navigateur (D-16 et D-17 : perte de device, nombre de buffers de stockage par étage ; le classement des autres est à confirmer par les designs) deviennent des règles de l'export, non des tests du natif. D-7 est ouverte : l'ombre qui change avec la distance n'a pas de cause connue, et son test est un diagnostic, non une preuve.

| # | Symptôme | Cause | Correction retenue | Abandonné ou limite | Test |
|---|---|---|---|---|---|
| D-1 | 1 et 2 pixels d'écart d'une version à l'autre, A/A à 0 | même calcul recompilé parmi cinq liaisons de plus ne contracte pas ses produits au même endroit | deux programmes séparés ; celui de la scène écrite est le texte d'avant au caractère près | un seul programme | comparaison A/A à 0 (citée dans le symptôme) |
| D-2 | aucune ombre visible | biais constant en profondeur normalisée (0,0015) : deux points à 3 m ne diffèrent que de 0,0011 | biais en mètres (2 cm + 8 cm par unité de pente, plafond 50 cm), proche plan `max(5 cm, portée/200)`, décalage d'1,5 texel le long de la normale divisé par le cosinus | | aucun test relevé |
| D-3 | coutures entre faces d'un cube, acné rasante | échantillons en bord de face | décalage normal, bord lu pour un texel hors carte | coutures faibles subsistent sur sol très éclairé | aucun test relevé |
| D-4 | bandes dans les ombres | échantillonnage régulier | stratifié déterministe, puis filtre doux 4×4 sans rayon (3 nov.) | grain visible avec un seul rayon par pixel et débruitage | aucun test relevé |
| D-5 | dents le long d'un soleil rasant, points de bruit | marches de texel étirées par la lumière ; un rayon jitteré + débruitage | filtre doux par défaut ; premier niveau de clipmap à 16 cm (la valeur reprise de la référence, 1,28 m, marchait en escalier sur une pièce millimétrique) | | aucun test relevé |
| D-6 | cascade qui glisse redessinée en entier | pas d'adressage en anneau de l'atlas | budget en millisecondes pour étaler ; remplacé ensuite par les clipmaps virtuels avec cache de pages | | aucun test relevé |
| D-7 | ombre qui change avec la distance de la caméra, arcs de cercle sur un modèle seul | cause inconnue ; aucun réglage ne change rien (constat de l'éditeur) | test de diagnostic `crate-self-shadow.gpu.ts` (tolérance : deux pixels du bord) | **ouvert** | `crate-self-shadow.gpu.ts` (diagnostic, tolérance deux pixels du bord) |
| D-8 | 78 à 87 ms de GPU pour le rebond sur une scène de 10 M triangles | traversée du BVH binaire bornée à 512 nœuds ; cinq traversées par rayon (les lumières rejouées à chaque impact) | BVH à 4 enfants, boîtes quantifiées sur 8 bits arrondies vers l'extérieur ; radiance par triangle mise en cache ; sondes éparses ; un groupe de travail par sonde et un fil par rayon : 78 → 2,3 ms, puis 1,0 ms avec budget en durée | budget de 0,8 ms jamais atteint ; « rebond coupé par défaut » faute de mesure au calme | aucun test relevé |
| D-9 | le proxy d'une scène ne descend pas sous 1,4 M triangles | niveau racine du DAG déjà de 1,4 M | simplification propre au proxy par grille de pas `c` (4 m) : 94 648 triangles, 4,3 Mo | | aucun test relevé |
| D-10 | écart à l'oracle (cible 10 %) : 15,4 %, puis 12,6 %, puis 18,6 % avec les cascades (barre deux fois plus stricte) | harmoniques d'ordre 1, interpolation entre huit sondes espacées de 2 m, cache constant sur 50 cm | ordre 2 (44 flottants par sonde) | sondes plus serrées : pire (16,9 % à 1 m) | oracle d'illumination, barre à 10 % |
| D-11 | convergence lente après déplacement d'une lampe (533 ms à 3 images par balayage) | balayage du cache trop lent | maille de 50 cm : 117 ms ; amortissement plancher 0,2, seuil de résidu 0,05 | 250 ms non tenu sur la pièce (367 ms) : la clôture de série `settledSweeps` 16 fixe un plancher de 267 ms | aucun test relevé |
| D-12 | fuites de lumière à travers les murs | sondes enterrées, interpolation trilinéaire seule | pondération par les six distances moyennes mesurées par sonde, sonde enterrée déclarée inutilisable (critère de distance, jamais le sens d'enroulement des triangles) | | aucun test relevé |
| D-13 | rayon de sonde épuisé qui éclaire ou assombrit | borne de traversée atteinte | règle unique : poids zéro, « jamais une fuite ni un assombrissement » ; pile pleine épuise le rayon | | aucun test relevé |
| D-14 | indirect de l'oracle exactement nul sur une scène de ville (36 864 canaux) | cause non trouvée (rayons d'ombre, portée ou palette d'albédo) | verdict « indéterminé », jamais « conforme » | lot dédié non fait | oracle d'illumination (verdict « indéterminé ») |
| D-15 | l'indirect invisible | lampes génériques trop faibles, sous le quantum de huit bits | scène d'intérieur pour mesurer | | aucun test relevé |
| D-16 | `WEBGPU_LOST` | remplaçant de buffer vide de 64 octets contre 176 depuis les cascades | une seule source de vérité de la taille | | aucun test relevé |
| D-17 | huit buffers de stockage par étage | proxy en trois colonnes | un seul buffer concaténé | | aucun test relevé |
| D-18 | surfaces éclairées sans source | ambiance hémisphérique et soleil en dur dans le nuanceur | suppression ; vue `unlit` ; chaque lumière déclarée | comparaison avant/après impossible (177 971 à 921 599 px d'écart attendus) | aucun test relevé |
| D-19 | arcs de ciel dans le reflet d'un sol dans une sphère miroir | le plus lointain de la pyramide réduit au centre des pixels, alors qu'un pixel est un plan qui descend d'une demi-pente à son bord | le plus lointain tient le coin lointain du plan (`z − (abs(sx) + abs(sy))/2`) | | test `sphere-staircase.gpu.ts` |
| D-20 | miroir sous une voiture montrait le ciel | champ global (voxel de 36 cm) plus épais que l'espace sous la caisse | rayon par les champs des maillages dans 1,8 m et tant que le rayon reste à quatre demi-voxels du champ | | aucun test relevé |
| D-21 | grain sur route mouillée, taches mobiles | cône plancher dans la marche d'écran, tirage à pile ou face entre rayon et champ | marche exacte sans plancher, mélange par rugosité sans bruit, un rayon par texel réfléchissant | | aucun test relevé |
| D-22 | anneau où la rugosité du sol franchit le seuil miroir | deux chemins distincts | un chemin pour tous les lobes : le miroir est la limite à écart nul ; fondu sur une bande de largeur du lobe | | aucun test relevé |
| D-23 | traînée sombre derrière le reflet d'une roue | historique de surface suivant la route, pas la voiture | l'historique dit s'il a reflété du mobile (signe du compteur) ; lecture à la place où l'image du reflet se trouvait | | aucun test relevé |
| D-24 | reflet d'un mur de verre scintillant au repos | tirage différent à chaque tour de bruit (8 tours) | historique « posé » qui gagne des images par tour jusqu'à 96 ; écrêtage proportionnel au bruit propre | tentative abandonnée : loi plus longue au mouvement, car un noyau net garde 32 % de bruit en plus | aucun test relevé |
| D-25 | lumière perdue sous le jitter du suréchantillonneur (le rebond était plus sombre d'environ un demi-code, #1566 ; le sol noir autour d'une ampoule, #1581) | un impact d'écran posé au bord du pixel que le jitter ramenait une image sur deux dans le pixel d'origine | lecture au pixel d'origine, le changement de jitter retiré (`stillPast`) ; tests à 1 % sur 64 images | | tests à 1 % sur 64 images |
| D-26 | traînée en escalier après une voiture, trois roues fantômes, taches derrière le véhicule | impacts de la marche du champ écrits comme immobiles | l'impact prend la vitesse du placement qui l'éclaire ; mise à jour rapide ; mémoire courte ; pré-flou sur la surface du pixel ; historique jeune filtré ; compteur d'occlusion coupé selon le déplacement de l'écrêtage | **tentative annulée** : boîte d'occlusion plancher par l'écart historique (bf60d4930b) : traînées de grain 0,3 s après le passage | banc « fantômes » ; test de traînée non nommé dans l'étude |
| D-27 | scintillement à vue fixe : deux régressions mesurées, 0,513 → 0,597 % et 0,564 → 0,649 % | écrêtages trop agressifs près de mobiles lointains ; un pixel tenu sans fin | maintien 7 images après la mise à jour rapide, jamais pendant ; coupure au pas du mot seulement ; compteur de 127 images au repos | | banc « fantômes » (scintillement de vue fixe, deux régressions mesurées) |
| D-28 | face arrière d'une camionnette noire ou tachetée | une sonde derrière un pas (le nid de la roue) pondère la face, les autres sondes ne pèsent rien | test de chemin à 16 points ; terme « derrière » : 2^-9 ; pixel orphelin estimé par les sondes les plus proches ; chemin refusé 0,27 ms | un chemin par pixel dans l'intégration : trop cher | aucun test relevé |
| D-29 | plus de la moitié des rayons noirs sur une face vue de 67 m | un rayon rasant retrouve sa propre face dans le champ épais | `spMetOwnSurface` | | aucun test relevé |
| D-30 | sol blanc sous un ciel uniforme : 131, 142, 151 selon la hauteur | la correction de parallaxe n'est équilibrée qu'avec des sondes des deux côtés | sondes du côté de la surface lues « dans le plan » : 130 partout | | aucun test relevé |
| D-31 | un mur de rue perd le soleil qui vient de côté | sonde derrière le mur « dans le mur », noire | sondes du bon côté ; rayons d'écran loin ; mur à 0,088 (0,061 avant) contre 0,091 pour une référence externe sans caustiques | | aucun test relevé |
| D-32 | un monde éclairé par du seul émissif ou par le ciel seul ne rebondit rien (le sol à 0,23 sous un panneau d'émission 8, à 72 après) | pas de terme lampe | tout ce qui donne de la lumière arme les sondes | | aucun test relevé |
| D-33 | débordement des demi-flottants | pré-exposition manquante ou trop grande | clip 32 256 par canal ; ciel capturé à 2^-4 ; historique recalé | | aucun test relevé |
| D-34 | arrêt GPU de macOS | un command buffer trop long | coupe de l'image en 4 morceaux au plus | | aucun test relevé |
| D-35 | image fixe jamais calme | historique d'un pixel arrêté à 1/16 d'une image | tirage par pixel et par image du dither d'historique | | aucun test relevé |
| D-36 | coût du suréchantillonnage constant (5,5 à 6,2 ms) | aucune piste sans perte | laissé tel quel (aucun gain) | huit compromis visuels proposés (sondes moins nombreuses, filtre d'ombre 2×2, bloom à demi-taps…), jamais appliqués | aucun test relevé |
| D-37 | changement de résolution dynamique : quelques images de grain | l'historique des sondes est à la taille dessinée | redémarrage assumé ; l'historique du suréchantillonneur reprojette | | aucun test relevé |
| D-38 | boucle d'images bloquée par une capture de ciel | la capture tient le moteur | boucle suspendue pendant la capture | | aucun test relevé |

**Écarts déclarés par rapport à la référence** (donc des choix de Trillion3D, pas un héritage) : `reflectionSmoothBias` 0,1, `reflectionSampleSceneColor` désactivé, distance maximale de tracé des reflets `reflectionMaxTraceDistance` 2 000 m (la référence s'arrête à la portée des sondes écran, 200 m, et une tour hors écran n'est dans aucun reflet), `reflectionScreenFieldlessOnly` activé (un impact d'écran sur une surface que les champs tiennent est d'abord confié au tracé de scène ; la référence prend tout impact), tracé d'écran lointain tiré pour tout rayon, cache de radiance ou non (la référence le coupe pour tous les rayons quand ses reflets lisent le cache), `reflectionRadianceCache` activé (la référence : désactivé ; mesuré par le mainteneur sur son quartier de parité : environ 2 ms de tracé de scène en moins, image identique au bruit près), `reflectionHardwareRayTracing` désactivé (la référence : activé), niveaux `balanced` et `fine` en réflexions `high`, aucun rayon d'ombre par défaut avec filtre doux, premier niveau de clipmap à 16 cm, probabilité minimale d'un rayon de sonde 0,005, cartes éclairées par le soleil via le champ global, ordre de fusion des niveaux de cascade par bruit bleu.

## 10. Mesures

Banc : Dawn sur M2 Max, qualité `fine`, échelle 0,5 fixe sur 4112×2294, 240 images de chauffe, horloge 120 Hz, trois jeux par processus neuf (`docs/AUDIT-PERF.md`, 5 nov. 2026).

| Scène | GPU en mouvement p50 | GPU repos | Triangles | Mémoire GPU |
|---|---|---|---|---|
| un cube sur un sol | 21,07 ms | 14,08 ms | 24 | 2 420 Mio |
| 10 000 objets | 20,32 ms | 16,74 | 2,18 M | 3 457 Mio |
| quartier ouvert | 40,75 ms | 39,61 | 0,48 M | 3 525 Mio |
| rue (éclairage lourd) | 45,61 ms | 44,18 | 0,45 M | 4 139 Mio |
| place (10 M triangles) | 55,27 ms | 54,98 | 1,3 M | 3 456 Mio |

Coûts par passe en mouvement, pour les cinq mêmes scènes dans l'ordre (une, 10 000, quartier, rue, place) : suréchantillonnage 5,47 / 6,02 / 5,65 / 5,83 / 6,15 ms ; matière 1,00 / 0,61 / 2,59 / 6,80 / 7,67 ; sondes écran 2,50 / 2,29 / 4,46 / 4,22 / 5,16 ; réflexions (scène) 0,01 / 0,01 / 3,73 / 2,44 / 5,08 ; bloom 0,81 à 0,82 partout. Sur ces scènes tout est lié au GPU (le GPU pèse 1,5 à 3 fois le CPU moteur).

Autres chiffres : `vsm.denoise` 3,9 ms pour deux itérations (+4,4 ms sur la frame), 2,0 ms pour une (scène « orbit-around-a-clockwork », qualité max). Chiffres de septembre (ancienne époque, machine chargée) : quatre cascades du soleil 1,6 à 3,9 ms en mouvement, rien en scène immobile ; 30 lumières à ombre 4,09 ms GPU contre 1,13 ms sans lampe ; rebond de 80 ms à 1,0 ms (D-8). Le banc « ghost » (13 nov.) publie, par trajet, l'erreur moyenne, p95, pire cas, l'erreur dans le masque de désocclusion et la part de pixels qui scintillent de plus de 3, 10, 25 niveaux sur vue fixe ; chaque valeur est un seuil qui ne fait que baisser (marge 5 % + 0,002). Les valeurs numériques de ces seuils ne sont pas lues.

## 11. Web ou natif

> **Filiation (DEC-071, T3D-10).** La colonne « se transpose tel quel » dit ce qui est vrai de
> Trillion3D, pas ce que Trillion3D Desktop reprend. Chaque ligne dit la classe de son contenu (celles de
> l'en-tête, détaillées en 12.0) : le champ de distance, le cache de surface, les sondes, les ombres par pages,
> les réglages du suréchantillonnage temporel, la courbe filmique et le bloom sont de **classe 1**
> (établis repris d'Unreal : cette architecture et ces valeurs ne se reprennent pas) ; la grille de lumières
> garde une architecture de classe 1 et des valeurs de classe 2 ; la pré-exposition, les corrections du
> journal (jitter, historiques, fuites) sont de **classe 3**. Ce que la colonne garde, ce sont les limites du
> web (règles de l'export) et les leçons.

| Technique | Dû au web (WebGPU) | Se transpose tel quel | Ce qu'un moteur natif peut faire de mieux |
|---|---|---|---|
| Rayons logiciels (champ global + arbre de triangles) | pas de rayons matériels : la marche est un compute et un arbre parcouru en pile (256 pas par clipmap, 512 boîtes max) | vrai de Trillion3D sur M2 Max : l'API de rayons existe sans accélération dédiée (P10) ; l'architecture (champ global, cache de surface) est de classe 1 et ne se reprend pas | rayons matériels sur la famille Apple qui les accélère [à vérifier] ; le champ reste le repli |
| Raster logiciel en deux phases (profondeur puis identifiants) | pas d'atomiques 64 bits (`atomic-vec2u-min-max` absent) | | une seule passe avec atomiques 64 bits (présents à partir du M2, d'après P10) |
| Buffers : 8 de stockage et 16 textures par étage | limites par défaut du device : buffer unique pour le proxy, dispatch en deux passes pour les cibles larges de la face avant (40 octets de couleur > 32) | | liaisons sans limite pratique (buffers d'arguments) |
| Mémoire : budgets déclarés, pas de lecture de l'occupation ; pool d'ombres limité par la taille de liaison | oui | concept de budget en octets, réservoirs fixes | mémoire unifiée, tas manuels, textures éparses |
| Retours GPU (histogrammes d'exposition, compteurs de pool) en retard de quelques images | mapAsync | principe : décider sur un retour en retard est acceptable pour l'exposition, mauvais pour l'allocation | pas d'attente : lecture mémoire partagée avec fences |
| Compilation de programmes en cours de frame | les pipelines compilent pendant la partie ; 111 programmes en mouvement sur une scène lourde | | tout précompilé à l'installation |
| Coupe d'image en quatre buffers | watchdog macOS | oui : même plateforme | priorités de queue |
| Formats de stockage (`rg11b10ufloat`, `r8unorm`) | extension `texture-formats-tier1` | | formats natifs partout |
| Atlas compressé BC7/BC5/BC6H | non disponible sur WebGPU de base | | ASTC ou BC natifs |
| Capture du ciel en temps réel par tranches de 2 faces | une capture tient tout le moteur | | file de travail asynchrone |
| Mesure de GPU : horloge de 100 µs de Chrome rendait les mesures grossières | oui | | compteurs précis |
| Pré-exposition à valeur unique, recalage des historiques | | classe 3, du mainteneur : une notion (D-33) | |
| Grille de lumières | | architecture : classe 1, ne se reprend pas ; cellules de 64 px et 32 tranches : classe 2, indices permis | structure spatiale adaptée à la mémoire unifiée, à concevoir |
| Ombres par pages, clipmaps du soleil | | classe 1, ne se reprend pas ; premier niveau de clipmap à 16 cm : classe 3 | à concevoir et à mesurer en natif |
| Sondes écran, cache de radiance | | classe 1, ne se reprend pas ; les corrections D-12 à D-32 : classe 3, des leçons | à concevoir et à mesurer en natif |
| Jitter, historiques de reflets et de sondes | | mécanisme : classe 1 pour les passes temporelles et leurs réglages ; corrections D-23 à D-27 : classe 3 | |
| Tonalité (courbe filmique), bloom, exposition par histogramme | | classe 1, ne se reprennent pas | courbes à nous, à régler et à mesurer |

## 12. Propositions pour Trillion3D Desktop

Trillion3D est une cible d'export (DEC-060) : ses noms et ses valeurs n'engagent pas Trillion3D
Desktop, dont les noms l'emportent ; la correspondance se fait à l'export. Les `EX-#` sont des
propositions de l'agent lecteur, que les designs pèsent. Les valeurs de Trillion3D sont des constats et
des indices, à mesurer en natif (T3D-9). Ce que Trillion3D tient d'Unreal ne se reprend pas (T3D-10).

### 12.0 Ce qui vient d'Unreal : ne se reprend pas (T3D-10)

La « référence » dont parle le source de Trillion3D est le moteur de bureau Unreal Engine ; les
fonctionnalités publiques correspondantes sont les ombres virtuelles (Virtual Shadow Maps), Lumen
(cache de surface, cache de radiance, sondes écran) et le post-traitement du moteur. Le tableau dit,
élément par élément, ce que le source de Trillion3D déclare et **la classe** qui en résulte (celles de
l'en-tête) : **1** établi repris d'Unreal, jamais repris ; **2** origine à établir, indice permis à
mesurer ; **3** du mainteneur, notion à peser. Aucun nom interne d'Unreal n'est cité ici. Quand le source
ne dit rien, la valeur est de classe 2 : une coïncidence avec les réglages publics d'Unreal n'en fait pas
une classe 1. L'étude des niveaux de rendu (10.0) fait foi pour les niveaux et l'anticrénelage temporel.

| Élément | Ce que dit le source de Trillion3D | Classe |
|---------|------------------------------------|--------|
| Ombres virtuelles par pages : architecture, nom, table de pages sur pool physique, marquage des pages par les pixels | commits `02eaa06541` et `d8d0ae4c05` : « les cartes d'ombre suivent le montage, le cache, le marquage et la coupe de la référence », « les étapes de la référence dans son ordre » ; le contrôle de noms du mainteneur refuse « carte d'ombre virtuelle » | **1** : repris |
| Réglages d'ombre : pool de **4 096** pages, qualité, portes des lumières locales, fondus (64 / 32, exposant 0,25), texels par pixel, lumière lointaine, seuil statique de 100 images, biais, cascades du repli classique | le commentaire de la table des réglages d'ombre : chacun porte « le nombre de la référence » et les rangées de ses niveaux ; le défaut est la quatrième rangée (étude des niveaux de rendu, 10.0) | **1** : repris, 4 096 compris |
| Structure de page : 128×128 texels, niveau 0 de 128×128 pages, 8 mips | aucun commentaire lu ne les nomme | **2** : indices permis |
| Clipmaps du soleil, niveaux 3 à 22, clipmap de première personne | l'architecture suit la référence (commits ci-dessus) ; le premier niveau de 16 cm est un **écart déclaré** : « 3, plus fin que 6 de la référence » ; D-5 | **1** : architecture et niveaux ; **3** : le premier niveau de 16 cm |
| Plan classique en repli : 4 cascades, biais 10 / 3 / 0,9 | réglages de la table d'ombre ; la distance de 400 m n'y est pas lue `[à vérifier]` | **1** : réglages de la table ; **2** : 400 m |
| Cache de surface (cartes par maillage, 6 axes, atlas en pages, mise à jour sous budget) | nom refusé par le contrôle de noms ; les réglages ont « le défaut de la référence » sauf écarts déclarés (cartes minces, tracé de triangles) | **1** : nom, architecture, budgets et seuils ; **3** : les écarts déclarés du 1er novembre |
| Cache de radiance (sondes monde en cascades) | nom refusé par le contrôle de noms (« cache de radiance ») ; aucun commentaire lu ne nomme les valeurs | **1** : nom et architecture ; **2** : les 4 × 48 cellules et le pool de 16 384 sondes |
| Sondes écran : tuile de 16 px, 8 adaptatives, octaèdre 8×8, harmoniques d'ordre 3 ; niveau par défaut `ultra` | nom refusé par le contrôle de noms ; commentaires : « les rangées d'échelonnement de la référence », les réglages ayant par défaut la rangée `ultra` | **1** : nom, architecture, valeurs, `ultra` par défaut comprise ; **2** : les étiquettes `high`, `ultra`, `cinematic` (étude des niveaux de rendu, 10.0, qui fait foi) ; **3** : les corrections D-12 à D-32 |
| Champ de distance par maillage (briques 8³, ±4 voxels, 3 mips) et champ global (4 clipmaps de 128 voxels) | commentaires : chaque réglage est « le réglage de la référence de même nom, avec son défaut » ; le défaut du champ de maillage est « celui de la référence » | **1** : repris |
| Noms des niveaux de rendu `smooth`, `balanced`, `fine`, `max`, `cinematic` et leurs échelles de distance | l'étude des niveaux de rendu (10.0) fait foi : rangs et échelles repris, étiquettes sans origine établie | **1** : rangs et échelles ; **2** : les étiquettes |
| Niveaux de réflexions `off`, `medium`, `high`, `ultra`, `cinematic` ; rugosité tracée 0,4 | commentaire : « chaque défaut est celui de la référence, sauf ceux déclarés ÉCART » ; `balanced` et `fine` en `high` sont « un cran au-dessus de la rangée `medium` de la référence » | **1** : rangées et défauts, 0,4 compris ; **3** : tous les écarts déclarés de la section 9 ; **2** : les étiquettes |
| Grille de lumières : architecture ; cellules de 64 px, 32 tranches | commentaires et tests : « comme la grille de la référence », « la référence n'élargit ni la profondeur ni la portée » ; les valeurs de cellule et de tranches ne sont pas nommées | **1** : architecture ; **2** : 64 px et 32 tranches |
| Types et unités de lumière, mobilité par défaut, F0 diélectrique 0,08 × spéculaire | commentaires : « chaque défaut est celui de la référence » pour les lumières simples et leurs formes ; F0 : aucun commentaire | **1** : défauts de types, de formes et de mobilité ; **2** : le reste (GGX, Schlick et le diffus rugueux sont des modèles publiés) |
| Bloom (six flous : tailles, teintes, intensité 0,675) et ses niveaux | commentaires : « chaque réglage a le défaut de la référence », « les rangées d'échelonnement de la référence : 3 / 3 / 4 / 5 / 6 flous » | **1** : repris |
| Courbe filmique (pente 0,88, pied 0,55, épaule 0,26, noir 0, blanc 0,04) et désaturations ; étalonnage | commentaire du film : « chaque réglage a le défaut de la référence, de sorte qu'avec rien d'écrit l'image est celle de la référence » | **1** : repris |
| Exposition par histogramme (10e à 90e percentile, montée 3, descente 1), exposition locale, mode manuel | commentaires : « l'exposition par défaut, celle de la référence », « chaque réglage a le défaut de la référence » | **1** : repris |
| Suréchantillonnage temporel à niveaux `off` à `max` | l'étude des niveaux de rendu (2.2, 10.0) fait foi : le message du commit `81a7a3f50b` dit que la passe suit les passes de la référence avec ses niveaux ; l'implémentation en compute et ses corrections sont de Trillion3D | **1** : niveaux et réglages ; **2** : les étiquettes `low` à `max` ; **3** : les corrections (D-25, D-35) |
| Modes de résolution dynamique, fraction par défaut | l'étude des niveaux de rendu (3.4, 10.0) fait foi : mécanisme comparé à la référence ; la garde de 30 images par seconde, le visé, la cadence sont du mainteneur | **1** : mécanisme ; **3** : garde, visé, cadence ; **2** : défauts des dix réglages autres que le budget |
| Eau à couche unique, peau à diffusion sous la surface, cheveux, translucidité par volume | commentaires : « chaque défaut est celui de la référence » ; niveaux de diffusion et de volume : « ses propres rangées » | **1** : réglages et niveaux, cheveux compris (leurs commentaires parlent de l'unité de pixel de la référence) |
| Brouillard de hauteur, volume de brouillard par niveau, atmosphère par tables, nuages | aucun commentaire lu pour le brouillard ; les niveaux du ciel sont « les rangées 0, 1, 2 et la cinquième de la référence » | **2** : brouillard ; **1** : les onze réglages d'atmosphère écrits par les niveaux |

**Ce que le mainteneur a mesuré, corrigé ou réglé lui-même** (classe 3) : tous les écarts déclarés de la
section 9 (biais de lissage des reflets 0,1, couleur de scène non échantillonnée, distance maximale de tracé
des reflets 2 000 m, impacts d'écran confiés au tracé de scène, tracé d'écran lointain pour tout rayon,
cache de radiance dans les reflets, rayons matériels coupés, niveaux `balanced` et `fine` en réflexions
`high`, aucun rayon d'ombre par défaut avec filtre doux, premier clipmap à 16 cm, probabilité minimale de
rayon de sonde 0,005, cartes éclairées par le soleil via le champ global, ordre de fusion des cascades par
bruit bleu) ; les corrections du journal D-1 à D-38 (les sondes écran, le jitter, les historiques, les
fuites, les reflets : D-8 à D-32) ; les tests GPU nommés ; les budgets du banc d'audit ; la règle « aucune
lumière ambiante en dur » ; la pré-exposition à valeur unique ; le biais en mètres. **L'architecture
actuelle de la lumière indirecte n'est pas dans cette liste** : elle est de classe 1 (ligne des sondes
écran, du cache de surface et du champ de distance) ; seul le fait de l'avoir mise à la place du proxy de
septembre est de l'histoire du mainteneur (journal, D-8 à D-10). Les chiffres de coût sont mesurés dans
Dawn sur M2 Max seulement.

### 12.1 Propositions

Lecture : « dans Trillion3D : X ; indice, à mesurer en natif (T3D-9) » est un constat, jamais une
exigence. « À l'export web » désigne une règle qui ne vaut que pour la cible web (T3D-3).

**renderer.md**

- **EX-1** Proposition : une image immobile ne coûte aucun travail (aucune page d'ombre, aucune passe d'indirect, aucune passe de suréchantillonnage une fois l'historique plein). Dans Trillion3D : l'historique est plein à 16 échantillons à l'affichage ; valeur de classe 1, défaut de la référence (12.0) : elle ne se reprend pas, la valeur native se mesure.
- **EX-2** Proposition : écrire toute lumière pré-multipliée par une exposition connue sans attendre le GPU, recaler tout historique par le rapport des pré-expositions, et borner l'écriture finale à ce que le format de stockage supporte. Dans Trillion3D : coupure à 32 256 par canal parce que les cibles sont en demi-flottants, ciel capturé à `2^-4`. Les demi-flottants sont un choix de format ; le natif peut stocker plus large (Q-8) : valeurs de Trillion3D, indices.
- **EX-3** Proposition : résoudre la matière par classes de matériaux, en classant d'abord les pixels. Dans Trillion3D : un dispatch par classe, trois couches `rgba16float` (base + métal ; normale + rugosité ; émission + occlusion) et un mot de drapeaux `u32`. Disposition propre à Trillion3D, indice ; le design choisit la sienne.
- **EX-4** Proposition : prévoir qu'une image très longue puisse être coupée en plusieurs buffers de commandes soumis dans l'ordre, parce que le chien de garde de macOS interrompt un buffer trop long et perd le device (D-34). Cette contrainte est celle de la plateforme native macOS, pas du navigateur : elle vaut pour Trillion3D Desktop comme pour l'export ; le nombre de morceaux (4 au plus dans Trillion3D) est un indice, à mesurer.
- **EX-5** Proposition : prouver chaque changement de lumière par des tests GPU nommés, du genre de ceux de Trillion3D : rebond et reflet identiques sous jitter à 1 % sur 64 images (D-25), miroir sans escalier (D-19), verre rencontré comme un mur, traînée d'une lampe animée nulle, ombre de contact absente sous une vitre.
- **EX-6** Proposition : un banc « fantômes » qui compare à une référence faite de la moyenne d'images jitterées, avec une métrique perceptuelle, un masque de désocclusion, un scintillement de vue fixe et un plancher A/A, et dont les seuils ne font que baisser. Dans Trillion3D : référence par moyenne de `facteur²` images (Hammersley) sommées en 32 bits, LDR-FLIP, fenêtre de 8 images, scintillement par différence seconde (> 3, 10, 25 niveaux), marge 5 % + 0,002 ; indices (Q-10).

**eclairage.md**

- **EX-7** Proposition : n'éclairer que par des lumières déclarées (aucune ambiance fixe) et offrir une vue sans éclairage de diagnostic (nommée `unlit` dans Trillion3D). Règle du mainteneur (D-18).
- **EX-8** Dans Trillion3D : soleil, point, spot, rectangle, tube et sphère ; unités candela, lumen, nit, EV, « sans unité » (5 000 = 8 cd) ; carré inverse + 1 cm², fenêtre à la portée, cône par carré de rampe, disque solaire de 0,5357° ; défauts de types, de formes et de mobilité de classe 1, repris de la référence (12.0) ; conventions d'unité et de sans-unité : classe 2, indices. Proposition : un jeu de types et d'unités physiques de lumière, conventions à fixer par le design.
- **EX-9** Dans Trillion3D : grille de cellules de 64 px et 32 tranches logarithmiques (4,05 par doublement), au plus 64 lumières par cellule avant un parcours complet, tuiles 8×8 classées en trois classes avec des programmes taillés par classe. Architecture de la grille de classe 1 (« comme la grille de la référence », 12.0), qui ne se reprend pas ; cellules de 64 px et 32 tranches de classe 2 : indices permis, à mesurer en natif. Proposition : découper les lumières par une structure spatiale et classer les tuiles par complexité de matériau.
- **EX-10** Proposition : une distribution GGX calculée sans anneau à la rugosité plancher (Trillion3D la calcule avec le sinus par produit vectoriel, en section 2), un Fresnel sans `pow`, un diffus rugueux conservatif d'énergie et une compensation d'énergie. Dans Trillion3D : part de rugosité 0,4, tables de compensation ; indices. Les modèles sont publiés ; la forme numérique robuste est un enseignement du mainteneur.
- **EX-11** Proposition : calculer par lumière une ombre de surface, une ombre de transmission et un terme de contact.
- **EX-12** Proposition : une ombre de contact en rayon écran court, jitteré. Dans Trillion3D : 8 pas, épaisseur relative 0,005, 8 lumières au plus par pixel ; indices.
- **EX-13** Proposition : éclairer les translucides par un volume autour de la caméra et par une boucle directe, avec un terme de lumière commun, et tracer l'eau à couche unique avec une copie de scène. Les quatre modes de translucidité de Trillion3D ont leurs réglages de classe 1 (12.0) : nos noms, nos modes.
- **EX-14** Dans Trillion3D : brouillard de hauteur (loi `2^(−falloff·(y − h))`, 0,002 et 0,02), volume de brouillard de cellules 8 px × 128 tranches avec historique 0,9, atmosphère par tables ; valeurs par défaut, indices. Proposition : brouillard de hauteur, volume de brouillard et atmosphère, valeurs réglables.

**ombres-virtuelles.md**

- **EX-15** Dans Trillion3D : pages marquées depuis la profondeur (pas 2×2), seules les pages marquées sont allouées et dessinées, pool fixe de pages de 128×128 en deux couches (statique, dynamique), 4 096 pages par défaut, jamais de refus, biais global relevé à 85 % de remplissage. L'architecture et les valeurs des réglages (4 096 pages compris) sont de classe 1, reprises du moteur de bureau (12.0) : ne se reprennent pas ; la structure de page est de classe 2. Proposition : des ombres à résolution virtuelle allouées à la demande des pixels, jamais en refus sous pression ; architecture et tailles à concevoir et à mesurer en natif.
- **EX-16** Proposition : invalider les pages par les boîtes des casseurs qui bougent, et traiter comme statique ce qui est immobile depuis un nombre d'images réglable (100 dans Trillion3D : réglage d'ombre de classe 1, 12.0 ; ne se reprend pas) ; les lumières locales sans mouvement ne redessinent rien.
- **EX-17** Dans Trillion3D : clipmaps pour le soleil (niveaux 3 à 22, texel du premier niveau 16 cm, écart déclaré), clipmap de première personne séparé, repli classique à 4 cascades sur 400 m. Architecture des clipmaps et niveaux 3 à 22 de classe 1, repris du moteur de bureau (12.0) : ne se reprennent pas ; le premier niveau de 16 cm est un écart du mainteneur (classe 3). Proposition : une couverture du soleil par niveaux emboîtés et un repli simple.
- **EX-18** Dans Trillion3D : quatre portes avant qu'une lumière locale reçoive une carte (résolution en pixels × 1,27324 ou 2,54648 ; entière au-dessus de 64, éteinte sous 32 ; exposant 0,25), lumières lointaines dessinées une fois ; ces seuils sont des réglages d'ombre de classe 1 (12.0) : ils ne se reprennent pas. Proposition : ne donner une carte à une lumière locale que si sa résolution à l'écran le justifie, seuils réglables.
- **EX-19** Proposition : filtrer sans rayon par défaut, par un filtre doux. Dans Trillion3D : 4×4 texels, plan du récepteur reporté et relevé de la moitié de la montée, pénombre du soleil recherchée à l'écran, rayons jitterés optionnels avec débruitage ; choix du mainteneur (écart déclaré), indice. Voir Q-4.
- **EX-20** Proposition : exprimer les biais en mètres ou en texels, jamais en profondeur normalisée (D-2) ; dans Trillion3D, un demi-texel le long de la normale, indice.
- **EX-21** Proposition : une mesure en millisecondes du coût d'ombre, et une ombre indépendante de la distance de la caméra (cas `crate-self-shadow` de D-7, resté ouvert).

**illumination-globale.md**

- **EX-22** Dans Trillion3D : champ de distance par maillage (briques 8³, ±4 voxels, 3 mips), champ global à 4 clipmaps de 128 voxels, cache de surface en atlas 4096² de pages de 128, sondes monde en cascades 4 × 48³, sondes écran (tuile 16 px, 8 adaptatives, octaèdre 8×8, harmoniques d'ordre 3), niveau `ultra` par défaut. C'est l'architecture du moteur de bureau (classe 1, 12.0) : elle ne se reprend pas, niveau `ultra` par défaut compris. Proposition : le design d'illumination globale choisit ses représentations de la scène et ses niveaux par la mesure, et nomme ses notions ; les chiffres de Trillion3D (2,3 à 5,2 ms de sondes écran sur M2 Max) servent de point de comparaison (Q-2, Q-12).
- **EX-23** À peser : mettre à jour la représentation de surface sous un budget par image et par ancienneté. Dans Trillion3D : direct = atlas/32 texels par image, radiosité = atlas/64, 8 lumières par tuile, 16 rayons par sonde de radiosité tous les 4 texels, biais 10 cm, 300 captures par image, page non lue retirée après 256 images ; budgets de classe 1, défauts de la référence (12.0) : ils ne se reprennent pas.
- **EX-24** À peser : n'allouer une sonde monde que là où l'image lit. Dans Trillion3D : pool 16 384, 100 à 350 sondes par image, rendue après 8 images sans lecture, refaite d'un coup quand la couleur du soleil ou du ciel change de plus de 4× ; pool et délais de classe 2 (indices permis), sondes par image de classe 1 (rangées des niveaux, 12.0).
- **EX-25** Dans Trillion3D : historique des sondes écran à quatre mots par pixel (10 images, compteur long à 127 images au repos), filtre spatial en 3 passes pondéré par profondeur et angle ; indices. Proposition : accumuler dans le temps avec un compteur long au repos et filtrer dans l'espace avec des poids de profondeur et d'angle.
- **EX-26** Proposition : réagir au mouvement : l'impact prend la vitesse du placement qui l'éclaire, mise à jour rapide, maintien, pré-flou sur la surface du pixel, filtre d'historique jeune, mémoire courte de luminance, rejet par la normale (D-26, D-27). Dans Trillion3D : maintien 7 images, coupures à 3 bruits sur 2 images et 6 sur 1 ; indices.
- **EX-27** Proposition : n'utiliser que les sondes du côté de la surface, rejeter un rayon qui retrouve sa propre surface dans le fondu, estimer un pixel orphelin par les sondes voisines, ne jamais rendre noir un impact sans carte, traiter un rayon épuisé à poids zéro (D-13, D-28 à D-31).
- **EX-28** Proposition : toute lumière, tout ciel et toute surface émissive arment l'éclairage indirect (D-32).
- **EX-29** Proposition : retirer le changement de jitter de toute lecture d'historique et d'impact d'écran (D-25).
- **EX-30** Dans Trillion3D : chaîne de reflets à sept replis (écran 50 pas épaisseur 4 pixels ; champs par maillage 1,8 m ; champ global 2 000 m ; triangles pour miroirs rugosité ≤ 0,1, 512 boîtes ; écran lointain ; cache de radiance rugosité 0,2 à 0,35 ; environnement). Les valeurs par défaut de la chaîne sont de classe 1 hors écarts déclarés (classe 3, 12.0). Les limites de 512 boîtes et de 256 pas sont des limites du compute web (section 11) : à l'export web. Proposition : un ordre de replis de la plus précise à la moins coûteuse, sans trou, valeurs mesurées en natif ; les rayons matériels sont à peser (Q-2).
- **EX-31** Proposition : un seul chemin de reflet pour tous les lobes (le miroir est la limite à écart nul), sans anneau à la bascule (D-22). Dans Trillion3D : rugosité tracée jusqu'à 0,4, fondu 0,1, biais de lissage 0,1 (écart déclaré, classe 3) ; rugosité et fondu de classe 1 (12.0).
- **EX-32** Dans Trillion3D : 12 images d'historique de reflets, étendues à 96 pour un miroir au repos (8 tours de bruit), écrêtage de voisinage d'échelle 1, filtre bilatéral réservé aux pixels jeunes ou bruyants ; indices. Proposition : débruiter les reflets par accumulation et écrêtage, avec un historique étendu au repos (D-24).
- **EX-33** Proposition : tracer la face avant des transparents, supporter captures de réflexion, cube ambiant et ciel capturé en temps réel. Dans Trillion3D : neuf harmoniques, 2 faces par image ; la capture par tranches vient d'une limite du web (section 11), à l'export web.
- **EX-34** Proposition : occlusion à courte portée dans les sondes (normale cassée aux niveaux hauts) ; l'occlusion ambiante classique seulement quand le rebond est coupé.

**upscaling.md**

- **EX-35** Dans Trillion3D : suréchantillonneur à cinq niveaux (`low` à `max`) aux réglages cités en 6, historique 16 échantillons à l'affichage, 4 en mouvement, résurrection 2 images toutes les 31, remise à zéro sur coupure (100 m ou 75°). Niveaux et réglages : classe 1, repris de la référence (12.0, étude des niveaux de rendu 10.0) ; étiquettes : classe 2. Proposition : un suréchantillonnage temporel à niveaux réglables ; nos noms (DEC-060).
- **EX-36** Proposition : une résolution dynamique sur budget de frame, avec plancher de cadence et retour mesuré. Dans Trillion3D : modes 1, 1/1,5, 1/1,7, 1/2, 1/3, marge 10 %, plancher 30 images par seconde, baisse par seizièmes, retour après 4 s ; la garde et son plancher de 30 images par seconde sont du mainteneur (classe 3) pour une page web : DEC-069 vise bien plus haut pour Desktop (étude des niveaux de rendu, 9.3 et EX-14) ; le mécanisme est de classe 1, les défauts de dix réglages de classe 2 (étude des niveaux de rendu, 10.0).
- **EX-37** Dans Trillion3D : exposition par histogramme de 64 cases (10 % à 90 %, montée 3, descente 1, transition 1,5, plage −10 à +20) sur demi-image, courbe de compensation de 64 échantillons, exposition locale, mode manuel physique ; valeurs de classe 1, reprises du moteur de bureau (12.0) : elles ne se reprennent pas. Proposition : une exposition automatique par histogramme, locale en option, et un mode manuel physique.
- **EX-38** Dans Trillion3D : tonalité filmique cuite en table, bloom à six flous (intensité 0,675), vignette, grain, dither sur indice d'image ; la courbe et le bloom sont de classe 1, défauts de la référence selon les commentaires (12.0). Proposition : une finition (tonalité, bloom, vignette, grain, dither) dont les courbes et teintes sont les nôtres, à régler et à mesurer ; ne pas reprendre les teintes ni la courbe.

**Questions pour les designs**

- **Q-1** (tous) Les noms hérités (cache de surface, cache de radiance, sondes écran, cartes d'ombre virtuelles) viennent d'un moteur tiers. La règle est tranchée : ce que Trillion3D tient d'Unreal ne se reprend pas (T3D-10, DEC-037), et nos noms l'emportent (DEC-060). Reste à nommer nos propres notions ; la correspondance se fait à l'export.
- **Q-2** (illumination-globale) La marche de champ global et le parcours de triangles tiendront-ils les 2,3 à 5,2 ms des sondes écran sur M2 Max sans rayons matériels, ou faut-il viser les rayons matériels en premier ?
- **Q-3** (illumination-globale) Les atomiques 64 bits permettent une rastérisation en une passe ; modifient-ils la chaîne d'impact (pages et cache de surface) ?
- **Q-4** (ombres-virtuelles) Quelle valeur de `shadowRayCountDirectional` faut-il par défaut : 0 (filtre doux) ou ≥ 1 ? Le choix de Trillion3D est 0 pour supprimer les dents et le bruit.
- **Q-5** (ombres-virtuelles) La dépendance de l'ombre à la distance caméra (D-7, ouvert) a-t-elle une cause connue côté clipmap, dans le biais ou dans l'invalidation ?
- **Q-6** (renderer) Les 8 buffers de stockage et 16 textures ne s'appliquent plus : quel agencement de liaisons remplace les astuces (proxy dans un seul buffer, front layer en deux passes) ?
- **Q-7** (renderer) Faut-il garder le mécanisme de modules à code différé (famille de code récupérée à la première image) ? Il vient du web ; en natif tout est précompilé.
- **Q-8** (illumination-globale) Quelle précision pour la pré-exposition (demi-flottant) ? Trillion3D Desktop peut-il stocker plus large et garder le clip à 32 256 ?
- **Q-9** (upscaling) Le redémarrage de l'historique des sondes à chaque pas de résolution dynamique (D-37) est-il acceptable ?
- **Q-10** (illumination-globale) Quel oracle de vérité : la moyenne de `facteur²` images (Trillion3D), un traceur de chemins (module `pathTracing`, 2 048 échantillons, 32 rebonds par défaut), ou les deux ?
- **Q-11** (eclairage) Les lumières échantillonnées sont-elles dans le périmètre de P3 ou de P10 ?
- **Q-12** (illumination-globale) **Close** par T3D-5 et DEC-071 : les valeurs à `ultra` sont de classe 1 (repris d'Unreal, 12.0) ; elles ne sont ni un niveau retenu ni un point de départ, et le design choisit ses niveaux par la mesure sur la machine de référence. Numéro conservé.
- **Q-13** (renderer) Ordre de livraison : Trillion3D a mesuré écran, puis champ de distance et cache, puis sondes (étapes L0 à L6 de sa stratégie : une leçon du mainteneur, classe 3). Le plan de Trillion3D Desktop (P3, P10) a-t-il un ordre propre, et que gagne-t-il à mesurer l'écran d'abord ?

## 13. Limites de l'étude

- [à vérifier] non lus : shaders détaillés des sondes écran, du cache de radiance, de la marche de champ et de la reconstruction des reflets ; résolutions exactes des passes 12 à 14 ; cheveux, nuages, atmosphère, particules ; valeurs des seuils du banc fantôme ; corps de la plupart des 17 772 commits ; historique du dépôt de l'éditeur (417 commits) hors audits ; `bench/dawn/runs` (scénarios, pas de résultats).
- L'historique n'a que deux mois (12 septembre au 16 novembre 2026) ; le premier état du rebond (proxy) a disparu du code et n'est connu que par le journal.
- Le journal d'orchestration (`orchestration/JOURNAL.md`, 6 302 lignes) a été lu par sondage de sections ; ceux des chiffres du rebond qui viennent de machine non calme (charge 21 à 68) ne sont pas des mesures de performance.
- Les noms de la filiation (« référence ») ne sont pas résolus ici : cette fiche ne cite aucun nom interne du moteur tiers.
- **Tests des difficultés.** 30 des 38 difficultés du journal n'ont aucun test relevé (début de la section 9). T3D-4 les exige pour celles qui concernent le natif : ils sont à définir par les designs. D-7 reste ouverte.

**Sources lues** (chemins sous `Trillion3D-Motor/` sauf mention)

- `README.md` : objectifs, budgets fixes, aucune lumière ambiante.
- `AGENTS.md` : règles de travail, machine, mesures isolées.
- `docs/AUDIT-PERF.md` : mesures par passe, pistes sans perte rejetées, compromis visuels.
- `docs/TESTS.md` : organisation des tests, golden de frame.
- `docs/SHADOWS.md` : index des ombres.
- `docs/shadows/one-frame.md` : ordre d'une frame d'ombres.
- `docs/shadows/reading-the-shadow.md` : filtre, pénombre, biais.
- `docs/shadows/pages-and-the-pool.md` : pool de pages.
- `docs/shadows/local-lights-shadow-gates-and-distant-lights.md` : portes, lumières lointaines.
- `docs/shadows/classic-shadow-maps.md` : cascades de repli, biais.
- `docs/shadows/memory.md` : tailles et règles du pool.
- `docs/engine/the-frame-in-order.md` : ordre des passes.
- `docs/engine/direct-lighting.md` : passes éclairées, grille, ombres de contact.
- `docs/engine/surface-cache.md` : cache de surface.
- `docs/engine/light-that-bounces.md` : sondes, rayons, historiques, difficultés.
- `docs/engine/distance-fields.md` : champs de distance.
- `docs/engine/ambient-occlusion.md` : AO.
- `docs/engine/exposure-and-the-display-curve.md` : exposition, pré-exposition, courbe.
- `docs/engine/the-display-finishing.md` : bloom, exposition locale, grain, dither.
- `docs/engine/effect-chain.md` : chaîne d'effets.
- `docs/engine/temporal-antialiasing.md` : suréchantillonneur.
- `docs/engine/fog.md` : brouillard.
- `docs/engine/atmosphere-and-sky-light.md` et sous-dossier (`sky-light.md`, `sky-light-captured-scene.md`) : ciel.
- `docs/engine/transparent-surfaces.md`, `subsurface-scattering.md`, `material-surfaces.md`, `volumetric-lightmap.md` : translucides, peau, matière, lightmap.
- `docs/engine/modules.md` : lu par grep (modules de lumière).
- `docs/format/raytracingbin.md` : fichier de rayons.
- `docs/sdk/lights.md`, `lights/declared-lights.md`, `lights/a-lamps-cone-fall-off-and-share-of-light.md`, `light-shapes.md` : lumières et unités.
- `docs/sdk/reservoir-gather-of-the-indirect-light.md`, `ray-traced-sky-light.md`, `path-tracer-and-its-denoiser.md` : variantes et oracle.
- `docs/sdk/lights/translucency-global-illumination-volume.md`, `a-see-through-surface-lit-from-the-translucency-lighting-vol.md`, `single-layer-water.md`, `sorted-translucency.md`, `sampled-lighting-guide-filter.md` : translucides, eau, lumières échantillonnées.
- `docs/sdk/captures-and-image-checks.md` : mode de référence.
- `docs/sdk/canvas-camera-and-teardown/ambient-cubemap-and-reflection-captures.md`, `render-scale-and-frame-rate.md` : cube ambiant, captures, résolution dynamique.
- `packages/sdk-core/src/runtime/settingFamilies.ts`, `renderSettings.ts`, `qualityLevels.ts`, `qualityNames.ts` : registre et niveaux.
- `packages/sdk-core/src/contracts/reflectionLevels.ts`, `reflectionOptions.ts`, `volumetricFogOptions.ts`, `materialAbi.ts` : réflexions, brouillard, niveau d'anticrénelage.
- `packages/sdk-core/src/bounce/screenProbeLevels.ts`, `screenProbeOptions.ts` : niveaux et réglages des sondes.
- `packages/sdk-core/src/scene/light/contracts.ts` : grille de lumières, disque solaire.
- `packages/sdk-browser/src/session/world/settings.ts` : registre du monde.
- `packages/sdk-browser/src/diagnostic/time/stage/passLabels.ts` : étiquettes de passes.
- `packages/sdk-browser/src/lighting/standardLighting.ts`, `lighting/deferred/indirectPassWgsl.ts`, `lighting/reflections/constants.ts`, `lighting/shadows/vsm/constants.ts` : shaders et constantes.
- `packages/sdk-browser/src/post/taa/levels.ts` : niveaux de suréchantillonnage.
- `bench/dawn/ghost/thresholds.ts`, `flicker.ts`, `disocclusion.ts` : banc fantôme.
- `bench/dawn/parity/metrics.ts`, `bench/dawn/model/lightingPasses.ts`, `passConstants.ts` : parité et modèle de coût.
- `tests/gpu/bounce/bounce-under-jitter.gpu.ts`, `still-bounce-under-jitter.gpu.ts`, `mesh-probes.gpu.ts` : preuves du rebond.
- `tests/gpu/reflections/reflection-under-jitter.gpu.ts`, `sphere-staircase.gpu.ts`, `coverage.gpu.ts`, `glass.gpu.ts`, `body.gpu.ts` : preuves des reflets.
- `tests/gpu/vsm/glass-contact.gpu.ts`, `animated-caster-trails.gpu.ts`, `crate-self-shadow.gpu.ts` : preuves d'ombres.
- `git log` et `git show` (lecture seule) : messages et corps de commits, `orchestration/JOURNAL.md` (état du 15 sept.), `docs/LIGHTING_STRATEGY.md` (commit 861769bed4).
- `Trillion3D-Editor/docs/fr/audit-performances.md`, `audit-materiaux.md`, `ecarts-moteur.md` : audits de l'éditeur, constat d'ombre ouverte.
- `Trillion3D-Site/site/examples/chase/look.ts` : exemple de scène (soleil à 7° d'élévation, brouillard et ombres du soleil).
- `AGENTS.md` et `docs/plan/P10-rendu-avance.md` (début) de Trillion3D Desktop : contexte. `docs/plan/P3-renderer.md` n'a pas été lu en détail.
