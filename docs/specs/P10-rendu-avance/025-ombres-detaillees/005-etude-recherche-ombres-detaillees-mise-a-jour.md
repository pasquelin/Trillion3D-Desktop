# Étude de recherche : ombres détaillées — mise à jour du 2026-12-19

| | |
|---|---|
| **Date** | 2026-12-19 |
| **Spec couverte** | `ombres-virtuelles` (ce dossier) |
| **Entrées lues** | étude d'Unreal `001` ; études `002` à `004` (état de l'art du 2026-11-18) ; décisions DEC-160, DEC-161, DEC-162, DEC-303, DEC-349 ; design `P3/024` parties `011` et `016` ; design `P3/370` (ombres figées, capsules) ; design `P2/010` (table des chemins, rayons) |
| **But** | compléter `003` et `004` : ce qui a paru ou s'est confirmé depuis, et la lecture des brevets demandée par DEC-161 |

Chaque affirmation porte une marque : **source** (page lue, avec son adresse et la date),
**inférence** (raisonnement pour notre moteur) ou **non vérifié** (résumé de moteur de recherche,
page refusée). Aucun chiffre ici n'est une mesure de notre moteur. Ce n'est pas un avis juridique.

## 1. Ce que cette mise à jour change

1. **Le chemin 32 bits est publié et employé.** Deux moteurs ouverts rendent leurs pages d'ombre
   par un `min` atomique 32 bits sur une image. Le risque de T-RND-32 baisse ; le banc B-om-2
   reste le juge (§2.1).
2. **Le M3 a une unité de rayons.** Apple l'annonce pour la famille 9 (M3, A17 Pro). Le M2
   (famille 8) n'en a pas. Le doute de `003` §4 est levé (§2.4).
3. **Le débruitage d'ombre est très breveté.** Quatre familles de NVIDIA couvrent des formes
   courantes : filtre dimensionné par la pénombre, plage de l'historique par moments, mélange
   d'une ombre de carte et d'une ombre tracée avant le débruiteur, pixels « peu sûrs » choisis
   par deux cartes. Notre débruiteur doit passer à côté, et le conseil doit le relire (§3).
4. **Un brevet de Tencent (2026) porte sur le tri des casseurs par niveau de carte.** Il touche
   les niveaux emboîtés du soleil, dans `024` comme ici. Lecture partielle ; au conseil (§3).
5. **Le web n'a pas d'atomique sur image.** WebGPU n'expose les atomiques que sur des tampons.
   L'export garde les pages par un tampon (§2.5).

## 2. État de l'art, sujet par sujet

### 2.1 Pages d'ombre rendues par un `min` atomique 32 bits

- *Stratus, « Sparse Virtual Shadow Maps »* (K. T. Stephano) : la mémoire physique est une texture
  de flottants 32 bits. Au rendu, elle se lie comme image d'entiers 32 bits. Chaque fragment
  convertit sa profondeur en bits, traduit l'adresse virtuelle en adresse physique, puis écrit par
  `imageAtomicMin`. **source** (https://ktstephano.github.io/rendering/stratusgfx/svsm, lu le
  2026-12-19). Le même texte décrit la table par niveau emboîté, la marque « sale » quand l'origine
  glisse, deux jeux de niveaux (statique et mobile) en option, et le filtrage matériel faux au bord
  d'une page. **source** (même page). Il ne donne aucun temps en millisecondes. **source**.
