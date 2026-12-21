# Étude de l'image temporelle : anti-crénelage, agrandissement, génération d'images, effets de fin d'image (état de l'art au 18 novembre 2026) — partie 3/3
Index : [etude-image-temporelle.md](002-etudes-etude-image-temporelle.md)

## 8. Les dix recommandations

**R1. Deux étages d'agrandissement à nous, sur tous les matériels** (P3 puis P3). Étage 1 analytique
partout ; étage 2 réseau de poids (S, M, L) quantifié INT8, mêmes poids sur tous les chemins. Les
fabricants sont des options (DEC-146). *Pourquoi* : seule façon d'être « le meilleur partout » sans
dépendre d'un matériel (DEC-148). *Mesure* : bancs B1 à B3.

**R2. Aucun rejet d'historique par moyenne ± écart-type, aucun tampon de vecteurs bas-rés recalés**
(P3). Règle de conception issue de US 10,116,916 et US 12,657,655, avec relecture par un conseil
avant la sortie. *Pourquoi* : éviter un brevet actif jusqu'en 2037 et au-delà (§3). *Mesure* : B4
(la perte de qualité de la boîte min/max contre le réseau).

**R3. Vitesse universelle et masques de première classe** (P3, `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md`).
Vecteurs écrits pour tous les pixels avec delta de profondeur ; masques de réactivité, de
translucidité, d'animation de pixel exposés à tous les agrandisseurs, ignorables par ceux qui ne
les lisent pas. Résout TSR-F1, F5, Q-1 à Q-3. *Mesure* : bande passante en plus, mesurée.

**R4. Un seul contrat d'agrandisseur** (P3, `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md`) : entrées communes (couleur linéaire
pré-exposée, profondeur, vitesse, jitter, exposition, masques, coupure, tailles dynamiques),
identité de l'historique, bornes de fraction publiées, règle explicite de conflit (EX-6, EX-17,
INV-7), adaptateurs en modules pour DLSS, FSR, XeSS, MetalFX. *Pourquoi* : chaque fabricant a ses
propres conventions (profondeur inversée, sens du vecteur, plage du jitter) [S9, S13, S15].

**R5. Le réseau se compile en trois variantes de multiplication, choisies par capacité lue** (P2 pour
les capacités, P3 pour le réseau) : produit scalaire empaqueté, matrices coopératives
(Vulkan, D3D12, Metal). Validées à chaque contrôle sans le matériel (DEC-142 (3)). *Pourquoi* : c'est
le chemin de XeSS et de FSR pour « tout matériel » [S13] et celui des mobiles ARM par émulation [S26].

**R6. Entraînement et données à nous** (P3, lot « réseau »). Données capturées de nos scènes (jitter
de Halton, biais de mip, cible 8×) ; pertes L1 puis perceptuelle ; entraînement conscient de la
quantification ; mesures de qualité par FLIP (BSD-3) [S44] et ColorVideoVDP (MIT) [S45] en plus de
PSNR et LPIPS. *Pourquoi* : la littérature donne la recette [S19, S21]. *Pari* : la qualité sur nos
scènes.

**R7. Génération d'images : module optionnel, compté à part, point d'accroche après le tonage**
(P2/P3, présentation). Interface : couleur, couleur précédente, profondeur, vitesse, interface
séparée, pas de temps ; trois voies d'interface prévues [S15, S30]. D'abord les produits de
fabricants en options ; la nôtre après les bancs et la relecture des brevets (§3.4). Les images
**rendues** et **affichées** sont comptées séparément (R8 de l'étude d'affichage).

