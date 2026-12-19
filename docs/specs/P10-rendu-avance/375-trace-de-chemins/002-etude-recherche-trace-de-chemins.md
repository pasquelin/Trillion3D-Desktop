# Étude de recherche — Tracé de chemins : état de l'art au 2026-12-19

| | |
|---|---|
| **Chantier** | P10 |
| **Date** | 2026-12-19 (DEC-070, DEC-149, DEC-313) |
| **Spec servie** | `003-trace-de-chemins-sommaire-et-validation.md` (ce dossier) |
| **Méthode** | recherche sur internet le 2026-12-19 ; chaque source est citée ; ce qui n'a pas été lu en entier porte `[à vérifier]` |

Cette étude dit, technique par technique, ce que fait le meilleur connu à cette date. Elle dit aussi ce
que la spec en retient, la licence et les brevets connus. Elle ne conçoit rien. Liste blanche des
licences : celle de `deny.toml` (MIT, Apache-2.0, BSD-2, BSD-3, ISC, Zlib, BSL-1.0, CC0-1.0, Unicode-3.0).

## 1. Les rayons sur la carte, par plateforme

| Plateforme | État au 2026-12-19 | Source | Ce que la spec en retient |
|---|---|---|---|
| Direct3D 12 | DXR 1.2 annoncé à la GDC 2025 : tri des rayons par la carte (SER) et cartes d'opacité (OMM). Le tri fait partie du modèle de shaders 6.9 ; tout pilote l'accepte, toute carte ne l'accélère pas. Gains cités : jusqu'à 2× pour le tri, 2,3× pour les cartes d'opacité, dans des jeux tracés | https://devblogs.microsoft.com/directx/announcing-directx-raytracing-1-2-pix-neural-rendering-and-more-at-gdc-2025/ ; https://devblogs.microsoft.com/directx/shader-execution-reordering/ (2026-02-26) ; https://devblogs.microsoft.com/directx/d3d12-opacity-micromaps/ | tri par la carte là où il existe ; cartes d'opacité pour le feuillage découpé |
| Vulkan | extension de tri croisée `VK_EXT_ray_tracing_invocation_reorder`, ratifiée, révision 1 du 2025-11-12, tirée de celle de NVIDIA ; requêtes de rayons dans tout shader | https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_ray_tracing_invocation_reorder.html | même chemin que Direct3D 12 |
| Metal | Metal 4 (WWDC 2025) : rayons dans les noyaux de calcul, débruiteur-agrandisseur de MetalFX ; Metal 4 tourne sur M1 et A14 et plus récents. Unités de rayons matérielles depuis M3 ; **la M2 Max de mesure n'en a pas** : l'interface de rayons y tourne en calcul | https://developer.apple.com/videos/play/wwdc2025/211/ ; https://developer.apple.com/videos/play/wwdc2026/359/ | requêtes de rayons de Metal partout ; temps de M2 publié comme « sans unité de rayons » |
| WebGPU | aucune interface de rayons à la date `[à vérifier]` | — | traversée en calcul pour l'export web |

**Géométrie à grain de grappe.** NVIDIA a publié en 2025 des structures d'accélération par grappes
(« Mega Geometry », extension `VK_NV_cluster_acceleration_structure`) pour tracer la géométrie
virtualisée à son détail réel `[à vérifier : page de l'extension non lue en entier]`. AMD a publié un format
de géométrie dense (DGF, HPG 2024, kit MIT) `[à vérifier]`. Retenu : la spec demande à `021` et `022` que la
scène de rayons voie le même détail que la vue (EX-3) ; ces extensions sont un chemin possible, pas une
dépendance.

## 2. Organisation du traceur sur la carte

