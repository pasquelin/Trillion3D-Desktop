# Étude de recherche — éclairage global par rayons, au-dessus de la lumière indirecte de P3

Date : 2026-12-19. Recherche sur internet (DEC-140, DEC-313). Elle sert la spec `004-…` à `010-…` de
ce dossier. Elle complète l'étude des brevets `002` (2026-11-18) sans la refaire.

> Cette étude résume des textes publics. **Elle n'est pas un avis juridique.** Les états de brevet
> viennent de Google Patents, qui les donne comme une supposition. Un conseil en propriété
> industrielle relit avant la vente (DEC-149, DEC-161).

Marques : **source** = lu sur la page citée ; **inférence** = raisonnement de l'agent ; **non
vérifié** = vu dans un résumé ou un titre seulement.

## 1. La question

`370-lumiere-indirecte` (P3, validée) donne un indirect dynamique **sans rayons** : sondes capturées
par tramage puis rallumées, occlusion et reflets d'écran, sondes de reflets, précalcul. Elle laisse
trois retards face à l'éclairage global logiciel d'Unreal (son §1) :

1. un objet mobile hors de l'écran ne renvoie pas de lumière ;
2. un reflet hors de l'écran n'existe que près d'une sonde de reflets ;
3. le détail fin entre deux sondes vient de la seule occlusion d'écran.

P10 ajoute un **traceur** pour fermer ces trois retards. L'étude cherche, pour chaque brique, la
meilleure technique connue en 2026, sa licence et ses brevets.

## 2. Les rayons sur le matériel (état en 2026)

| Fait | Source | Marque |
|------|--------|--------|
| Les GPU Apple de famille 9 (M3, A17 Pro) ont une unité de rayons à côté du cœur de shader ; une app qui emploie déjà l'API de rayons de Metal en profite sans changement | Apple, Tech Talk 111375 « Explore GPU advancements in M3 and A17 Pro », https://developer.apple.com/videos/play/tech-talks/111375/ | source |
| Sur la famille 8 (M2, la machine de mesure), l'API de rayons de Metal existe ; l'intersection tourne en calcul | `010-carte-graphique` §3.18 et T-GPU-17 (B-GPU-12) | source (dépôt) |
| Metal 4 tourne sur M1 et A14 et plus récents | 9to5Mac, 2025-06-18, https://9to5mac.com/2025/06/18/metal-4-two-new-features-that-will-make-a-difference-for-mac-gaming/ | source |
| MetalFX gagne un agrandisseur qui débruite (« denoised upscaler »), à joindre aux rayons pour en tirer moins | Apple, WWDC25 session 211 « Go further with Metal 4 games », https://developer.apple.com/videos/play/wwdc2025/211/ | source |
| Une session WWDC26 décrit le débruitage de MetalFX comme un agrandisseur et débruiteur neuronal joint, avec des entrées annexes (albédo diffus, profondeur) | https://developer.apple.com/videos/play/wwdc2026/359/ | source (résumé) ; liste exacte des entrées **non vérifiée** |
| DXR 1.2 (annoncé à la GDC 2025) : micro-cartes d'opacité et réordonnancement de l'exécution des shaders ; Remedy cite un tiers de coût de rayons en moins avec les deux dans *Alan Wake 2* | Microsoft, https://devblogs.microsoft.com/directx/omm/ et https://devblogs.microsoft.com/directx/shader-execution-reordering/ | source |
| Direct3D 12, aperçu d'octobre 2026 : structures par grappes (jusqu'à 256 triangles et 256 sommets par grappe) et structure de haut niveau **partitionnée**, qui ne met à jour que les régions changées | https://devblogs.microsoft.com/directx/clas-ptlas-preview/ | source |
| Vulkan : `VK_NV_partitioned_acceleration_structure` (2025-01-09, non ratifiée) ; elle note que la structure de haut niveau classique exige une reconstruction complète même si peu d'instances changent | https://docs.vulkan.org/features/latest/features/proposals/VK_NV_partitioned_acceleration_structure.html | source |
| Vulkan : `VK_EXT_opacity_micromap` est **ratifiée** (dernière modification 2022-08-24), promue en `VK_KHR_opacity_micromap` ; elle évite au feuillage soit plus de triangles, soit une fonction d'impact au milieu du parcours ; formats à 2 et 4 états | https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_opacity_micromap.html | source |
| H-PLOC (AMD, HPG 2024, DOI 10.1145/3675377) : construction sur la carte d'une hiérarchie de boîtes par regroupement local ordonné, en un seul lancement ; 1,1 à 3,6 fois plus rapide que PLOC++ et ATRBVH, qualité semblable ; conversion en hiérarchie large | https://gpuopen.com/download/publications/HPLOC.pdf | source (résumé) ; chiffres du texte complet **non vérifiés** |