- *Blender EEVEE* : les ombres sont des cartes virtuelles depuis la version 4.2. **non vérifié**
  (résumé des notes de version). La documentation des développeurs décrit : marquage par la
  profondeur, par le parcours des volumes et des transparents ; marquage des tuiles touchées par
  les boîtes des casseurs mis à jour ; une passe qui propage les indirections entre niveaux pour
  une lecture en temps constant de tout niveau ; une ombre douce par **marche dans la carte**
  depuis un point tiré sur la forme de la lumière. **source**
  (https://developer.blender.org/docs/features/eevee/modules/shadow/, lu le 2026-12-19).
- *Blender sur GPU Apple* : une demande de fusion retire les écritures atomiques et accumule la
  profondeur dans la **mémoire de tuile**, en plusieurs passes, pour les GPU à rendu par tuiles. Un
  repli émule l'atomique par un tampon quand l'image n'en a pas. **non vérifié** (page refusée,
  403 ; résumé de moteur de recherche de https://projects.blender.org/blender/blender/pulls/111283).
- *Thèse de l'Université technique de Prague (2025)* : pages virtuelles et cache par page ;
  l'élimination fine des casseurs réduit le nombre de pages à remplir. **source** (résumé de la page
  https://dcgi.fel.cvut.cz/en/theses/2025/sakmamat/, lu le 2026-12-19 ; thèse non lue en entier).
- *Forum de l'app de référence, version 5.8* : un utilisateur voit l'invalidation complète des
  pages mobiles dans toutes ses scènes. **non vérifié** (témoignage, pas une mesure ; page
  https://forums.unrealengine.com/t/vsm-cached-page-mode-in-5-8/2843727).

**Ce qui en découle (inférence).** Le chemin `compute_min32` de T-RND-32 n'est plus une hypothèse
isolée. Le chemin par mémoire de tuile est un quatrième chemin pour les GPU à tuiles (Apple, la
plupart des mobiles). Il évite toute atomique ; il se mesure au banc B-om-13.

### 2.2 Gestion des pages et lecture en temps constant

- La propagation des indirections entre niveaux (Blender) et la « hiérarchie de drapeaux » de
  l'app de référence (`001` §8, INV-4) donnent le même service : lire la page la plus fine
  présente autour d'un point en une lecture. **source** (pages citées).
- Aucune source lue ne fait une gestion proportionnelle aux pages occupées. Toutes balayent les
  tables de chaque carte. **inférence** d'après les pages lues ; c'est la marge de T-RND-33.

### 2.3 Rayons d'ombre et beaucoup de lumières

- *Éclairage stochastique de l'app de référence (SIGGRAPH 2025)* : un sous-ensemble fixe de lumières
  par pixel, un rayon par échantillon ; sur console, environ un rayon par pixel. **source**
  (https://www.advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf,
  déjà lu par `003` §2.10 ; résumé confirmé le 2026-12-19).
- *Heitz, Hill, McGuire (I3D 2018)* : éclairage analytique sans ombre et rapport des ombres ;
  1 à 4 rayons par lumière et par pixel ; seule l'ombre est débruitée. **source**
  (https://research.nvidia.com/sites/default/files/pubs/2018-05_Combining-Analytic-Direct/I3D2018_combining.pdf ;
  résumé de moteur de recherche le 2026-12-19, papier déjà cité par `003` §2.5).
- *id Software, DOOM: The Dark Ages (2025)* : lumière et ombres tracées dès la sortie ; un mode à
  tracé de chemins est ajouté en juin 2025. **source** (NVIDIA, « How id Software used neural
  rendering and path tracing », https://developer.nvidia.com/blog/how-id-software-used-neural-rendering-and-path-tracing-in-doom-the-dark-ages,
  résumé lu le 2026-12-19). La conférence GDC 2025 sur ses ombres n'a pas été lue. **non vérifié**.

### 2.4 Matériel

- **Apple famille 9 (M3, A17 Pro)** : « hardware-accelerated ray tracing comes to the Mac for the
  first time », avec le maillage par lots (« mesh shading ») accéléré et la mise en cache dynamique.
  **source** (Apple Newsroom, 2023-10-30,
  https://www.apple.com/newsroom/2023/10/apple-unveils-m3-m3-pro-and-m3-max-the-most-advanced-chips-for-a-personal-computer/ ;
  WWDC 2023, https://developer.apple.com/videos/play/tech-talks/111375/ ; lus en résumé le
  2026-12-19). **Conséquence** : la machine de mesure (M2 Max, famille 8) exécute les requêtes de rayons
  sans unité dédiée. Le chemin `hardware` des rayons d'ombre y est donc lent. **inférence**.
- **Atomiques** : la table de la carte graphique (`P2/010`, partie `003`) lit déjà `[atomic64]`,
  `[sparse]`, `[multiview]`, le maillage par lots et les rayons. Elle n'a pas de ligne pour
  l'atomique 32 bits sur image. **source** (lecture du dépôt). Une demande est écrite dans la spec.

### 2.5 Le web

- WebGPU n'a pas d'atomique sur une texture de stockage. Le ticket « Storage texture atomics »
  propose une extension. **source** (https://github.com/gpuweb/gpuweb/issues/4329, résumé lu le
  2026-12-19 ; statut non lu).
- Chrome expose un `min` et un `max` atomiques sur 64 bits, sur tampons, par l'option
  `atomic-vec2u-min-max`. **source** (https://developer.chrome.com/blog/new-in-webgpu-157-160, résumé
  lu le 2026-12-19).
- **Conséquence** : à l'export, la réserve de pages devient un tampon d'entiers 32 bits ; le `min`
  atomique sur tampon est dans le langage de base. **inférence**.

### 2.6 Débruiteurs ouverts

- *AMD FidelityFX* : débruiteur d'ombre « spatio-temporel », pour un masque d'au plus un rayon
  jitteré par pixel ; classificateur par tuiles de 8 × 4 pixels ; licence MIT. La page de
  téléchargement donne le SDK 1.1.4 ; le manuel en ligne titre « FidelityFX Denoiser 1.3 ». Les
  notes du SDK 2.0.0 disent : « All SDK version 1 effects are now deprecated », et renvoient au
  SDK 1.1.4 pour ces effets. **source** (https://gpuopen.com/fidelityfx-denoiser/,
  https://gpuopen.com/manuals/fidelityfx_sdk/techniques/denoiser/, notes `version_2_0_0.md` du dépôt
  FidelityFX-SDK, lus le 2026-12-19). Il reste un **étalon** de banc, figé (DEC-162).
- *AMD FSR Ray Regeneration* : débruiteur par apprentissage, version 1.2.1 dans le SDK FSR. Il a un
  signal « visibilité de la lumière dominante ». AMD donne 0,36 ms en 1920 × 1080 pour ce signal,
  sur Radeon RX 9070 XT. Il exige une Radeon RX 9000, D3D12 avec le modèle de shader 6.6 et
  Windows 11. Licence non lue. **source** (https://gpuopen.com/amd-fsr-rayregeneration/, dépôt
  FidelityFX-SDK, lus le 2026-12-19). Étalon local seulement.
- *Débruiteur commun de `022`* : mode `shadows` de `t3dd_denoise` (DEC-303 (4)). La spec `025` le
  prend ; elle n'écrit aucun débruiteur.
- *NVIDIA* : le blog sur les ombres de lumières surfaciques dit qu'un débruiteur distinct sert
  chaque sorte de lumière, guidé par la distance de touche, la profondeur, la normale, la taille et
  la direction de la lumière. **source**
  (https://developer.nvidia.com/blog/rtx-coffee-break-ray-traced-light-area-shadows-and-denoising-712-minutes/,
  résumé lu le 2026-12-19). Licence du SDK : écartée (`003` §2.6).

### 2.7 Le système de lumières nombreuses d'Unreal (MegaLights)

- Il exige les rayons matériels. Il ombre par rayons dans une scène simplifiée, ou par carte
  virtuelle au prix d'un coût par lumière (mémoire, processeur, carte).
- Il prend en charge la lumière directionnelle, mais l'éteint par défaut
  (`r.MegaLights.DirectionalLights 1` pour l'allumer). La qualité de son ombre au loin dépend de la
  scène de rayons.
- Par défaut, seules les traces à l'écran gèrent le test alpha ; le test alpha dans les rayons a
  « un surcoût non négligeable ».
- **source** : documentation d'Unreal, page « MegaLights », version 5.9, lue le 2026-12-19
  (https://dev.epicgames.com/documentation/en-us/unreal-engine/megalights-in-unreal-engine). La
  version où le soleil est arrivé (5.6, selon la relecture) : **non vérifié**.
- Conséquence : `bench/cmp-ombres` et B-om-6 comparent aussi à ce système, soleil compris, à niveau
  égal.

### 2.8 Opacity micromaps (feuillage tracé)

- D3D12 : ajoutées au palier de rayons 1.2 (`D3D12_RAYTRACING_TIER_1_2`), deux formats : 2 états
  (transparent, opaque) et 4 états (avec « inconnu »). Une partie de leur HLSL est dans le modèle
  de shader 6.9. **source** (https://microsoft.github.io/DirectX-Specs/d3d/Raytracing.html, lu le
  2026-12-19).
- Vulkan : `VK_EXT_opacity_micromap`, promue en `VK_KHR_opacity_micromap`. **source**
  (https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_opacity_micromap.html, lu le
  2026-12-19).
- Metal : aucun équivalent trouvé. **non vérifié**.
- Conséquence : le feuillage reste dans la structure de rayons ; `alpha_test = omm` par défaut quand
  la capacité existe (spec `009` §3.29).

### 2.9 Ombres des translucides : cartes profondes

- « Importance Deep Shadow Maps », citée par la relecture comme parue dans Computer Graphics Forum
  en 2025. Aucune notice trouvée le 2026-12-19 (arXiv, Crossref), et la recherche web était épuisée.
  **non vérifié**. Le principe des cartes d'ombre profondes est connu : Lokovic et Veach, Pixar,
  SIGGRAPH 2000 (notice Crossref 10.1145/3596711.3596746, réédition 2023).
- Conséquence : piste seulement ; banc B-om-16 (spec `011` §12.2).

## 3. Brevets lus (DEC-161)

Textes lus le 2026-12-19 sur Google Patents. « Revendication 1 » est paraphrasée. La décision
reste au conseil (DEC-161) ; ce tableau lui prépare la lecture.

| Brevet | Titulaire, priorité, fin prévue | Revendication 1, en bref | Ce que la spec fait pour rester dehors |
|--------|--------------------------------|--------------------------|----------------------------------------|
| US 10,740,954 B2 (famille : US 11,367,240, US 12,026,822, US 12,793,322) | NVIDIA ; 2018-03-17 ; 2039-03-15 | ombre tracée : un **cône** projeté depuis la lumière ; la distance entre le point et l'occulteur donne la coupe de ce cône ; cette coupe, projetée vers la caméra, donne un **noyau anisotrope** ; ses poids filtrent l'ombre | règle demandée au mode `shadows` du débruiteur commun de `022` (R-OM-9) : noyau isotrope ; aucun noyau dimensionné par la coupe d'un cône de lumière ni par la distance à l'occulteur (spec `009` §3.27 ; `022` §3.31) |
| US 11,600,036 B2 (famille : US 12,482,168) | NVIDIA ; 2020-09-04 | échantillons tracés sur plusieurs images ; une **plage de valeurs tirée du premier et du second moment** d'une distribution ; le filtre spatio-temporel agrège selon cette plage | règle demandée au mode `shadows` de `022` : plage de l'historique tirée du **minimum et du maximum** du voisinage, jamais de moments (spec `009` §3.27) |
| US 11,004,254 B2 (famille : US 11,847,733, US 12,333,642) | NVIDIA ; 2019-07-25 ; 2039-07-25 | un rayon tracé ; des **lectures de carte d'ombre** estiment la touche sur la géométrie à **test alpha** ; un tampon « alpha » et un tampon « opaque » se joignent ou se combinent par `min`, puis vont au débruiteur | le mode `shadows` de `022` ne reçoit que le segment « rayon » ; aucun tampon de carte ne lui est joint ; la carte se multiplie **après** lui, dans la fonction de visibilité (spec `009` §3.22) |
| US 8,872,824 B1 | NVIDIA ; 2010-03-03 ; 2032-11-07 | deux cartes d'ombre, la seconde avec des **triangles agrandis** ; un pixel est « peu sûr » si les deux texels diffèrent ; seuls ces pixels lancent des rayons | les pixels incertains viennent d'une **recherche d'occulteurs dans une seule carte** (minimum et maximum sur ses niveaux), sans seconde carte ni triangles agrandis (spec `009` §3.24) |
| US 12,675,946 B2 | Tencent ; 2022-11-03 ; 2044-02-24 | plusieurs niveaux ; pour chaque niveau, les objets dont l'ombre tombe dans sa portée sont choisis d'après des **portées de projection de référence** ; une carte de profondeur par niveau | **lecture partielle** de la revendication 1 ; le tri des casseurs par niveau est courant ; à lire par le conseil avant les lots de rendu des pages, et pour les tranches de `024` (demande dans la spec) |
| US 12,315,068 B2 et US 11,908,062 (Warner) | traités par `024` §3.15 | compression des cartes par quantification, rangement pour des groupes de calcul en tuiles | la même règle tient ici : aucune compression d'une page |
| US 12,746,467 B2 (Activision) | traité par `024` §3.12 | facteur d'échelle commun appliqué à toutes les cartes quand la mémoire déborde | biais de résolution **par lumière**, par rang ; jamais un facteur commun (spec `008` §3.16) |
| US 11,810,241 B2 (Electronic Arts) | traité par `024` §3.16 | rayon pour les seuls pixels de bord choisis par la carte | la pénombre par rayons d'ici part d'une recherche d'occulteurs, et le contact reste celui de `024` |

Brevets cherchés sans résultat : un brevet de l'app de référence sur les cartes à pages et leur
cache. **non vérifié** (recherches par mots-clés seulement ; aucune recherche par titulaire dans
la base de l'USPTO). Le principe des cartes à pages est publié depuis 2001 et 2007 (`003` §2.1).

## 4. Ce qui reste non vérifié

- Le coût en millisecondes de toute carte d'ombre à pages : aucun chiffre publié trouvé.
- La demande de fusion de Blender sur la mémoire de tuile : page refusée.
- La source du roulement des niveaux du soleil attribuée à *AC Shadows* (`003` §2.1 point 7). La
  présentation trouvée, « Ray Tracing the World of Assassin's Creed Shadows » (SIGGRAPH 2025,
  Advances), traite de la lumière indirecte tracée ; son fichier a été refusé (erreur 403).
- La version d'Unreal où le soleil est entré dans MegaLights.
- « Importance Deep Shadow Maps » (§2.9).
- Un équivalent des opacity micromaps sur Metal.
- La licence de FSR Ray Regeneration.
- Les claims complets de US 12,675,946 et les familles de US 10,740,954 après 2024.
- Les ombres de *DOOM: The Dark Ages* (GDC 2025) et d'autres jeux de 2025 et 2026.

## Sources

Stratus SVSM : https://ktstephano.github.io/rendering/stratusgfx/svsm ·
Blender : https://developer.blender.org/docs/features/eevee/modules/shadow/ ·
Thèse CTU 2025 : https://dcgi.fel.cvut.cz/en/theses/2025/sakmamat/ ·
Apple M3 : https://www.apple.com/newsroom/2023/10/apple-unveils-m3-m3-pro-and-m3-max-the-most-advanced-chips-for-a-personal-computer/ ·
WebGPU : https://github.com/gpuweb/gpuweb/issues/4329, https://developer.chrome.com/blog/new-in-webgpu-157-160 ·
AMD : https://gpuopen.com/fidelityfx-denoiser/, https://gpuopen.com/manuals/fidelityfx_sdk/techniques/denoiser/,
https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK, https://gpuopen.com/amd-fsr-rayregeneration/ ·
MegaLights : https://dev.epicgames.com/documentation/en-us/unreal-engine/megalights-in-unreal-engine ·
Opacity micromaps : https://microsoft.github.io/DirectX-Specs/d3d/Raytracing.html,
https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_opacity_micromap.html ·
AC Shadows (non lu) : https://advances.realtimerendering.com/s2025/ ·
Brevets : https://patents.google.com/patent/US10740954B2/en, https://patents.google.com/patent/US11600036B2/en,
https://patents.google.com/patent/US11004254B2/en, https://patents.google.com/patent/US8872824B1/en,
https://patents.google.com/patent/US12675946B2/en.