| Technique | Source | Gain | Retenu ? |
|---|---|---|---|
| Traceur « en front d'onde » : une étape par noyau (génération, traversée, matière, ombre), files de chemins vivants | Laine, Karras, Aila, « Megakernels Considered Harmful », HPG 2013 | occupation de la carte, matières triées, aucune permutation géante | oui : chemin principal |
| Grand noyau unique avec tri par la carte | DXR 1.2, Vulkan EXT (§1) | moins de trafic mémoire là où le tri existe | oui, en second chemin choisi par la table des chemins |
| Arbre de boîtes large et compressé pour la traversée en calcul | Ylitie, Karras, Laine, « Efficient Incoherent Ray Traversal on GPUs Through Compressed Wide BVHs », HPG 2017 | 1,5 à 2× sur une traversée binaire `[à vérifier : chiffre]` | oui pour le repli en calcul ; **brevets NVIDIA possibles, lecture due avant le code** |
| Cônes de rayons pour choisir le niveau de texture | Akenine-Möller et coll., « Improved Shader and Texture Level of Detail Using Ray Cones », JCGT 10(1), 2021 | textures nettes sans aliasing, peu de mémoire | oui |

## 3. Échantillonnage

| Technique | Source | Gain | Retenu ? |
|---|---|---|---|
| Sobol brouillée d'Owen par hachage | Burley, « Practical Hash-based Owen Scrambling », JCGT 9(4), 2020 | convergence meilleure qu'aléatoire ; suite progressive | oui ; pure fonction de la clé d'échantillon de `367` |
| Erreur répartie en bruit bleu sur l'écran | Heitz, Belcour, « Distributing Monte Carlo Errors as a Blue Noise in Screen Space », EGSR 2019 ; Ahmed, Wonka, « Screen-Space Blue-Noise Diffusion of Monte Carlo Sampling Error via Hierarchical Ordering of Pixels », SIGGRAPH Asia 2020 | bruit moins visible à peu d'échantillons ; le débruiteur en tire profit | oui (ordre hiérarchique des pixels) |
| Arbre de lumières à découpe adaptative | Conty Estevez, Kulla, « Importance Sampling of Many Lights with Adaptive Tree Splitting », PACMCGIT 1(2), 2018, https://fpsunflower.github.io/ckulla/data/many-lights-hpg2018.pdf | milliers de lumières sans bruit croissant | oui ; aucun brevet trouvé le 2026-12-19, **lecture due avant le code** |
| Échantillonnage du ciel par importance hiérarchique | Clarberg et coll., « Wavelet Importance Sampling », SIGGRAPH 2005 ; carte d'importance en pyramide | ciel à soleil net sans lucioles | oui |
| Compensation de la pondération lumière-matière | Karlík, Šik, Vévoda, Skřivan, Křivánek, « MIS Compensation », SIGGRAPH Asia 2019 | moins de bruit sur un ciel contrasté | oui |
| Échantillonnage adaptatif par erreur estimée | Dammertz et coll., « A Hierarchical Automatic Stopping Condition for Monte Carlo Global Illumination », WSCG 2010 ; Rousselle, Knaus, Zwicker, « Adaptive Rendering with Non-Local Means Filtering », SIGGRAPH Asia 2012 (deux demi-tampons) | moins d'échantillons pour la même erreur | oui ; actif par défaut en film |
| Réservoirs (ReSTIR DI, GI, PT) | Lin et coll., « Generalized Resampled Importance Sampling », SIGGRAPH 2022 | très fort à peu d'échantillons | **non : DEC-149, brevets accordés** |
| Cache de radiance neuronal | Müller et coll., 2021 | moins de rebonds | **non : DEC-149** |

## 4. Guidage des chemins

| Technique | Source | Gain | Retenu ? |
|---|---|---|---|
| Guidage par voxels englobants, temps réel | Lu, Chang, Hedstrom, Li, « Real-Time Path Guiding Using Bounding Voxel Sampling », ACM TOG 43(4), 2024 ; https://history.siggraph.org/?p=164323 | erreur perçue plus basse que les autres guidages temps réel à temps égal | oui, en option, éteint jusqu'au banc |
| Guidage en front d'onde sans allocation dynamique | Yalçıner, « Path Guiding for Wavefront Path Tracing », arXiv 2405.06997, 2024 | adapté à la carte, mémoire bornée | oui, comme forme de la structure |
| Arbres spatio-directionnels | Müller, Gross, Novák, « Practical Path Guiding », EGSR 2017 | intérieurs éclairés par une fente | notion |
| Bibliothèque ouverte d'Intel (OpenPGL, Apache-2.0) | https://github.com/RenderKit/openpgl `[à vérifier : version]` | qualité de production | **non** : processeur seulement, C++ |