**Ce qu'on en tire.** (1) Le chemin matériel se lit au démarrage : unité dédiée, intersection en
calcul, aucune API (DEC-142). (2) La structure de haut niveau partitionnée sert D16 là où elle
existe ; ailleurs, on ne reconstruit qu'à un changement, jamais à chaque image. (3) Les grappes
d'accélération servent la géométrie à détail infini (`021`). (4) L'agrandisseur débruitant du
système est une option, jamais le seul chemin (DEC-146 (4), T-RND-19). (5) Un troisième chemin,
**triangles en calcul**, construit sa propre hiérarchie (H-PLOC) et la parcourt en calcul : il sert
WebGPU et les cartes sans interface de rayons, avec le même résultat exact que le matériel.
(6) Les micro-cartes d'opacité se prennent là où elles existent ; ailleurs, la fonction d'impact.

## 3. Le traceur logiciel : champ de distance épars

| Technique | Source | Ce qui compte ici |
|-----------|--------|-------------------|
| Brixelizer (AMD) : champ de distance épars construit sur la carte depuis les triangles, en briques ; Brixelizer GI en est une version simplifiée de GI-1.0 ; **licence MIT** ; faible sur le feuillage découpé (le champ prend toute la carte du feuillage) | GDC 2024, https://gpuopen.com/download/GDC2024_GI_with_AMD_FidelityFX_Brixelizer.pdf ; https://gpuopen.com/fidelityfx-brixelizer/ ; https://gpuopen.com/learn/brix-foliage-gi/brix-foliage-gi-foliage_in_brixelizer_gi | source |
| Les champs de distance ne portent aucune matière : Brixelizer GI garde un cache de lumière tiré des images d'avant | manuel Brixelizer GI 1.0.1, https://gpuopen.com/manuals/fidelityfx_sdk/techniques/brixelizer-gi/ | source |
| Hiérarchie de voxels parcourue (Godot HDDAGI) ; cascades de radiance | étude `002` de `370` ; arXiv 2505.02041 | source (dépôt) |
| « Split Radiance Cascades » : sondes du monde rangées dans une table de hachage éparse, rayons depuis les surfaces visibles, radiance rangée par intervalles de distance (juillet 2026) | https://gamedev.net/news/4628-split-radiance-cascades-real-time-global-illumination-via-sparse-radiance-probes/ ; arXiv 2607.20384 | source (résumé) ; coût **non vérifié** |

**Ce qu'on en tire.** Un seul champ épars, construit sur la carte depuis **les mêmes triangles**
que la structure matérielle, avec des briques de matière (albédo, émission) à côté. Ainsi un impact
logiciel a une matière sans « cartes de surface » (EX-6 de la spec `001`). Le code MIT de Brixelizer
n'est ni lu ni repris : l'article suffit (même règle que `370` §10).

## 4. Les caches de lumière et la collecte finale