**R8. Chaîne finale, ordre et coûts** (P3, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md`) : exposition par histogramme sur copies
réduites ; bloom pyramidal sans seuil avec pondération anti-points-brillants [S37] ; tonage et
étalonnage par table 3D portable avec une base neutre à nous et deux ou trois courbes ; bruit de
lissage après l'agrandisseur ; aucun effet de style (grain, éclats) dans l'historique. Chaque effet
est un module (DEC-101), coût nul éteint, avec son coût publié par palier.

**R9. Résolution dynamique à l'entrée dynamique, avec horodatages** (P3) : tailles d'entrée variables sans
réallouer, bornes publiées, hystérésis, **garde-fou 120** : si le coût dépasse le budget deux images
de suite, la résolution baisse sans remise à zéro de l'historique. Remplace la règle des huit images
(TSR-F3, INV-12) par une règle mesurée.

**R10. Scène immobile à coût quasi nul** (P3, D16, Q-6) : accumuler jusqu'à convergence puis geler
l'historique (jitter figé, passes sautées) ; réveil dès qu'un pixel bouge, qu'une lumière change, ou
que l'exposition dérive. *Pourquoi* : TSR-F2 est le défaut le plus coûteux à l'immobilité, et un moteur « qui
ne recalcule rien quand rien ne change » (règle de code) ne doit pas faire exception ici.

## 9. Changements proposés, spec par spec et chantier par chantier

| Document | Changement (une ligne chacun) |
|----------|-------------------------------|
| `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/001-etude-reference.md` | y ajouter, en observation de l'app de référence, le seuil de nombre d'échantillons de jitter selon la fraction ; ne rien changer d'autre (lecture) ; les questions Q-1 à Q-12 sont reprises par `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` (P3) | écrire R1 à R5, R9, R10 ; table « capacité, chemin, repli » du §6.1 ; règle R2 ; tailles dynamiques ; un état d'échantillonneur par pas de 16 ; une variante de shader par famille ; adaptateurs de fabricants en modules |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (P3) | vitesse universelle, masques, tampon de données de débruitage, indicateur de pré-exposition |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` (P3) | réserve de la place de l'agrandisseur après le rendu, avant le bloom ; vitesse et exposition fournies |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3) | paliers A à D du §6.2 ; une valeur de chaque réglage par palier |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` (P3) | R6 (lot réseau), R8 ; budget de 8,33 ms du §4.12 ; modules profondeur de champ, flou, grain, éclats ; tonage par table 3D |
| `docs/design/presentation-et-latence.md` (P2) | point d'accroche de génération d'images après le tonage ; compteurs « rendues » et « affichées » |
| `docs/regles/03-techniques-de-pointe/00-sommaire.md` | y inscrire R1 à R10 à la verrouillage de l'étude |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/001-chantier-renderer.md`, `P3-image-complete.md` | inscrire cette étude comme entrée obligatoire ; P3 : ajouter profondeur de champ, flou, grain, lentille, réseau |
| `docs/specs/000-suivi/060-risques.md` | ajouter le risque « brevets d'agrandissement et de génération d'images » (§3) |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | commandes : choisir l'agrandisseur, la qualité, lire l'état de l'historique, forcer une coupure ; réglages : paliers, bornes, vitesses d'adaptation |

## 10. Bancs de préparation proposés

Tous sur la machine de mesure du moment (M2 Max) ; ce qui ne s'y exécute pas est « conçu sans être
mesuré » (DEC-148).

| Banc | Mesure | Compare |
|------|--------|---------|
| **B1 qualité d'agrandissement** | FLIP, ColorVideoVDP, PSNR, LPIPS, et mesure de **stabilité** entre images contre une référence 8× | étage 1 ; réseau S, M, L ; MetalFX temporel (option) ; résolution native avec notre anti-crénelage |
| **B2 coût d'agrandissement** | ms par passe à 1080p, 1440p, 4K de sortie, 2× et 3× | idem ; chaque variante de multiplication disponible (Metal) |
| **B3 produit scalaire contre matrices** | ms et énergie du même réseau en produit scalaire INT8 et en primitives Metal | où le gain de la matrice justifie le palier C (à confirmer sur d'autres matériels) |
| **B4 rejet** | qualité et fantômes : boîte min/max, tests de profondeur et de vitesse, jugement du réseau | pas de variante moyenne ± écart-type (brevet) |
| **B5 scène immobile** | ms et énergie : historique figé contre accumulation continue (D16) | seuils de convergence |
| **B6 chaîne finale** | ms par effet à 1440p et 4K : exposition, bloom pyramidal, flou par tuiles, profondeur de champ, grain, tonage par table | budget de 0,8 ms |
| **B7 place de la profondeur de champ** | avant ou après l'agrandisseur : ms et qualité | tranche la contradiction du §4.7 |
| **B8 bloom et points brillants** | stabilité d'une image à l'autre avec et sans la pondération 1/(1+luma) | [S37] |
| **B9 histogramme et pré-exposition** | stabilité et coût de l'exposition par histogramme contre moyenne géométrique ; sauts avec pré-exposition erronée | MetalFX outil de contrôle |
| **B10 génération d'images** | coût et artefacts : MetalFX interpolation avec nos vecteurs ; trois voies d'interface | pas de génération maison avant relecture des brevets |
| **B11 résolution dynamique** | oscillation et dépassements avec horodatages GPU ; garde-fou 120 | règle des huit images |
| **B12 entraînement** | temps et mémoire pour entraîner un réseau S sur une scène de test, sur une carte accessible | décide du matériel d'entraînement (question 4) |

## 11. Questions pour le mainteneur (recommandation en premier)

**Q1. Ordre de construction de l'agrandisseur.** *Recommandation* : **P3 livre l'étage 1 analytique et
le contrat ; le réseau arrive dans P3 comme lot du design `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md`, après les bancs B1 à B3.**
Autres options : (b) réseau dès P3 ; (c) jamais de réseau à nous, seulement les produits de fabricants.

**Q2. Brevets d'agrandissement et de génération d'images.** *Recommandation* : **suivre les deux règles
de conception du §3.5 ; faire relire US 10,116,916, US 12,039,694, US 12,657,655 et la famille de
génération d'images par un conseil en propriété industrielle avant la sortie commerciale.** Autre
option : ne rien faire de plus et accepter le risque.

**Q3. Produits des fabricants.** *Recommandation* : **modules optionnels, éteints par défaut, choisis à
la mesure (DEC-130, DEC-146), diffusés avec leur licence ; DLSS d'abord (la plus grande base),
puis FSR, MetalFX, XeSS.** Autre option : seulement MetalFX et FSR (les deux plus ouverts à
l'intégration).

**Q4. Matériel d'entraînement.** *Recommandation* : **louer du temps de GPU NVIDIA pour entraîner (l'outil
ouvert d'Arm exige une carte CUDA) ; l'ordinateur du mainteneur ne sert qu'aux bancs.** Autres options :
acheter une carte ; entraîner sur l'ordinateur actuel (non vérifié que ce soit assez rapide).

**Q5. Courbe de tonage par défaut.** *Recommandation* : **une base neutre à nous, par table 3D, plus
deux courbes prêtes (dont une adaptée à la crête de l'écran) ; le projet peut charger la sienne.**
Autres options : une seule courbe imposée ; ACES 2.0 par défaut.

**Q6. Effets de caméra par défaut.** *Recommandation* : **flou de mouvement, profondeur de champ, grain et
éclats : modules éteints par défaut, allumables par projet ; seuls exposition, bloom et tonage sont
actifs d'office.** Autre option : flou de mouvement actif par défaut.

**Q7. Génération d'images.** *Recommandation* : **module optionnel, compté à part ; nous n'écrivons pas la
nôtre avant les bancs et la relecture des brevets ; en attendant, MetalFX et ceux de fabricants.**
Autre option : écrire la nôtre en P3.

## 12. Ce qui n'est pas vérifié

- **Quota de recherche épuisé** : une vingtaine de requêtes ont pu être faites ; le reste vient de
  lectures directes. Les points suivants reposent sur **peu de sources ou de la connaissance
  générale** : flou de mouvement (page de McGuire illisible), profondeur de champ récente, grain,
  éclats d'objectif, bruit de lissage (« Banding in Games » illisible), bloom physique, tonage
  perceptuel pour HDR.
- **DLSS 5** : des pages d'aperçu à faible fiabilité le mentionnent ; je n'ai rien lu de sûr.
  **Corrigé le 2026-12-18 :** lu sur la page de NVIDIA (partie 4, §2.4). Ce n'est pas un agrandisseur.
- **Brevets** : les revendications de US 10,116,916, US 12,039,694 et US 12,657,655 ont été lues ; la
  demande mère 16/565,088, US 12,574,521, la famille de génération d'images, US 11,783,455 et les
  demandes de Sony et d'Intel : **non lues**. Validité, licences et durées : **non vérifiées**. Pas un avis juridique.
- **PSSR 2** : les diapositives (PDF) sont illisibles ; tout vient de résumés de presse.
- **Coûts** : aucun coût de MetalFX, XeSS, PSSR sur une machine nommée ; aucun coût de nos réseaux ; aucun
  coût sur Apple Silicon pour quoi que ce soit ici. Les 4 à 5 ms pour DLSS 4.5 sont une conversion de
  taux d'images (inférence).
- **Matériel** : l'absence d'accélérateurs neuronaux sur le M2 Max (déduite des pages, non lue
  explicitement) ; la prise en charge de matrices coopératives par wgpu et Slang (page du journal des
  modifications illisible) ; WebGPU : rien lu.
- **Licences** : NRD, DLSS SDK, Khronos PBR Neutral, AgX, FidelityFX (hors exemples), PyTorch : non lues
  sur les pages consultées.
- **Documentation d'Apple** : les pages du cadre MetalFX sont rendues par script et illisibles ; ce que
  je cite vient des textes des sessions de la WWDC 2022 et 2025 et de la page des nouveautés de Metal.
- **Aucune mesure de notre moteur** n'est donnée.

## 13. Sources

- **S1** Brevet US 10,116,916 B2 (NVIDIA, 30 oct. 2018), texte officiel (dépôt du 7 mars 2017). https://patentimages.storage.googleapis.com/68/ca/5c/d6b0a42ef0bee7/US10116916.pdf
- **S2** Brevet US 12,039,694 B2 (NVIDIA, 16 juil. 2024). https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12039694
- **S3** Brevet US 12,657,655 B2 (NVIDIA, 16 juin 2026). https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12657655
- **S4** Yang, Liu, Salvi, « A Survey of Temporal Antialiasing Techniques », CGF, juil. 2020. https://research.nvidia.com/labs/rtr/publication/yang2020survey/ ; DOI https://doi.org/10.1111/cgf.14018
- **S5** Documentation de l'app de référence, Temporal Super Resolution (comparaison). https://dev.epicgames.com/documentation/en-us/unreal-engine/temporal-super-resolution-in-unreal-engine
- **S6** AMD, FidelityFX FSR 2 (dépôt, tableau de coûts DX12). https://github.com/GPUOpen-Effects/FidelityFX-FSR2
- **S7** Arm, Accuracy Super Resolution. https://github.com/arm/accuracy-super-resolution-generic-library
- **S8** Qualcomm, Snapdragon Game Super Resolution. https://github.com/SnapdragonGameStudios/snapdragon-gsr
- **S9** Apple, WWDC 2022, session 10103 (MetalFX). https://developer.apple.com/videos/play/wwdc2022/10103/
- **S10** NVIDIA, DLSS 4.5 (6 janv. 2026). https://www.nvidia.com/en-us/geforce/news/dlss-4-5-dynamic-multi-frame-gen-6x-2nd-gen-transformer-super-res/
- **S11** Notebookcheck, analyse de DLSS 4.5. https://www.notebookcheck.net/DLSS-4-5-image-quality-and-performance-analysis-2nd-gen-Transformer-brings-improved-visual-fidelity-with-hidden-performance-penalty.1194908.0.html (lue par résumé de recherche)
- **S12** TechSpot, DLSS 4.5 contre 4.0. https://www.techspot.com/article/3080-nvidia-dlss-45-vs-40/ (lue par résumé de recherche)
- **S13** AMD GPUOpen, FSR Upscaling (ex-FSR 4). https://gpuopen.com/fidelityfx-super-resolution-4/ ; SDK 2.3 https://gpuopen.com/learn/amd-fsr-sdk-2-3-blog/ ; dépôt https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK
- **S14** Tom's Hardware, FSR 4 sur BC-250. https://www.tomshardware.com/pc-components/modders-halve-fsr-4-render-times-on-amds-ps5-derived-bc-250-mining-apu-portable-fidelityfx-dll-cuts-1440p-upscaling-time-from-11-51-ms-to-5-92-ms (résumé de recherche)
- **S15** Apple, WWDC 2025, session 211 « Go further with Metal 4 games ». https://developer.apple.com/videos/play/wwdc2025/211/
- **S16** Bevy 0.17 (30 sept. 2025). https://bevy.org/news/bevy-0-17/
- **S17** Crate `dlss_wgpu` 6.0.0. https://docs.rs/dlss_wgpu/latest/dlss_wgpu/
- **S18** Xiao et al., Neural Supersampling for Real-time Rendering, SIGGRAPH 2020. https://research.facebook.com/publications/neural-supersampling-for-real-time-rendering/
- **S19** Mercier et al., Efficient neural supersampling on a novel gaming dataset, ICCV 2023. https://arxiv.org/abs/2308.01483 (texte via https://ar5iv.labs.arxiv.org/html/2308.01483)
- **S20** idem (résumé de la page arXiv).
- **S21** Advances in Real-Time Rendering, SIGGRAPH 2026 (programme). https://advances.realtimerendering.com/s2026/index.html ; diapositives de Daniel Craig (illisibles) https://advances.realtimerendering.com/s2026/content/siggraph2026_advances_dcraig_v1_0_publish.pdf
- **S22** GameGPU, PSSR 2.0. https://en.gamegpu.com/news/igry/sony-predstavila-detalnyj-razbor-vnutrennego-ustrojstva-apskejlera-pssr-2-0 ; Tweaktown (résumé de recherche).
- **S23** Arm, Neural Super Sampling (fiche du modèle). https://huggingface.co/Arm/neural-super-sampling
- **S24** Arm, Neural Graphics Model Gym (Apache-2.0). https://github.com/arm/neural-graphics-model-gym
- **S25** Arm, Neural Frame Rate Upscaling (fiche). https://huggingface.co/Arm/neural-frame-rate-upscaling
- **S26** Arm, couche d'émulation des extensions ML de Vulkan. https://github.com/arm/ai-ml-emulation-layer-for-vulkan
- **S27** Microsoft DirectX, Cooperative Vector (2 juin 2025). https://devblogs.microsoft.com/directx/cooperative-vector/
- **S28** Khronos, VK_KHR_cooperative_matrix. https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_cooperative_matrix.html
- **S29** Apple, nouveautés de Metal (WWDC 2026). https://developer.apple.com/metal/whats-new/
- **S30** AMD GPUOpen, FSR 3. https://gpuopen.com/fidelityfx-super-resolution-3/
- **S31** NVIDIA, DLSS 4 (janv. 2025). https://www.nvidia.com/en-us/geforce/news/dlss4-multi-frame-generation-ai-innovations/
- **S32** Ha, Ahn, Yoon, Motion Vector-Based Frame Generation for Real-Time Rendering, Pacific Graphics 2025. https://sgvr.kaist.ac.kr/?p=4476
- **S33** NVIDIA, NRD v4.18.0. https://github.com/NVIDIA-RTX/NRD
- **S34** Schied et al., SVGF, HPG 2017. https://research.nvidia.com/publication/2017-07_spatiotemporal-variance-guided-filtering-real-time-reconstruction-path-traced
- **S35** Intel, Open Image Denoise 2.5.1 (Apache-2.0). https://github.com/RenderKit/oidn
- **S36** AMD, SDK 2.4.0 « Redstone » (liste des composants). https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK
- **S37** Jimenez, Next Generation Post Processing in Call of Duty: Advanced Warfare, SIGGRAPH 2014. https://www.iryoku.com/next-generation-post-processing-in-call-of-duty-advanced-warfare
- **S38** GPU Gems 3, chapitre 28 (2007, dépassé). https://developer.nvidia.com/gpugems/gpugems3/part-iv-image-effects/chapter-28-practical-post-process-depth-field
- **S39** Opsenica, exposition par histogramme. https://bruop.github.io/exposure/
- **S40** Khronos PBR Neutral. https://github.com/KhronosGroup/ToneMapping/tree/main/PBR_Neutral
- **S41** Tony McMapface. https://github.com/h3r2tic/tony-mc-mapface
- **S42** AgX. https://github.com/sobotka/AgX
- **S43** ACES Central, documentation ACES 2 (CC BY 4.0). https://docs.acescentral.com/
- **S44** NVIDIA, FLIP (BSD-3, v1.7). https://github.com/NVlabs/flip
- **S45** ColorVideoVDP (MIT ; SIGGRAPH 2024 ; v0.5.7 du 2 août 2026). https://github.com/gfxdisp/ColorVideoVDP
- **S46** Intel, XeSS 3 et licence du SDK. https://github.com/intel/xess ; https://github.com/intel/xess/blob/main/LICENSE.txt
- **S47** NVIDIA, Streamline v2.14.16. https://github.com/NVIDIA-RTX/Streamline