## 5. Volumes, sous la surface, spectre, lucioles

| Technique | Source | Retenu ? |
|---|---|---|
| Suivi par collisions nulles et grilles de majorants | Novák et coll., « Monte Carlo Methods for Volumetric Light Transport Simulation », Eurographics STAR 2018 ; Miller, Georgiev, Jarosz, « A Null-Scattering Path Integral Formulation of Light Transport », SIGGRAPH 2019 | oui ; brevets Disney possibles sur le suivi spectral et par décomposition : **lecture due** |
| Marche aléatoire sous la surface | Chiang, Kutz, Burley, « Practical and Controllable Subsurface Scattering for Production Path Tracing », SIGGRAPH Talks 2016 | oui ; **lecture des brevets due** |
| Longueur d'onde « héros » | Wilkie et coll., « Hero Wavelength Spectral Sampling », EGSR 2014 | oui, en option (mode spectral) |
| Passage de RVB au spectre | Jakob, Hanika, « A Low-Dimensional Function Space for Efficient Spectral Upsampling », Eurographics 2019 | oui ; table calculée par nous |
| Repondération des lucioles, consistante | Zirr, Hanika, Dachsbacher, « Re-weighting Firefly Samples for Improved Finite-Sample Monte Carlo Estimates », CGF 2018 | oui, en option du film, dite « biaisée à nombre fini » |

## 6. Débruitage

### 6.1 Ce qui existe

| Débruiteur | État au 2026-12-19 | Licence | Source |
|---|---|---|---|
| Open Image Denoise (Intel) | 2.5.1 du 2026-08-18 ; 2.5.0 du 2026-06-02 ; GPU Intel, NVIDIA, AMD, Apple ; spatial seulement | Apache-2.0 (code et poids) | https://api.github.com/repos/RenderKit/oidn/releases (lu le 2026-12-19) |
| Open Image Denoise 3 | annoncé avec débruitage **temporel** ; d'abord prévu fin 2025, repoussé au second semestre 2026 ; **non publié** au 2026-12-19 | Apache-2.0 attendue `[à vérifier]` | https://www.cgchannel.com/2026/01/open-image-denoise-3-will-support-temporal-denoising/ |
| MetalFX, débruiteur-agrandisseur | Metal 4 ; neuronal, intégré au système Apple | interface du système | WWDC 2025 session 211 ; WWDC 2026 session 359 |
| AMD FSR Ray Regeneration | 1.2.1 dans le kit 2.4.0 ; RX 9000 et Direct3D 12 seulement ; partie neuronale livrée en bibliothèque à part | kit MIT ; licence de la bibliothèque `[à vérifier]` | https://gpuopen.com/manuals/fsr_sdk/techniques/denoising/ |
| Débruiteurs de NVIDIA (OptiX, reconstruction de rayons) | fermés | licence fermée | **écartés (DEC-149)** |

### 6.2 Brevets connus sur le débruitage

| Brevet | Titulaire | Ce qu'il couvre (résumé de la page publique) | Conséquence |
|---|---|---|---|
| US 10,096,088 « Robust regression method for image-space denoising », actif | Disney | régression du premier ordre par voisinage, moyennée sur les voisinages qui se recouvrent | **la méthode du débruiteur temporel d'Unreal ne se fait pas** |
| US 11,532,073 et US 12,169,914 « Temporal techniques of denoising Monte Carlo renderings using neural networks » | Disney, Pixar | débruitage neuronal sur plusieurs images | **aucun réseau temporel de cette forme** |
| US 10,699,382 ; US 10,672,109 | Disney | réseau à module spatial et module temporel ; architecture multi-échelle qui combine les images voisines | idem |
| US 10,475,165 « Kernel-predicting convolutional neural networks for denoising » | ETH Zurich, Disney | réseau qui prédit des noyaux de filtre | aucun réseau à noyaux prédits |

Sources : https://patents.google.com/patent/US10096088 ; https://patents.google.com/patent/US11532073 ;
https://patents.google.com/patent/US10699382 ; https://patents.google.com/patent/US10475165. Ce résumé
n'est pas un avis juridique. L'état légal exact n'a pas été vérifié `[à vérifier]`.