| Technique | Source | Ce qui compte ici |
|-----------|--------|-------------------|
| GI-1.0 (AMD) : deux caches, un d'écran (sondes sur les surfaces vues) et un du monde (hachage spatial de Binder et coll. 2019) ; 1,9 à 3,1 ms sur RX 6900 XT | arXiv 2310.19855, https://arxiv.org/pdf/2310.19855 ; https://gpuopen.com/download/GPUOpen2022_GI1_0.pdf | source |
| Filtrage dans l'espace des chemins par hachage (Binder, Fricke, Keller 2019) | arXiv 1902.05942 | source |
| GIBS (surfels, EA) : rayons matériels, géométrie discrétisée en surfels, rien de précalculé ; livré en 2024 dans un jeu de stades à 60 images par seconde sur consoles ; préchargement pour que les premières images soient convergées | SIGGRAPH Advances 2021, https://www.advances.realtimerendering.com/s2021/SIGGRAPH%20Advances%202021%20-%20Surfel%20GI.pdf ; Advances 2024, https://advances.realtimerendering.com/s2024/content/EA-GIBS2/Apers_Advances-s2024_Shipping-Dynamic-GI.pdf ; https://www.ea.com/technology/news/gibs-lighting-ea-sports-college-football-25 | source |
| Volume d'irradiance neuronal précalculé (Eurographics 2026) | arXiv 2602.12949 | source (résumé) |
| OctaOctree : radiance par octree adaptatif et cartes octaédriques (2026, prépublication) | arXiv 2606.08469 | source (résumé) |

**Advances 2025 (SIGGRAPH, août 2025)** — programme lu sur https://advances.realtimerendering.com/s2025/ :

