# Trillion3D : la lumière, les ombres, l'illumination globale et les reflets

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait
> d'Unreal : des noms, des valeurs par défaut, l'architecture de la lumière indirecte et
> des ombres (DEC-037). Ces points ne se reprennent pas. Relire Trillion3D et remettre
> cette étude à jour avant de s'en servir (`docs/regles/11-trillion3d.md`, T3D-11).

Fiche de référence pour les designs `renderer.md`, `eclairage.md`, `upscaling.md`, `ombres-virtuelles.md` et `illumination-globale.md`. Elle décrit ce que fait Trillion3D (moteur du mainteneur, runtime WebGPU en TypeScript, compilateur d'assets en Rust), pour que Trillion3D Desktop le refasse en natif sans rouvrir Trillion3D. Les noms de Trillion3D sont cités tels quels : ce sont des repères, et le mainteneur autorise Trillion3D Desktop à les reprendre.

Trois mises en garde.

- **Filiation.** Les documents de Trillion3D disent que beaucoup de valeurs par défaut sont « celles de la référence », c'est-à-dire d'un moteur tiers. Les écarts volontaires sont déclarés « deviation » dans ses commentaires ; la section 9 les relève. Plusieurs noms de Trillion3D (cache de surface, cache de radiance, sondes écran, cartes d'ombre virtuelles) viennent de cette filiation. Voir Q-1.
- **Deux époques.** Du 14 au 16 septembre 2026, l'éclairage indirect était un proxy de triangles avec grille de sondes en harmoniques sphériques. Il a été remplacé fin octobre par l'architecture actuelle. Cette fiche décrit l'actuelle ; l'ancienne n'apparaît que dans le journal des difficultés, parce qu'elle explique des choix.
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

**Technique.** Cartes d'ombre virtuelles : table de pages au-dessus d'un pool physique fixe en deux tranches (dynamique, statique). Page de 128×128 texels (64 Kio) ; niveau 0 de 128×128 pages (16 384 texels de côté), 8 mips. Aucune lumière ne prend de page d'elle-même : les pixels marquent les pages qu'ils lisent, seules celles-ci sont allouées et dessinées, une page que personne ne marque est évincée par rang de pool. Pool par défaut `shadowMaxPhysicalPages` 4 096 (256 Mio ; 128 Mio à 2 048, 512 Mio à 8 192), arrondi à des rangées de 128 pages et borné par la taille de liaison du device. Un pool plein relève le biais de résolution global au lieu de refuser (`shadowDynamicResolutionMaxPagePoolLoadFactor` 0,85, `…MaxResolutionLodBias` 2).

**Une frame d'ombres**, dans l'ordre : 1. invalidation (une diff des boîtes monde et des mots de mobilité des placements ; les boîtes de ce qui bouge périment les pages de leur ancienne et nouvelle place ; immobile depuis `shadowCacheFramesStaticThreshold` 100 images : couche statique) ; 2. plan (cartes de soleil, lumières locales, identifiants) ; 3. report d'adresses de pages ; 4. marquage depuis la profondeur (pas de 2 px en X et Y, dilatation de bordure 0,05) ; 5. allocation ; 6. raster d'ombre (une coupe pour tous les casseurs et toutes les vues, chaque vue choisissant son niveau de détail ; garde d'occlusion par pyramide) ; 7. projection : masque par pixel, un mot de quatre bits par lumière jusqu'à `shadowOnePassProjectionMaxLightsPerPixel` 16, au-delà un échantillon de la carte propre ; 8. pénombre et débruitage. `shadowQuality` 0 s'arrête au plan : aucune carte.

**Soleil.** Clipmaps : niveaux 3 à 22 par défaut (`shadowClipmapFirstLevel` 3 = texel de 16 cm, `…LastLevel` 22), clipmap de première personne séparé (niveaux 8 à 18, `shadowFirstPersonClipmap`). Pages par côté d'un niveau : 64 ; seize niveaux couvrent un rapport lointain/proche de 2^15. Biais de résolution `shadowResolutionLodBiasDirectional` −1,5 (en mouvement −1,5). Plan classique en repli (`shadowVirtualEnable` faux) : distance 400 m × `shadowDistanceScale`, au plus 4 cascades (`shadowCsmMaxCascades`), chacune trois fois plus longue, fondu d'un dixième ; résolution `shadowMaxCsmResolution` 2 048 ; biais `shadowCsmDepthBias` 10, `…SlopeScaleDepthBias` 3, `…ReceiverBias` 0,9.

**Lumières locales.** Quatre portes dans l'ordre : `shadowPointLightShadows`, `shadowResolutionScaleZeroDisables`, `shadowPointLightCubemaps`, puis un fondu par résolution : rayon en pixels × texels par pixel (`shadowTexelsPerPixelPoint` 1,27324 ; spot 2,54648 ; rect 1,27324), borné par `shadowMaxResolution` 2 048 ; entier au-dessus de `shadowFadeResolution` 64, éteint sous `shadowMinResolution` 32, exposant 0,25 entre les deux. Lumière « lointaine » (dont le mip fin tient une page) : une seule page dessinée une fois, rafraîchie à tour de rôle (`shadowDistantLightMode` 1, `shadowMaxDistantUpdatePerFrame` 1). Biais de résolution local −1 (en mouvement +1).

**Filtrage.** Par défaut aucun rayon (`shadowRayCountDirectional` et `…Local` à 0 à tous les niveaux) : la carte est lue par un filtre doux de 4×4 texels, chacun comparé au plan du récepteur reporté au centre du texel et relevé de la moitié de la montée du texel, pente tenue à tan 87°. Un texel au-delà du bord de carte lit le bord, pour qu'une couture de cube ne laisse pas passer de lumière. Les tuiles de bords (bornes 4×4 de chaque page) évitent de lire les prises là où la réponse est certaine. Pour le soleil, une recherche de pénombre en spirale sur l'écran élargit le bord en proportion de la distance à l'occulteur et du rayon angulaire du soleil. Avec des rayons (valeur ≥ 1) : échantillons jitterés par pixel, bruit bleu, débruitage spatial (`shadowDenoiseIterations` 2, 1 pour le soleil), ce qui coûte environ 2,0 ms par itération.

**Biais.** Décalage du point de lecture le long de la normale : un demi-texel (`shadowNormalOffsetTexels`), marge de profondeur couvrant la pente sur l'étendue du filtre, décalage supplémentaire au-delà de 45°. La décision du 14 septembre : biais en mètres, jamais en profondeur normalisée (D-2). `shadowNormalBias` 0,5. Plan classique seulement : `shadowSpotLightDepthBias` 3, point 0,02.

**Ombres de contact** : section 2. **Translucides** : un échantillon de la carte du soleil par défaut, la trace complète en qualité 1 (`shadowTranslucentQuality`). **Cache.** Pages en couche statique conservées tant que rien ne change ; durée de vie d'une page non demandée 1 000 images (`shadowCacheMaxPageAgeSinceLastRequest`), d'une lumière 10 images. Le suivi des lumières immobiles est exigé : une scène sans mouvement redessine zéro page.

## 4. Lumière indirecte

**Choix.** Illumination globale dynamique sans rien cuire, en logiciel (aucun rayon matériel en WebGPU), par un assemblage de cinq éléments : champ de distance de chaque maillage (cuit par le compilateur) composé en clipmaps globaux ; cache de surface (radiance sortante de cartes plaquées sur les maillages) ; cache de radiance (sondes monde en cascades) ; sondes écran avec filtrage temporel ; occlusion à courte portée. Le niveau `screenProbes` vaut `ultra` par défaut. Variantes sélectionnables par `finalGatherMethod` : `screenProbes` (défaut), `irradianceField` (sondes d'irradiance placées autour des pixels, niveau `balanced`), `reservoirs` (un rayon par tuile, rééchantillonnage temporel et spatial, 2 passes de 4 voisins).

**Représentation de la scène.** (a) Champ de distance par maillage : briques de 8×8×8 octets (7 voxels propres), distance dans ±4 voxels, trois mips dont le plus grossier toujours chargé. (b) Champ global : 4 clipmaps de 128 voxels, étendue de vue 20 000 cm sur 8 pour le premier, doublant ensuite, deux clipmaps mis à jour par image, statiques composés à part ; en mode de traçage il passe à 252 voxels, étendue 2 500 cm doublant jusqu'à 80 000 cm. Pas de rayon : au plus 256 par clipmap, surface dilatée de ½ voxel × couverture. (c) Cartes de surface : 6 axes par maillage, résolution suivant la taille à l'écran (puissance de deux, 8 à 512 texels), atlas 4096² en pages de 128 (454 Mio en sept couches 32 bits ; 311 Mio compressé BC7/BC5/BC6H, absent sur WebGPU de base).

**Mise à jour dans le temps.** Cache de surface : au plus 300 captures de cartes par image, retrait des pages non lues après 256 images, retour GPU « feedback » d'un pixel par tuile de 16 qui demande les pages plus fines. Éclairage des texels sous budget : buckets de priorité par ancienneté et distance ; direct = atlas/32 texels par image (530 000 à 4096), radiosité = atlas/64 ; 8 lumières par tuile de 8×8 ; une sonde de radiosité tous les 4 texels, 16 rayons (4²), biais 10 cm ; moyenne sur 4 images. Tout se stabilise en 256 images. Sondes monde : 4 niveaux de 48 cellules centrés sur l'œil, 25 m à 1,04 m pour le premier, doublant ; pool de 16 384 sondes allouées seulement là où l'image lit (marquage depuis les points écran) ; budget par image 100, 150 ou 350 sondes selon le niveau × `screenProbeUpdateSpeed` ; une sonde non lue depuis 8 images est rendue ; file de nouvelles sondes max(1/6 du pool, 4 × budget). Mise à jour complète si la couleur du soleil ou du ciel change de plus de 4×.

**Sondes écran** (`ultra`) : tuile de 16 px, 8 sondes adaptatives, 8×8 rayons par octaèdre, irradiance en harmoniques d'ordre 3, rayon maximal 200 m (`screenProbeMaxTraceDistance`), intensité maximale 10, importance par l'éclairage entrant. Le rayon passe d'abord par l'écran (dernière image éclairée), puis le champ global depuis où l'écran perd le rayon, puis le cache de radiance, puis le ciel. Niveaux : `high` (tuile 32, 16 adaptatives, octaèdre 8, 100 sondes) ; `cinematic` (tuile 8, 4 adaptatives, octaèdre 16, 350 sondes).

**Accumulation et débruitage.** Historique `rgba32uint` par pixel : lumière diffuse, spéculaire rugueux, dos d'une feuille, occlusion et direction ouverte. `screenProbeMaxFramesAccumulated` 10, long compteur jusqu'à 127 images de plus au repos. Filtre spatial des sondes : 3 passes, pondéré par profondeur et angle de l'impact. Près d'un objet mobile (`screenProbeFastUpdateFraction` 0,1, `…MaxFastUpdate` 0,9) : mise à jour rapide, lumière tenue 7 images, pré-flou, filtre d'historique jeune (taps de 4 à 16 sur un disque de tuile/√(n+1)), mémoire courte de luminance (coupure à 3 bruits sur 2 images, à 6 sur 1). Détail en section 9.

**Fuites.** Une sonde derrière la surface « se tient dans le mur » : on garde les sondes du côté de la surface (`spCacheKeepFacing`) et la correction de parallaxe les traite comme dans le plan. Un rayon épuisé (pile de traversée pleine, borne atteinte) pèse zéro, « jamais une fuite ni un assombrissement ». Un rayon qui quitte sa surface et la retrouve dans la zone de fondu est traité comme sans impact (`spMetOwnSurface`). Un hit sans carte n'est jamais noir (`reflectionUncarded`) : image éclairée si elle tient le point, sinon éclairage diffus du ciel × albédo moyen 0,25. Fuite du ciel `reflectionSkylightLeaking` 0 (aucune). Anneaux de niveau de cascade : niveau tracé et lu tiré par le bruit bleu de la tuile (sous 0,99).

**Occlusion ambiante.** Courte portée dans les sondes : recherche d'horizon, 2 tranches × 3 pas, normale cassée (niveaux `ultra`, `cinematic`), `screenProbeOcclusionIntensity` 1, albédo maximal 0,5. L'occlusion ambiante classique (disque ou horizon, `ambientOcclusion`) n'est pas dessinée quand le rebond est actif ; elle sert quand il est coupé (`smooth`), avec occlusion par champ de distance du ciel (9 cônes, historique 0,85) quand le ciel est dynamique.

**Ciel et environnement.** Cube de ciel capturé en temps réel (tranches de 2 faces par image, `skyLightResolutionOverride`), neuf harmoniques, lumière du ciel lue sur la normale pour le diffus, sur le vecteur de réflexion au mip de rugosité pour le spéculaire. Ciel clampé à 32 256 par canal après pré-exposition. Une lumière, un ciel ou une surface émissive qui éclaire le monde arme les sondes (D-31, D-32). Cube ambiant à fournir (`ambientCubemap`), captures de réflexion (cube de 128, sphère ou boîte), lightmap volumétrique cuit pour le brouillard seul.

## 5. Reflets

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

**Suréchantillonnage temporel** (défaut `max`, niveaux `off`, `low`, `medium`, `high`, `max`). Image jitterée, vecteurs depuis le buffer de visibilité, mise à jour d'historique avec rejet de l'ombrage (tuiles de 32 avec chevauchement de 3), anticrénelage spatial avant la mise à jour, tout en compute. `low` : noyau en croix, rien d'autre. `medium` : trois échantillons spatiaux par côté, résurrection. `high` : noyau à voisin lointain mobile, rejet du scintillement, champ de reprojection. `max` : huit échantillons par côté, historique à 200 % du côté (quatre échantillons par pixel d'historique, 16 par pixel d'affichage). Historique de 16 échantillons à l'affichage, 4 à 200 %. Un pixel qui bouge de plus d'un demi-pixel garde au plus 4 échantillons (`temporalVelocityWeightClampingSampleCount`) parce que la lecture bicubique d'historique perd du détail à chaque déplacement (0,884 conservé par lecture sur l'axe). Résurrection : `temporalResurrectionFrames` 2, intervalle 31. Remise à zéro d'historique sur coupure : caméra à plus de 100 m ou axe tourné de plus de 75°. Les formats d'historique sont `rg11b10ufloat` si le device stocke ce format, sinon demi-flottants. Dither de la dernière étape sur l'indice de tirage de l'image, pour qu'un pixel ne bute pas sur les mêmes huit tirages.

**Résolution dynamique.** Modes `native` 1, `sharp` 1/1,5, `mixed` 1/1,7, `fast` 1/2, `turbo` 1/3 ; plancher 1/3. Fraction par défaut de l'affichage : 1 pour 720 px de haut, environ 0,73 en 1080p, 0,5 à partir de 4K. Garde : si 30 images par seconde ne tiennent plus, baisse par seizièmes, remonte en un coup 4 s après. `auto` suit le budget de frame (`dynamicResolutionFrameTimeBudgetMs`, marge `dynamicResolutionHeadroomPercent` 10, historique 16, période 8) ; but : le meilleur diviseur entier du rafraîchissement, jamais sous 30 images par seconde. Chaque pas redémarre l'historique des sondes écran (quelques images de grain, D-37).

**Exposition.** Lumière linéaire pré-exposée ; composition multiplie par l'exposition. Mode `histogram` (défaut) : 64 cases en log2 de luminance sur 30 diaphragmes (−10 à +20), moyenne des logs entre le 10e et le 90e percentile, cible `2^biais · 0,18 / moyenne`, vitesse de montée 3, de descente 1, distance de transition 1,5. Modes `basic` et `manual` (EV100 physique : ISO 100, obturateur 1/60, atténuation de l'objectif 0,78). Courbe de compensation d'exposition cuite en 64 échantillons. Adaptation au temps du monde. **Pré-exposition** : une seule valeur par image connue du CPU (retour du GPU en retard de quelques images), toute lumière écrite × elle, clip à 32 256 par canal à l'écriture finale d'une surface ; les historiques sont remis à l'échelle par `pré.maintenant / pré.avant` ; les captures de ciel utilisent 2^−4 (`cachedLightingPreExposure` 4).

**Tonalité.** Courbe filmique cuite dans une table de 3D lisible en une fois : sRGB → large gamut, élargissement des saturés, courbe par canal en log luminance (pente 0,88, pied 0,55, épaule 0,26, noir 0, blanc 0,04), deux désaturations. Exposition locale (grille bilatérale 32 bandes sur demi-image + flou 50 % de largeur, contrastes 0,8 et 0,8).

**Bloom.** Six flous gaussiens de la chaîne de scène (demi-taille puis 4×4 en moyenne), tailles 0,3, 1, 2, 10, 30, 64 % × 4, teintes 0,3465, 0,138, 0,1176, 0,066, 0,066, 0,061, intensité 0,675 (halo ≈ 9 % de la lumière), noyau `exp(−16,7 (x/rayon)²)`, 32 lectures au plus par passe. `bloomScreenPercentage` 50 (25 `smooth`, 35,355 `balanced`, 100 `cinematic`). Coût 0,82 ms à la résolution d'audit.

**Brouillard et volumétrie.** Brouillard de hauteur : densité `baseDensity · 2^(−falloff·(y − baseHeight))` (0,002 et 0,02 par défaut), couleur par le ciel, lobe solaire (exposant 4, départ 100 m). Volume de brouillard par niveau : `low` cellules 16 px × 64 tranches, `high` 8 px × 128 (défaut), `ultra` 4 px × 128 avec 16 échantillons ; historique 0,9, distribution des tranches 32, lecture trilinéaire. Brouillard séparé en cibles propres si diffusion écran. Atmosphère calculée par tables (transmittance 256×64) et perspective aérienne (16 tranches par défaut). Nuages tracés par rayons dans un volume de bruit. Rayons de lumière : demi-résolution, 3 passes de flou.

**Finition.** Frange chromatique, teinte, vignette (cosinus puissance quatre), grain 128×128 appliqué avant le dither, dither triangulaire.

## 7. Transparence, eau, végétation, peau

- **Transparents** : dessinés du plus loin au plus près (tri GPU), éclairés avec les listes de la passe opaque ou, par choix du matériau, avec un volume d'éclairage de translucidité autour de la caméra (`translucencyLighting` : `volumetricNonDirectional` défaut en code, `volumetric`, `volume`, `forward`). Cibles séparées de translucidité (lumière ajoutée, transmittance en alpha) et de modulation. Tri par pixel optionnel (`oitSortedPixels`, faux par défaut). Distorsion avant les couches pour les surfaces transmissives.
- **Volume GI de translucidité** : grille fixée à la vue, cellules de 32 px (`translucencyGiGridPixelSize`), 4 tranches par doublement de profondeur, fin à 80 m, 3 cônes par côté, intensité maximale 20, reprise du cache de radiance. Sans sondes écran, une surface translucide lit l'irradiance du ciel seule.
- **Eau à couche unique** : copie de la scène sans l'eau, profondeur d'eau, ombrage sur la copie, réfraction, volume intégré analytiquement (diffusion du soleil, absorption), reflet de la face avant tracée sur 50 cm d'eau au-dessus de la scène.
- **Peau** : diffusion sous la peau en deux méthodes (échantillonnée à cinq niveaux de mip, ou séparable), demi-résolution aux niveaux bas, six mips.
- **Cheveux** : brins rastérisés en compute avec visibilité, éclairage, composition, ombre sur les surfaces ; voxels d'occlusion du ciel. [détail non lu]
- **Végétation** : feuilles à deux faces (dos éclairé par les sondes ou par l'irradiance du ciel), force d'occlusion `screenProbeOcclusionFoliageStrength` 0,7, seuils de rugosité plus bas pour le feuillage (0,2/0,4 à `high`), découpe par masque dans les ombres et les rayons.

## 8. Réglages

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

La partie la plus utile : chaque ligne donne le symptôme, la cause trouvée, la correction retenue et, quand elle est connue, ce qui a été essayé puis abandonné. Sources : journal d'orchestration (septembre), messages de commits (octobre et novembre, numéros d'issue), tests GPU nommés, audit de performance.

| # | Symptôme | Cause | Correction retenue | Abandonné ou limite |
|---|---|---|---|---|
| D-1 | 1 et 2 pixels d'écart d'une version à l'autre, A/A à 0 | même calcul recompilé parmi cinq liaisons de plus ne contracte pas ses produits au même endroit | deux programmes séparés ; celui de la scène écrite est le texte d'avant au caractère près | un seul programme |
| D-2 | aucune ombre visible | biais constant en profondeur normalisée (0,0015) : deux points à 3 m ne diffèrent que de 0,0011 | biais en mètres (2 cm + 8 cm par unité de pente, plafond 50 cm), proche plan `max(5 cm, portée/200)`, décalage d'1,5 texel le long de la normale divisé par le cosinus | |
| D-3 | coutures entre faces d'un cube, acné rasante | échantillons en bord de face | décalage normal, bord lu pour un texel hors carte | coutures faibles subsistent sur sol très éclairé |
| D-4 | bandes dans les ombres | échantillonnage régulier | stratifié déterministe, puis filtre doux 4×4 sans rayon (3 nov.) | grain visible avec un seul rayon par pixel et débruitage |
| D-5 | dents le long d'un soleil rasant, points de bruit | marches de texel étirées par la lumière ; un rayon jitteré + débruitage | filtre doux par défaut ; premier niveau de clipmap à 16 cm (la valeur reprise de la référence, 1,28 m, marchait en escalier sur une pièce millimétrique) | |
| D-6 | cascade qui glisse redessinée en entier | pas d'adressage en anneau de l'atlas | budget en millisecondes pour étaler ; remplacé ensuite par les clipmaps virtuels avec cache de pages | |
| D-7 | ombre qui change avec la distance de la caméra, arcs de cercle sur un modèle seul | cause inconnue ; aucun réglage ne change rien (constat de l'éditeur) | test de diagnostic `crate-self-shadow.gpu.ts` (tolérance : deux pixels du bord) | **ouvert** |
| D-8 | 78 à 87 ms de GPU pour le rebond sur une scène de 10 M triangles | traversée du BVH binaire bornée à 512 nœuds ; cinq traversées par rayon (les lumières rejouées à chaque impact) | BVH à 4 enfants, boîtes quantifiées sur 8 bits arrondies vers l'extérieur ; radiance par triangle mise en cache ; sondes éparses ; un groupe de travail par sonde et un fil par rayon : 78 → 2,3 ms, puis 1,0 ms avec budget en durée | budget de 0,8 ms jamais atteint ; « rebond coupé par défaut » faute de mesure au calme |
| D-9 | le proxy d'une scène ne descend pas sous 1,4 M triangles | niveau racine du DAG déjà de 1,4 M | simplification propre au proxy par grille de pas `c` (4 m) : 94 648 triangles, 4,3 Mo | |
| D-10 | écart à l'oracle (cible 10 %) : 15,4 %, puis 12,6 %, puis 18,6 % avec les cascades (barre deux fois plus stricte) | harmoniques d'ordre 1, interpolation entre huit sondes espacées de 2 m, cache constant sur 50 cm | ordre 2 (44 flottants par sonde) | sondes plus serrées : pire (16,9 % à 1 m) |
| D-11 | convergence lente après déplacement d'une lampe (533 ms à 3 images par balayage) | balayage du cache trop lent | maille de 50 cm : 117 ms ; amortissement plancher 0,2, seuil de résidu 0,05 | 250 ms non tenu sur la pièce (367 ms) : la clôture de série `settledSweeps` 16 fixe un plancher de 267 ms |
| D-12 | fuites de lumière à travers les murs | sondes enterrées, interpolation trilinéaire seule | pondération par les six distances moyennes mesurées par sonde, sonde enterrée déclarée inutilisable (critère de distance, jamais le sens d'enroulement des triangles) | |
| D-13 | rayon de sonde épuisé qui éclaire ou assombrit | borne de traversée atteinte | règle unique : poids zéro, « jamais une fuite ni un assombrissement » ; pile pleine épuise le rayon | |
| D-14 | indirect de l'oracle exactement nul sur une scène de ville (36 864 canaux) | cause non trouvée (rayons d'ombre, portée ou palette d'albédo) | verdict « indéterminé », jamais « conforme » | lot dédié non fait |
| D-15 | l'indirect invisible | lampes génériques trop faibles, sous le quantum de huit bits | scène d'intérieur pour mesurer | |
| D-16 | `WEBGPU_LOST` | remplaçant de buffer vide de 64 octets contre 176 depuis les cascades | une seule source de vérité de la taille | |
| D-17 | huit buffers de stockage par étage | proxy en trois colonnes | un seul buffer concaténé | |
| D-18 | surfaces éclairées sans source | ambiance hémisphérique et soleil en dur dans le nuanceur | suppression ; vue `unlit` ; chaque lumière déclarée | comparaison avant/après impossible (177 971 à 921 599 px d'écart attendus) |
| D-19 | arcs de ciel dans le reflet d'un sol dans une sphère miroir | le plus lointain de la pyramide réduit au centre des pixels, alors qu'un pixel est un plan qui descend d'une demi-pente à son bord | le plus lointain tient le coin lointain du plan (`z − (|sx|+|sy|)/2`) | test `sphere-staircase.gpu.ts` |
| D-20 | miroir sous une voiture montrait le ciel | champ global (voxel de 36 cm) plus épais que l'espace sous la caisse | rayon par les champs des maillages dans 1,8 m et tant que le rayon reste à quatre demi-voxels du champ | |
| D-21 | grain sur route mouillée, taches mobiles | cône plancher dans la marche d'écran, tirage à pile ou face entre rayon et champ | marche exacte sans plancher, mélange par rugosité sans bruit, un rayon par texel réfléchissant | |
| D-22 | anneau où la rugosité du sol franchit le seuil miroir | deux chemins distincts | un chemin pour tous les lobes : le miroir est la limite à écart nul ; fondu sur une bande de largeur du lobe | |
| D-23 | traînée sombre derrière le reflet d'une roue | historique de surface suivant la route, pas la voiture | l'historique dit s'il a reflété du mobile (signe du compteur) ; lecture à la place où l'image du reflet se trouvait | |
| D-24 | reflet d'un mur de verre scintillant au repos | tirage différent à chaque tour de bruit (8 tours) | historique « posé » qui gagne des images par tour jusqu'à 96 ; écrêtage proportionnel au bruit propre | tentative abandonnée : loi plus longue au mouvement, car un noyau net garde 32 % de bruit en plus |
| D-25 | lumière perdue sous le jitter du suréchantillonneur (le rebond était plus sombre d'environ un demi-code, #1566 ; le sol noir autour d'une ampoule, #1581) | un impact d'écran posé au bord du pixel que le jitter ramenait une image sur deux dans le pixel d'origine | lecture au pixel d'origine, le changement de jitter retiré (`stillPast`) ; tests à 1 % sur 64 images | |
| D-26 | traînée en escalier après une voiture, trois roues fantômes, taches derrière le véhicule | impacts de la marche du champ écrits comme immobiles | l'impact prend la vitesse du placement qui l'éclaire ; mise à jour rapide ; mémoire courte ; pré-flou sur la surface du pixel ; historique jeune filtré ; compteur d'occlusion coupé selon le déplacement de l'écrêtage | **tentative annulée** : boîte d'occlusion plancher par l'écart historique (bf60d4930b) : traînées de grain 0,3 s après le passage |
| D-27 | scintillement à vue fixe : deux régressions mesurées, 0,513 → 0,597 % et 0,564 → 0,649 % | écrêtages trop agressifs près de mobiles lointains ; un pixel tenu sans fin | maintien 7 images après la mise à jour rapide, jamais pendant ; coupure au pas du mot seulement ; compteur de 127 images au repos | |
| D-28 | face arrière d'une camionnette noire ou tachetée | une sonde derrière un pas (le nid de la roue) pondère la face, les autres sondes ne pèsent rien | test de chemin à 16 points ; terme « derrière » : 2^-9 ; pixel orphelin estimé par les sondes les plus proches ; chemin refusé 0,27 ms | un chemin par pixel dans l'intégration : trop cher |
| D-29 | plus de la moitié des rayons noirs sur une face vue de 67 m | un rayon rasant retrouve sa propre face dans le champ épais | `spMetOwnSurface` | |
| D-30 | sol blanc sous un ciel uniforme : 131, 142, 151 selon la hauteur | la correction de parallaxe n'est équilibrée qu'avec des sondes des deux côtés | sondes du côté de la surface lues « dans le plan » : 130 partout | |
| D-31 | un mur de rue perd le soleil qui vient de côté | sonde derrière le mur « dans le mur », noire | sondes du bon côté ; rayons d'écran loin ; mur à 0,088 (0,061 avant) contre 0,091 pour une référence externe sans caustiques | |
| D-32 | un monde éclairé par du seul émissif ou par le ciel seul ne rebondit rien (le sol à 0,23 sous un panneau d'émission 8, à 72 après) | pas de terme lampe | tout ce qui donne de la lumière arme les sondes | |
| D-33 | débordement des demi-flottants | pré-exposition manquante ou trop grande | clip 32 256 par canal ; ciel capturé à 2^-4 ; historique recalé | |
| D-34 | arrêt GPU de macOS | un command buffer trop long | coupe de l'image en 4 morceaux au plus | |
| D-35 | image fixe jamais calme | historique d'un pixel arrêté à 1/16 d'une image | tirage par pixel et par image du dither d'historique | |
| D-36 | coût du suréchantillonnage constant (5,5 à 6,2 ms) | aucune piste sans perte | laissé tel quel (aucun gain) | huit compromis visuels proposés (sondes moins nombreuses, filtre d'ombre 2×2, bloom à demi-taps…), jamais appliqués |
| D-37 | changement de résolution dynamique : quelques images de grain | l'historique des sondes est à la taille dessinée | redémarrage assumé ; l'historique du suréchantillonneur reprojette | |
| D-38 | boucle d'images bloquée par une capture de ciel | la capture tient le moteur | boucle suspendue pendant la capture | |

**Écarts déclarés par rapport à la référence** (donc des choix de Trillion3D, pas un héritage) : `reflectionSmoothBias` 0,1, `reflectionSampleSceneColor` désactivé, niveaux `balanced` et `fine` en réflexions `high`, aucun rayon d'ombre par défaut avec filtre doux, premier niveau de clipmap à 16 cm, probabilité minimale d'un rayon de sonde 0,005, cartes éclairées par le soleil via le champ global, ordre de fusion des niveaux de cascade par bruit bleu.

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

| Technique | Dû au web (WebGPU) | Se transpose tel quel | Ce qu'un moteur natif peut faire de mieux |
|---|---|---|---|
| Rayons logiciels (champ global + arbre de triangles) | pas de rayons matériels : la marche est un compute et un arbre parcouru en pile (256 pas par clipmap, 512 boîtes max) | oui sur M2 Max : l'API de rayons existe sans accélération dédiée (P10) | rayons matériels sur la famille Apple qui les accélère [à vérifier] ; le champ reste le repli |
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
| Pré-exposition, grille de lumières, ombres de pages, sondes, historiques, jitter, tonalité | | oui, tel quel | |

## 12. Ce que Trillion3D Desktop doit reprendre

Les EX ne donnent pas d'architecture : chaque valeur est celle de Trillion3D, à valider par une mesure.

**renderer.md**

- **EX-1** Trillion3D Desktop doit tenir une image immobile à zéro travail : aucune page d'ombre, aucune passe d'indirect, aucune passe de suréchantillonnage après convergence ; la scène est redessinée tant que l'historique n'est pas plein (16 échantillons à l'affichage), puis tenue.
- **EX-2** Trillion3D Desktop doit écrire toute lumière pré-multipliée par une exposition connue du CPU, couper à 32 256 par canal à l'écriture finale (valeur d'un demi-flottant sans débordement), recaler tout historique par le rapport des pré-expositions, et capturer le ciel à `2^-4`.
- **EX-3** Trillion3D Desktop doit résoudre la matière par classes de matériaux en classant d'abord les pixels dans des bacs (un dispatch par classe), avec les surfaces en trois couches `rgba16float` (base + métal ; normale + rugosité ; émission + occlusion) et un mot de drapeaux `u32`.
- **EX-4** Trillion3D Desktop doit couper une image qui « remplit » (champ global composé en entier, pages d'ombre redessinées de zéro) en au plus quatre buffers de commandes, sans changer l'image.
- **EX-5** Trillion3D Desktop doit prouver chaque changement de lumière par des tests GPU nommés comme ceux de Trillion3D : rebond et reflet identiques sous jitter à 1 % sur 64 images, miroir sans escalier, verre rencontré comme un mur, traînée d'une lampe animée nulle, ombre de contact absente sous une vitre.
- **EX-6** Trillion3D Desktop doit mesurer par un banc « fantômes » : référence par moyenne de `facteur²` images jitterées (Hammersley) sommées en 32 bits avant l'affichage, métrique LDR-FLIP, masque de désocclusion calculé depuis les profondeurs de la référence, fenêtre de 8 images, scintillement de vue fixe par différence seconde (> 3, 10, 25 niveaux), plancher A/A, seuils qui ne font que baisser (marge 5 % + 0,002).

**eclairage.md**

- **EX-7** Trillion3D Desktop doit n'éclairer que par des lumières déclarées (aucune ambiance fixe) et offrir une vue `unlit` de diagnostic.
- **EX-8** Trillion3D Desktop doit gérer soleil, point, spot, rectangle, tube et sphère avec les unités candela, lumen, nit, EV et « sans unité » (5 000 = 8 cd), carré inverse + 1 cm², fenêtre à la portée, cône par carré de rampe, disque solaire de 0,5357°.
- **EX-9** Trillion3D Desktop doit découper les lumières par une grille de cellules de 64 px et 32 tranches logarithmiques (4,05 par doublement), au plus 64 lumières par cellule avant un parcours complet, et classer les tuiles 8×8 en trois classes (`simple`, `single`, `complex`) avec des programmes taillés par classe.
- **EX-10** Trillion3D Desktop doit calculer la distribution GGX avec le sinus par produit vectoriel, le Fresnel sans `pow`, un diffus rugueux conservatif d'énergie (part 0,4) et des tables de compensation d'énergie.
- **EX-11** Trillion3D Desktop doit calculer par lumière une ombre de surface, une ombre de transmission et un terme de contact.
- **EX-12** Trillion3D Desktop doit tracer l'ombre de contact en 8 pas jitterés, épaisseur relative 0,005, 8 lumières au plus par pixel.
- **EX-13** Trillion3D Desktop doit éclairer les translucides par un volume autour de la caméra (4 modes) et par une boucle directe, avec un terme de lumière commun aux deux, et tracer l'eau à couche unique avec la copie de scène.
- **EX-14** Trillion3D Desktop doit appliquer le brouillard de hauteur (loi `2^(−falloff·(y − h))`, 0,002 et 0,02), un volume de brouillard de cellules 8 px × 128 tranches avec historique 0,9, et un atmosphère par tables.

**ombres-virtuelles.md**

- **EX-15** Trillion3D Desktop doit marquer les pages depuis la profondeur (pas 2×2), n'allouer et ne dessiner que les pages marquées, dans un pool fixe de pages de 128×128 en deux couches (statique, dynamique) ; défaut 4 096 pages ; refuser jamais, relever un biais global à 85 % de remplissage.
- **EX-16** Trillion3D Desktop doit invalider par boîtes de casseurs (diff des boîtes monde et de la mobilité) et rendre statique une page immobile depuis 100 images ; les lumières locales sans mouvement ne redessinent rien.
- **EX-17** Trillion3D Desktop doit donner au soleil des clipmaps (niveaux 3 à 22, texel du premier niveau 16 cm), un clipmap de première personne séparé, et au plan classique en repli 4 cascades sur 400 m.
- **EX-18** Trillion3D Desktop doit ne donner une carte à une lumière locale qu'après les quatre portes (résolution en pixels × 1,27324 ou 2,54648 ; entier au-dessus de 64, éteinte sous 32 ; exposant 0,25) et dessiner une fois les lumières « lointaines ».
- **EX-19** Trillion3D Desktop doit filtrer sans rayon par défaut avec un filtre doux de 4×4 texels (plan du récepteur reporté, relevé de la moitié de la montée), une pénombre du soleil recherchée à l'écran, et des rayons jitterés optionnels avec débruitage.
- **EX-20** Trillion3D Desktop doit exprimer les biais en mètres ou en texels (jamais en profondeur normalisée), avec un demi-texel le long de la normale.
- **EX-21** Trillion3D Desktop doit mesurer l'ombre en millisecondes pour borner le coût de redessin (budget), et la rendre indépendante de la distance de la caméra à la précision d'un bord de 2 pixels (cas `crate-self-shadow`).

**illumination-globale.md**

- **EX-22** Trillion3D Desktop doit assembler champ de distance par maillage (briques 8³, ±4 voxels, 3 mips), champ global à 4 clipmaps de 128 voxels (1er : 2 500 cm, doublant, 2 mis à jour par image), cache de surface 4096² en pages de 128, sondes monde en cascades 4 × 48³ (25 m, 1,04 m), sondes écran (tuile 16 px, 8 adaptatives, octaèdre 8×8, harmoniques d'ordre 3) avec le niveau `ultra` par défaut.
- **EX-23** Trillion3D Desktop doit mettre à jour le cache de surface sous budget (direct : atlas/32 texels par image ; radiosité : atlas/64 ; 8 lumières par tuile ; 16 rayons par sonde de radiosité tous les 4 texels, biais 10 cm ; 300 captures par image ; page non lue 256 images), avec une demande de pages plus fines par retour GPU d'un pixel par tuile de 16.
- **EX-24** Trillion3D Desktop doit n'allouer une sonde monde que là où l'image lit (pool 16 384, budget 100 à 350 sondes par image, rendue après 8 images sans lecture) et refaire tout d'un coup quand la couleur du soleil ou du ciel change de plus de 4×.
- **EX-25** Trillion3D Desktop doit accumuler les sondes écran dans un historique à quatre mots par pixel (10 images, compteur long à 127 images au repos), avec un filtre spatial en 3 passes pondéré par profondeur et angle.
- **EX-26** Trillion3D Desktop doit réagir au mouvement : impacts qui prennent la vitesse du placement qui les éclaire, mise à jour rapide, maintien de 7 images, pré-flou sur la surface du pixel, filtre d'historique jeune, mémoire courte de luminance (3 bruits sur deux images, 6 sur une), rejet par la normale.
- **EX-27** Trillion3D Desktop doit n'utiliser que les sondes du côté de la surface, rejeter un rayon qui retrouve sa propre surface dans le fondu, estimer un pixel orphelin par les sondes voisines, ne jamais rendre noir un impact sans carte, et traiter un rayon épuisé à poids zéro.
- **EX-28** Trillion3D Desktop doit armer les sondes pour toute lumière, tout ciel et toute surface émissive.
- **EX-29** Trillion3D Desktop doit retirer le changement de jitter de toute lecture d'historique et d'impact d'écran.
- **EX-30** Trillion3D Desktop doit enchaîner les reflets dans l'ordre : écran (50 pas, épaisseur 4 pixels), champs par maillage (1,8 m), champ global (2 000 m, page de carte la plus fine), triangles pour miroirs (rugosité ≤ 0,1, 512 boîtes), écran lointain, cache de radiance (rugosité 0,2 à 0,35), environnement.
- **EX-31** Trillion3D Desktop doit traiter les reflets par un seul chemin pour tous les lobes (miroir = limite à écart nul), avec `reflectionMaxRoughnessToTrace` 0,4, fondu 0,1 et biais de lissage 0,1.
- **EX-32** Trillion3D Desktop doit débruiter les reflets avec 12 images d'historique, l'extension à 96 images pour un miroir au repos (8 tours de bruit), l'écrêtage de voisinage (échelle 1) et un filtre bilatéral réservé aux pixels jeunes ou bruyants.
- **EX-33** Trillion3D Desktop doit tracer la face avant des transparents et supporter captures de réflexion, cube ambiant et ciel capturé en temps réel (neuf harmoniques, 2 faces par image).
- **EX-34** Trillion3D Desktop doit rendre l'occlusion à courte portée avec la normale cassée (`ultra` et au-delà), et l'AO classique seulement quand le rebond est coupé.

**upscaling.md**

- **EX-35** Trillion3D Desktop doit fournir le suréchantillonneur à cinq niveaux (`low` à `max`) aux réglages cités en 6, historique 16 échantillons à l'affichage, 4 en mouvement, résurrection 2 images toutes les 31, remise à zéro sur coupure (100 m ou 75°).
- **EX-36** Trillion3D Desktop doit offrir les modes 1, 1/1,5, 1/1,7, 1/2, 1/3, une échelle dynamique sur budget de frame (marge 10 %), un plancher de 30 images par seconde et une baisse par seizièmes avec retour après 4 s.
- **EX-37** Trillion3D Desktop doit mesurer l'exposition par histogramme de 64 cases (10 % à 90 %, montée 3, descente 1, transition 1,5, plage −10 à +20), sur demi-image, avec courbe de compensation de 64 échantillons, exposition locale et mode manuel physique.
- **EX-38** Trillion3D Desktop doit appliquer la même finition : tonalité filmique cuite en table, bloom en six flous (intensité 0,675), vignette, grain, dither sur indice d'image.

**Questions pour les designs**

- **Q-1** (tous) Les noms hérités (cache de surface, cache de radiance, sondes écran, cartes d'ombre virtuelles) viennent d'un moteur tiers. AGENTS.md interdit tout nom d'Unreal. Le mainteneur autorise les noms de Trillion3D ; garde-t-on ceux dont l'origine est la référence ?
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
- **Q-12** (illumination-globale) Les valeurs à `ultra` sont-elles retenues comme niveau « max » de Trillion3D Desktop ou seulement comme point de départ ?
- **Q-13** (renderer) Ordre de livraison : Trillion3D a mesuré écran, puis champ de distance et cache, puis sondes (étapes L0 à L6 de sa stratégie). Doit-on suivre cet ordre ou partir de l'assemblage final ?

## 13. Limites de l'étude

- [à vérifier] non lus : shaders détaillés des sondes écran, du cache de radiance, de la marche de champ et de la reconstruction des reflets ; résolutions exactes des passes 12 à 14 ; cheveux, nuages, atmosphère, particules ; valeurs des seuils du banc fantôme ; corps de la plupart des 17 772 commits ; historique du dépôt de l'éditeur (417 commits) hors audits ; `bench/dawn/runs` (scénarios, pas de résultats).
- L'historique n'a que deux mois (12 septembre au 16 novembre 2026) ; le premier état du rebond (proxy) a disparu du code et n'est connu que par le journal.
- Le journal d'orchestration (`orchestration/JOURNAL.md`, 6 302 lignes) a été lu par sondage de sections ; ceux des chiffres du rebond qui viennent de machine non calme (charge 21 à 68) ne sont pas des mesures de performance.
- Les noms de la filiation (« référence ») ne sont pas résolus ici : cette fiche ne cite aucun nom interne du moteur tiers.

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