### 6.3 Méthodes libres de la forme brevetée

| Méthode | Source | Retenu ? |
|---|---|---|
| Réseau en U à prédiction directe de la couleur (forme d'Open Image Denoise), avec albédo et normale | publication d'Intel ; poids Apache-2.0 | oui, débruiteur spatial (choix en Q-1) |
| Moyennes non locales sur deux demi-tampons, variance estimée par leur écart | Rousselle, Knaus, Zwicker, SIGGRAPH Asia 2012 ; Buades, Coll, Morel, CVPR 2005 | oui : base du débruiteur temporel à nous, en espace-temps |
| Filtre guidé par la variance, en espace et en temps (SVGF) | Schied et coll., HPG 2017 | notion pour l'aperçu interactif ; **brevets NVIDIA possibles, lecture due** |
| Combinaison résiduelle profonde pour l'animation | Zhou, Hughes, Hachisuka, https://cs.uwaterloo.ca/~thachisu/drc.pdf `[à vérifier : lieu et date]` | notion, à mesurer |

**Atout du film.** En film, les images suivantes existent déjà. Un filtre temporel peut regarder avant et
après, de façon symétrique. Le moteur connaît aussi le mouvement exact de chaque surface vue (`014`,
passe de vitesse). Unreal estime ce mouvement par l'image (`001` CL-11).

## 7. Mesure d'écart

| Mesure | Source | Licence | Retenu ? |
|---|---|---|---|
| FLIP | Andersson et coll., « FLIP: A Difference Evaluator for Alternating Images », HPG 2020 | BSD-3 | oui, déjà écrit en Rust par nous (`t3dd_test_scenes`, module `measure`, T-RND-28) |
| HDR-FLIP | Andersson et coll., « Visualizing Errors in Rendered High Dynamic Range Images », Eurographics 2021 | BSD-3 | oui : mesure de C-11 (`024` §3.70) |
| Erreur relative quadratique (relMSE) | usage courant des articles de rendu | — | oui, pour les courbes de convergence |
| ColorVideoVDP (Mantiuk et coll., 2024) | — | licence `[à vérifier]` | non retenu ici ; la stabilité vient du module `measure` |

**Juger le bruit de la référence.** L'écart entre deux demi-images indépendantes (échantillons pairs et
impairs) estime le bruit restant (Rousselle 2012). La spec en tire une règle : un écart entre le temps réel
et la référence ne se publie que si le bruit de la référence est bien plus petit que cet écart.

## 8. Ce que d'autres moteurs font, en résumé

| Moteur | Ce qu'il fait de remarquable | Source |
|---|---|---|
| Blender Cycles | arbre de lumières (2023), guidage par OpenPGL, échantillonnage adaptatif, groupes de lumières en passes | https://docs.blender.org `[à vérifier : pages]` |
| Unreal | `001` | lecture du source 5.8 |
| Trillion3D (moteur web du mainteneur) | traceur et débruiteurs calqués sur Unreal : mêmes défauts (2 048 échantillons, 32 rebonds, compactage jusqu'au rebond 6, tuile 2 048, seuil adaptatif 0,001) ; matière d'un impact lue dans l'image éclairée ou dans un atlas | `Trillion3D-Motor/docs/sdk/path-tracer-and-its-denoiser.md` (lu le 2026-12-19) |

Pour Trillion3D, ces valeurs viennent de l'app de référence : elles ne se reprennent pas (DEC-071). La
leçon utile : une matière lue dans l'image éclairée n'est pas une référence. Le traceur du moteur évalue
la vraie matière à chaque impact.

## 9. Ce qui n'a pas pu être vérifié

- Le chiffre de gain des arbres larges compressés et leurs brevets.
- Le niveau de détail exact de la géométrie virtualisée dans la scène de rayons d'Unreal.
- La licence de la bibliothèque neuronale d'AMD et de ColorVideoVDP.
- La date réelle de sortie d'Open Image Denoise 3, après le 2026-12-19.
- L'existence d'une interface de rayons dans WebGPU.