| Exposé | Ce qu'il dit | Marque |
|--------|--------------|--------|
| « Fast as Hell: idTech8 Global Illumination » (Tiago Sousa, id Software) | id Tech 8 passe d'un éclairage global précalculé à une solution en temps réel, à 60 images par seconde ou plus sur toutes les plateformes (*DOOM: The Dark Ages*) ; l'ancien précalcul aurait demandé 44 à 110 Go ; diapositives : https://advances.realtimerendering.com/s2025/content/SOUSA_SIGGRAPH_2025_Final.pdf | source (programme et résumé des diapositives) ; détail de l'algorithme **non vérifié** |
| « Ray Tracing the World of Assassin's Creed Shadows » (Luc Leblanc, Melino Conte, Ubisoft) | scène tracée, **volume de sondes** convolué en cache d'irradiance, diffus par pixel, spéculaire indirect ; défis : test alpha, translucide, fuites, bruit ; beaucoup de végétation, plusieurs plateformes ; un tracé logiciel maison sans unité de rayons ; trois modes livrés (diffus dans les abris, diffus partout, diffus et spéculaire partout) | source (résumé des diapositives, https://www.realtimerendering.com/advances/s2025/content/Advances%202025%20-%20Raytracing%20the%20world%20of%20Assassin's%20Creed%20Shadows.pdf, et questions-réponses d'Ubisoft) |

Ces deux jeux confirment la forme choisie : un cache du monde en sondes, rafraîchi par rayons, plus
un détail par pixel ; un chemin logiciel pour les cartes sans unité de rayons ; des modes par
niveau. Ils ne donnent aucun chiffre comparable à la machine de mesure.

**Ce qu'on en tire.** Le cache du monde existe déjà : ce sont les **cascades et volumes de sondes de
`370`**, rangés à adresse directe dans un réseau fixé au monde. P10 ne crée pas de second cache : il
change la **source** de leur lumière (rayons au lieu de capture). Un cache d'écran, recalculé à
chaque image où la vue bouge, ajoute le détail fin entre les sondes. Le cache neuronal reste exclu
(DEC-149, T-NON-1) ; le volume neuronal précalculé est une piste pour le précalcul, pas pour P10.

## 5. Les reflets tracés

| Technique | Source | Ce qui compte ici |
|-----------|--------|-------------------|
| Tirage selon les normales visibles du lobe | Heitz, JCGT 2018 | déjà pris par `370` §3.25 |
| Reconstruction par les rayons des voisins, repondérés pour le pixel (rapport d'estimateurs) | Stachowiak, « Stochastic Screen-Space Reflections », SIGGRAPH Advances 2015 | un filtre, aucun choix gardé (DEC-149) |
| Reprojection par le point reflété pour les lobes étroits | constat de la spec `001` §4.6 ; `370` §3.25 | déjà pris par `370` pour l'écran |

## 6. Le débruitage

| Technique | Source | Ce qui compte ici |
|-----------|--------|-------------------|
| SVGF : accumulation dans le temps et variance de luminance gardée dans le temps, qui guide une ondelette | Schied et coll., HPG 2017, https://research.nvidia.com/publication/2017-07_spatiotemporal-variance-guided-filtering-real-time-reconstruction-path-traced | source ; environ 10 ms à 1080p en 2017 (étude `032` [S34]) |
| ReBLUR, ReLAX, SIGMA (NRD de NVIDIA) : accès après acceptation de la licence « RTX SDKs » ; la version 4.18 compte l'historique en temps, plus en images | https://developer.nvidia.com/nrd ; https://mixed-news.com/en/nvidia-nrd-4-18-0-time-based-accumulation-reblur-relax/ | source ; licence **hors liste blanche** (étude `002` §4.2) |
| Ondelette « à trous » qui évite les bords | Dammertz et coll., HPG 2010 | déjà écrite par `015` §3.27 |
| DLSS Ray Reconstruction (NVIDIA) : débruiteur et agrandisseur neuronal joint des effets tracés ; offert à tous les développeurs par le SDK Streamline | FAQ DLSS 4, https://forums.developer.nvidia.com/t/dlss-4-faq/321939 ; licence « NVIDIA RTX SDKs License », https://developer.download.nvidia.com/gameworks/NVIDIA-RTX-SDKs-License-23Jan2023.pdf | source ; licence fermée, hors liste blanche ; version de la licence pour le SDK le plus récent **non vérifiée** |
| FSR Ray Regeneration (AMD, « Redstone », décembre 2025) : débruiteur neuronal des effets tracés, cartes RDNA 4 seulement ; livré par le SDK FSR 2.1 en bibliothèque signée `amd_fidelityfx_denoiser.dll` (1.0.0), 1.1 avec le SDK 2.2 ; premier jeu : *Call of Duty: Black Ops 7* | https://gpuopen.com/learn/welcome-amd-fsr-redstone-amd-fsr-sdk-21-available/ ; https://www.tomshardware.com/video-games/pc-gaming/call-of-duty-black-ops-7-first-ever-title-to-feature-amd-fsr-ray-regeneration-for-rx-9000-gpus-machine-learning-based-real-time-denoiser-promises-sharper-detail-and-fewer-ray-tracing-artifacts | source ; source du SDK sous MIT (https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK) ; licence de la bibliothèque précompilée **non vérifiée** |

**Brevets de débruitage lus le 2026-12-19** (titres et extraits, Google Patents et USPTO) :

| Brevet | Titulaire | Ce qu'il vise (lecture sommaire) | Marque |
|--------|-----------|----------------------------------|--------|
| US 11,600,036 B2 et sa suite US 12,482,168 B2 | NVIDIA | adapter un filtre d'ombre selon la **variance d'échantillons accumulés dans le temps** ; sauter un filtre selon la moyenne de cette variance | source (résumé) |
| US 12,423,905 B2 | NVIDIA | débruiter par les **variances temporelle et spatiale** des valeurs passées d'un pixel | source (titre et résumé) |
| US 12,437,371 B2 | NVIDIA | mesurer la différence d'éclairage d'une image à l'autre, en tirer un indice de confiance, pondérer l'éclairage | étude `002` §3.1 |
| EP 4589545 A2 | NVIDIA | débruitage temporel et spatial des effets tracés, traitement du fantôme | source (titre) |

**Ce qu'on en tire.** Notre débruiteur accumule la **couleur** dans le temps (T-NON-2 le permet) ;
il ne garde **aucune variance dans le temps** et ne tire **aucun indice de confiance d'une
différence entre deux images**. Sa boîte de voisinage vient du **minimum et du maximum**, jamais
d'une moyenne et d'un écart (lecture de US 11,600,036 par la spec `025` : une plage tirée du premier
et du second moment). DLSS Ray Reconstruction et FSR Ray Regeneration sont des **options d'un
fabricant**, comme MetalFX : appelées par `t3dd_gpu`, jamais livrées dans le dépôt, prises seulement
si `032` §3.13 lit et admet leur licence, et mesurées par B-eg-6 là où le matériel existe. Sa partie spatiale lit la variance spatiale de l'image courante,
comme `light_resolve` de `015` §3.27. Le code NRD n'est ni lu ni pris (licence fermée).

## 7. Brevets propres au traceur, lus le 2026-12-19

| Brevet | Titulaire | Prio. | État (Google) | Revendication 1, en mots simples | Voie hors de la revendication |
|--------|-----------|-------|---------------|----------------------------------|-------------------------------|
| US 10,614,613 B2 | NVIDIA (Binder, Fricke, Keller) | 2017-07-28 | actif, expiration 2038-07-25 | choisir un sommet d'un chemin ; quantifier ses traits ; en tirer un **hachage** ; résoudre les collisions dans la table ; ajouter l'apport du chemin à la table ; **incrémenter un compteur** ; calculer une **moyenne** avec ce compteur | **aucune table de hachage** : le cache du monde est le réseau de sondes de `370`, adressé directement ; mélange par moyenne glissante sans compteur (`370` §3.14) |
| US 12,354,210 B2 | Electronic Arts | 2022-03-31 | actif, expiration 2043-01-17 | pour un pixel, au moins deux directions ; dans chaque direction, un rayon de **même longueur** ; cette longueur est **tirée de l'écart entre les sondes** d'une grille ; sans impact, l'occlusion se lit dans une sonde ; avec impact, un **tracé complet** dans cette direction la donne ; puis une somme | la portée de chaque rayon est **propre à sa direction** : distance de visibilité de la sonde dans cette direction, modulée par un tirage par rayon (spec `007` §3.20) ; elle ne vient jamais de l'espacement ; un impact d'écran **arrête** le rayon au lieu de lancer un tracé |
| US 10,621,774 B2 | Electronic Arts | 2018-08-10 | actif, expiration 2038-09-15 | choisir le **nombre de rayons** d'un pixel selon sa rugosité, **plus de rayons pour plus de rugosité** ; marcher dans l'écran ; tracer ce que la marche ne trouve pas ; mêler les couleurs | nombre de rayons fixé par niveau, jamais croissant avec la rugosité ; au-delà d'un seuil de rugosité, aucun rayon (les sondes servent) ; le reflet d'écran et le reflet tracé sont deux sources mêlées par confiance (`370` §3.26). La collecte (spec `007` §3.20) marche dans l'écran puis trace : son nombre de rayons est fixé par niveau, sans lien avec la rugosité ; la revendication 1 demande les deux éléments ensemble |
| US 10,796,474 B2 | Electronic Arts | 2018-08-10 | actif, expiration ajustée 2038-10-12 | une rugosité au point d'un pixel ; un **nombre de rayons tiré de la rugosité, plus grand pour plus de rugosité** ; un second pixel dans un rayon de seuil ; sa rugosité ; puis la reprise de l'information de reflet du voisin (la description ajoute : rugosité et orientation proches, impact « atteignable » depuis le pixel) | nombre de rayons de reflet **fixé par niveau** (`gi.reflections.rays_per_pixel`), jamais tiré de la rugosité : l'élément « plus de rayons pour plus de rugosité » manque. La reprise des voisins (Stachowiak 2015, spec `007` §3.21) reste un filtre. `370` demande cette lecture (R-LI-10) ; elle est faite ici |
| US 10,740,954 B2 (famille : US 11,367,240, US 12,026,822, US 12,793,322) | NVIDIA | 2018-03-17 | fin prévue 2039-03-15 | ombre tracée : un **cône** depuis la lumière ; la **distance entre le point et l'occulteur** donne la coupe de ce cône ; projetée vers la caméra, elle donne un **noyau anisotrope** qui filtre l'ombre | le noyau du mode `shadows` (spec `008` §3.31) est **isotrope** ; son rayon vient de l'âge du pixel et de la variance spatiale mesurée ; aucune distance à l'occulteur ni cône n'entre ; essai `denoiser_kernel_ignores_occluder_distance` |
| US 12,423,906 B2 | NVIDIA | 2021-06-15 | actif | mémoire de lumière **par pixel** mise à jour depuis des points repérés pour ce pixel ou pour des pixels du même objet à l'image d'avant | aucune mémoire de points par pixel ; la collecte d'écran est refaite ; seule la couleur s'accumule (débruiteur) ; le guidage lit le cache du **monde** |

Les brevets d'EA sont déjà nommés par `370` (§3.3, R-LI-10) ; leur revendication 1 est lue ici.
US 12,354,210 et US 10,796,474 : revendication 1 lue sur Google Patents le 2026-12-19. US 10,740,954 :
Google Patents a répondu « 503 » le 2026-12-19 ; la lecture vient de l'étude de la spec `025`
(`005-etude-recherche-ombres-detaillees-mise-a-jour.md`) ; **à relire** à la source.

## 8. Licences

| Code | Licence | Verdict |
|------|---------|---------|
| Brixelizer, Brixelizer GI, Capsaicin (AMD) | MIT | admise, mais **ni lue ni reprise** : l'article suffit ; la MIT ne dit rien des brevets (AMD US 11,816,781, étude `002` §3.3) |
| NRD, RTXGI, SHaRC, RTXDI (NVIDIA) | « NVIDIA RTX SDKs License » | refusée : hors liste blanche de `deny.toml` (DEC-061) |
| MetalFX | partie du système d'Apple | appel du système, aucune dépendance Rust ; crate-frontière `t3dd_gpu` déjà admise |

Aucune dépendance Rust neuve n'est nécessaire.

## 9. Recommandations

1. **Deux traceurs, une scène** : rayons matériels (structure d'accélération persistante) et champ
   de distance épars logiciel, tous deux construits depuis la même coupe de triangles.
2. **Les sondes de `370` restent le cache du monde** ; P10 change leur source (rayons) et y fait
   entrer les objets mobiles.
3. **Une collecte d'écran** sans mémoire par pixel ajoute le détail fin, guidée par le cache du monde.
4. **Des reflets tracés** insérés dans la chaîne de `370` §3.26, nombre de rayons fixé par niveau.
5. **Un débruiteur commun** (DEC-303 (4)) : couleur accumulée, aucune variance gardée dans le temps,
   ondelette de `015` réutilisée ; l'agrandisseur débruitant du système en option.
6. **Un conseil** relit US 10,614,613, US 12,354,210, US 10,621,774, US 10,796,474, US 10,740,954,
   US 11,600,036, US 12,423,905, US 12,437,371 et US 12,423,906 avant la vente.

## 10. Ce qui n'est pas vérifié

- Les revendications autres que la 1 des brevets du §7 ; celles des brevets de débruitage du §6.
- La liste exacte des entrées de l'agrandisseur débruitant de MetalFX.
- Les licences exactes de DLSS Ray Reconstruction (SDK le plus récent) et de la bibliothèque
  précompilée de FSR Ray Regeneration.
- Le texte source de US 10,740,954 (site indisponible le 2026-12-19).
- Les détails d'algorithme des exposés d'id Software et d'Ubisoft (Advances 2025).
- Le coût du traceur matériel en calcul sur M2 Max et celui du champ épars : aucune mesure ; les
  bancs de la spec les donnent.
- La date de ratification des structures partitionnées et par grappes sous Vulkan ; l'aperçu
  Direct3D 12 n'est pas une version livrée.
