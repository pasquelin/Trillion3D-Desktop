# Étude de recherche — géométrie à détail infini : ce qui reste après la géométrie dense de P3

| | |
|---|---|
| **Chantier** | P10 |
| **Date** | 2026-12-19 |
| **Sources lues** | internet, le 2026-12-19 (liste en fin) ; l'étude d'Unreal `001` de ce dossier ; les études de Trillion3D `002` à `008` ; la géométrie dense validée de `014` (parties `013` à `016` du design du rendu de la scène), dont l'état de l'art du 2026-12-14 (partie `015`, point 11) |
| **Règle** | DEC-313 : la meilleure technique connue se vérifie sur internet à chaque design ; DEC-323 : Unreal est le concurrent à battre, jamais un modèle |

## 1. Ce que cette étude couvre

La géométrie dense de `014` porte déjà la hiérarchie de paquets, le choix du détail par groupe, la
résidence par groupe, le disque compressé et le dessin logiciel des triangles minuscules. Son point 5
laisse à P10 sept sujets, sans retrait (DEC-264). Cette étude cherche l'état de l'art de ces sept
sujets seulement, dans l'ordre et avec les mots du point 5 :

1. le décodage des blocs par la carte comme chemin par défaut sur toutes les API, et les ressources
   éparses ; la crate `t3dd_virtual_geometry` ;
2. les ombres virtuelles : la vue d'ombre de la coupe (les pages d'ombre sont à 025) ;
3. les rayons sur la coupe ;
4. les cas difficiles : feuillage, objets animés et leurs formes, relief ajouté ;
5. les matières programmables au dessin logiciel ;
6. plusieurs cartes ;
7. la mesure de CMP-2 avec la géométrie virtualisée des deux côtés et l'image complète.

L'état de l'art déjà relu le 2026-12-14 par `014` n'est pas refait ici. Il reste valable.

## 2. Ce que fait Unreal, à sa version 5.7 (le minimum à battre)

| Fonction d'Unreal | Constat | Source |
|---|---|---|
| Feuillage par géométrie virtualisée | trois parties : briques de voxels, pièces instanciées, peau ; l'ensemble est **expérimental** ; activé par un réglage de projet et un redémarrage | documentation d'Epic « Nanite Foliage », lue le 2026-12-19 |
| Briques de voxels | au loin, la construction remplace les triangles par des paquets d'au plus 128 briques de 4 × 4 × 4 voxels, **quand l'erreur des voxels est plus petite que celle des triangles** ; les réglages fins « ne marchent pas encore comme prévu, ou pas du tout » | même source |
| Pièces instanciées | les branches sont des pièces instanciées dans un arbre ; « les pièces d'un assemblage à squelette ne sont pas encore animées par la peau » : elles bougent en bloc, dans leur pose de liaison | même source |
| Peau du feuillage | 10⁵ os mis à jour en environ 0,1 ms de carte (chiffre d'Epic) ; une instance trop petite à l'écran passe dans un bac non animé et **se dessine dans sa pose de liaison** | même source |
| Vent | direction globale seulement ; aucune collision avec les joueurs ; données de vent importées par JSON | même source |
| Déplacement par la matière | une passe de matière par matière qui déplace ses sommets : un bac de dessin à part, « un coût pour la carte » ; la peau le remplace pour le vent | même source |
| Relief par la matière (tessellation) | sorti en 5.4 (2024) ; découpe récursive, puis grille régulière de micro-triangles ; taux par défaut de 2 pixels ; **rien n'est gardé d'une image à l'autre** | Karis, blog *Graphic Rants*, février 2026 ; forum d'Epic |
| Rayons sur la géométrie virtualisée | repli par défaut ; ou coupe diffusée et structure reconstruite ; budget de 8 × 10⁶ triangles par image | étude `001`, §4.3 |

## 3. Rayons sur une géométrie en paquets

| Technique | Ce que dit la source (chiffres de la source) | Plateformes | Ce qu'on en prend |
|---|---|---|---|
| Structures de rayons par paquet et structure haute partitionnée, DirectX (aperçu du 2026-10-28) | une structure par paquet (au plus un petit maillage indexé), une structure basse faite de références à ces structures, une structure haute partitionnée qui ne refait que les régions changées ; constructions lancées par la carte, arguments écrits par un calcul. Sur une scène animée (Zorah) : préparation de 788 ms à 3,11 ms par image, mémoire totale de 7 519 Mio à 774 Mio (−89,7 %), mais mémoire de travail plus grande (526 Mio contre 1,83) | Windows ; AMD, Intel, NVIDIA ; Qualcomm « en 2027 » ; modèle de shader 6.10 en aperçu, mode développeur requis | le chemin principal sous Direct3D 12 quand l'API sort de l'aperçu ; conçu dès maintenant, éteint par défaut |
| `VK_NV_cluster_acceleration_structure` (révision 4, 2025-07-16) et `VK_NV_partitioned_acceleration_structure` | les mêmes idées sous Vulkan ; VKD3D-Proton les emploie pour l'aperçu DirectX | Vulkan, cartes NVIDIA | le chemin Vulkan, lu comme capacité |
| NVIDIA RTX Mega Geometry, exemples Vulkan (`vk_lod_clusters`, `vk_tessellated_clusters`, Apache-2.0) | niveaux de détail continus par groupes de paquets, avec flux ; relief dynamique tracé par rayons, géométrie refaite à chaque image | Vulkan | outils du banc ; aucune ligne de code reprise |
| Positions lues dans la structure (modèle 6.10) | les positions d'un triangle touché se lisent dans la structure, sans relire un tampon de sommets | Direct3D 12 aperçu | le décodage d'un point touché lit le même format que le tramage (cohérence de l'image) |
| Modèles de paquet (« cluster templates »), DirectX aperçu et OptiX 9 | un modèle garde la topologie d'un paquet, construite une fois ; à chaque pose, un calcul écrit les positions et la carte **instancie** le modèle en structure de paquet, sans reconstruction ; le format des positions instanciées est fixé par le modèle, avec une boîte limite facultative des positions futures | Direct3D 12 aperçu, OptiX 9 (NVIDIA) | le chemin des paquets animés (peau, formes, relief) dans le chemin `clusters` |
| Plafond d'un paquet dans une structure par paquet (DirectX) | au plus 256 triangles et 256 sommets par paquet | Direct3D 12 aperçu | nos paquets de 128 triangles passent sans découpe |
| Format de géométrie dense d'AMD (DGF) et `VK_AMDX_dense_geometry_format` | blocs de 128 octets, au plus 64 triangles et 64 sommets par bloc ; l'extension passe ces blocs **directement** à la construction de la structure de rayons, sans décodage ; « sur une carte qui lit DGF », construction plus rapide et structure plus petite (AMD) ; extension **provisoire** (« à employer avec prudence »), dernière modification 2025-07-10, entrée aux en-têtes Vulkan 1.4.324 (presse) ; pilote AMD 25.10.25.02 en aperçu ; surcompression : environ 30 % de stockage en moins (presse, non vérifié chez AMD) | Vulkan, cartes AMD | un chemin `dgf` sous Vulkan, écrit maintenant, **éteint dans `auto`** tant que l'extension reste provisoire (DEC-142) ; étalon du banc, déjà prévu par `014` |
| Micro-cartes d'opacité : DXR 1.2 (modèle 6.9, février 2026), `VK_EXT_opacity_micromap` (promue en `VK_KHR_opacity_micromap`) | une carte de 2 ou 4 états par triangle découpé ; la carte résout les parties pleines et vides ; seule une partie « inconnue » appelle une fonction d'impact | Direct3D 12, Vulkan (AMD, Intel, NVIDIA) | le masque des matières `masked` dans les rayons ; cuite depuis la fonction de raster ; repli : test d'opacité au rayon (la structure est à 022) |
| Cages tétraédriques animées (AMD) | Gruen et coll., *Ray Tracing Massive Amounts of Animated Geometry*, ACM TOG (juillet 2026), 3ᵉ prix Wolfgang Straßer à HPG 2026 ; la géométrie fixe se trace dans une cage de tétraèdres animée par la peau ; 25 000 plantes animées, environ 500 × 10⁶ triangles animés tracés (rayon primaire et d'ombre) à plus de 60 images par seconde sur une Radeon RX 9070 XT ; une mise à jour classique des structures demanderait jusqu'à 80 Go et plus de 300 ms (chiffres d'AMD) | toute carte à rayons (pas d'extension nommée par la source) | **candidat du banc** pour le feuillage animé dans les rayons (`bench/rayons-coupe`), contre les modèles de paquet ; brevet à chercher (§8) |
| `VK_AMDX_multi_level_acceleration_structure` | jusqu'à deux niveaux d'instances en plus dans la hiérarchie des structures ; mises à jour plus fines d'un grand monde ; moins de mémoire par le réemploi ; extension **provisoire**, révision 1 du 2026-11-01 | Vulkan, cartes AMD | évaluée pour les pièces du feuillage (une pièce, N poses) ; éteinte dans `auto` tant qu'elle reste provisoire |
| `VK_NV_displacement_micromap` | une micro-carte de déplacement attachée aux triangles d'une structure de rayons ; extension **provisoire**, dernière modification 2023-03-17, **dépréciée** au profit de `VK_NV_cluster_acceleration_structure` | Vulkan, cartes NVIDIA | citée comme option du relief dans les rayons ; non retenue par défaut, puisque dépréciée |
| Metal | aucune structure par paquet trouvée dans la documentation lue ; structures basses construites et remises à jour par la carte, tampons indirects ; options de construction `MTLAccelerationStructureUsage` : `preferFastIntersection`, `minimizeMemory`, `preferFastBuild`, `refit` | macOS, iOS | chemin par instance, sous budget de temps, avec cache par tolérance ; intersection rapide pour une coupe qui dure, structure petite pour une coupe lointaine ; à relire à chaque version d'Apple |

## 4. Feuillage : garder la couverture au loin

| Technique | Source | Ce qu'elle apporte | Ce qu'on en prend |
|---|---|---|---|
| Briques de voxels quand leur erreur est plus petite | Epic, 5.7 (expérimental) | la silhouette des pièces disjointes reste | l'idée publique d'un choix par erreur entre deux formes ; **brevet d'Epic non cherché** : le conseil d'abord (030 le dit déjà) |
| Agrégation qui garde l'apparence, par voxels | Zhou, Huang, Ramamoorthi, Sen, Yan, *Appearance-Preserving Scene Aggregation for Level-of-Detail Rendering*, ACM TOG 44, janvier 2025 | l'apparence d'un amas de petits objets se garde dans un voxel (couverture et réponse à la lumière selon la direction) | la forme des attributs d'une brique : couverture par direction, couleur, distribution des normales |
| Préfiltrage neuronal par voxel | Weier et coll., SIGGRAPH 2023 (TOG) | images interactives à temps réel selon le niveau | non : coût et risque ; piste d'après P10 (T-RND-14 reste NICE) |
| Voxelisation rapide et niveaux de détail de microgéométrie | Fabre, Castillo, Rodriguez-Pardo, Lopez-Moreno, arXiv 2604.13191, avril 2026 | voxelisation rapide de microgéométrie à plusieurs niveaux | candidat pour la construction des briques ; **lu au résumé seulement** |
| Maillage et volume mêlés pour le préfiltrage | Loubet et Neyret, *Hybrid mesh-volume LoDs for all-scale pre-filtering of complex 3D assets*, Eurographics 2017 | maillage de près, volume au loin, sans saut | même principe que le choix par erreur ; **non relu** à cette date |
| Aire repoussée sur les triangles gardés | Trillion3D D-4 (réglage opt-in) ; Epic le décrit comme sa mitigation d'avant les voxels | les feuilles ne deviennent pas clairsemées | le premier chemin, sans brevet connu, mesuré par la couverture |

## 5. Objets déformés

| Technique | Source | Ce qu'on en prend |
|---|---|---|
| Bornes sûres des paquets d'un maillage animé par la peau | Unterguggenberger, Kerbl, Pernsteiner, Wimmer, *Conservative Meshlet Bounds for Robust Culling of Skinned Meshes*, Computer Graphics Forum (Pacific Graphics) 2021 | bornes d'un paquet calculées depuis les os qui le touchent, sûres pour toutes les poses ; le parcours n'écarte jamais un paquet visible |
| Peau par paquet dans la géométrie virtualisée | Unreal 5.5 à 5.7 (étude `001` §4.3) | à égalité de principe ; nous ajoutons les formes de visage (Unreal les ignore, NAN-F12) |
| Poids de peau optimisés dans un volume continu | *SkinCells*, arXiv 2506.14714 (2025, v2 février 2026) | piste pour garder des poids justes aux niveaux grossiers ; non retenue au départ |
| Recherche 2025-2026 sur peau et niveaux de détail en paquets | aucun article neuf trouvé qui mêle les deux | le design reste le nôtre, mesuré |

## 6. Relief ajouté par la matière

| Technique | Source | Ce qu'on en prend |
|---|---|---|
| Découpe récursive puis grille régulière (relief d'Unreal) | Karis, *Nanite Tessellation*, série de billets, février et mars 2026 | « rien n'est gardé » : nous gardons le relief découpé d'une instance immobile (D16) |
| Arbres binaires concurrents comme réserve de mémoire de la découpe | Benyoub et Dupuy (Intel), *Concurrent Binary Trees for Large-Scale Game Components*, PACMCGIT 2024 ; triangulation en moins de 0,2 ms sur une console (chiffre de la source) ; code sur GitHub | candidat pour la file de la découpe, à mesurer contre une file simple |
| Relief tracé par rayons sur des paquets | NVIDIA `vk_tessellated_clusters` | la coupe de rayons reçoit le relief jusqu'à un niveau réglable |
| Relief cuit à la construction (Unreal) | source d'Unreal 5.8, lue le 2026-12-19 : les réglages de géométrie virtualisée d'un maillage portent une liste de **cartes de déplacement** (texture, amplitude, centre) et un canal de coordonnées ; la construction découpe et déplace le maillage, puis le simplifie, quand une erreur de coupe est donnée | gardé **en option** : `render.dense.displace.bake` cuit le relief d'une carte de hauteur dans la hiérarchie ; c'est aussi la forme de l'export web |
| Micro-cartes de déplacement | `VK_NV_displacement_micromap` (provisoire, dépréciée) | option des rayons seulement, voir §3 |

## 7. Mémoire éparse

| Plateforme | Ce que dit la source | Ce qu'on en prend |
|---|---|---|
| Metal 4 | tas « à placement » ; ressources éparses à placement ; pages de 16, 64 ou 256 Kio (`MTLSparsePageSize`) ; défaut de 16 Kio ; les liaisons se changent par la file de commandes de Metal 4 | la réserve de blocs dans une plage virtuelle sans copie quand elle grandit ; taille de page lue |
| Direct3D 12 | ressources réservées, tuiles de 64 Kio | même chose |
| Vulkan | liaison éparse, granularité lue | même chose |
| Repli partout | la réserve sous-allouée de `014` | reste le chemin là où la mémoire éparse manque |

## 8. Brevets et licences

- **Brevets : état au 2026-12-19.** Aucun brevet d'Epic sur la géométrie virtualisée, les briques de
  voxels, les pièces ou le relief n'a été trouvé par une recherche **courte**. Elle ne vaut pas avis.
  La recherche complète n'a pas pu se faire ce jour : la réserve de recherches web de la session était
  épuisée. Elle se fait **avant la validation** de ce design, par le lot
  `geometrie-a-detail-infini-brevets`.
- **Brevets : ce que la recherche complète couvre.**

  | Titulaire | Sujets |
  |---|---|
  | Epic Games, comme titulaire, et les inventeurs connus de sa géométrie virtualisée (cherchés par nom d'inventeur, pas seulement par titulaire) | hiérarchie de paquets, choix de coupe par groupe, briques de voxels, pièces d'assemblage, relief découpé, rayons sur la coupe |
  | NVIDIA | micro-cartes d'opacité, micro-cartes de déplacement, structures par paquet, modèles de paquet, structure haute partitionnée |
  | AMD | format DGF et sa surcompression, cages tétraédriques animées, structures à plusieurs niveaux d'instances |
  | Intel | arbres binaires concurrents (découpe du relief), micro-cartes d'opacité (Intel est contributeur de l'extension Vulkan) |

  Les familles se suivent aux États-Unis, en Europe et en Chine, avec leur état (en vigueur, en
  examen, éteint). La note va au conseil. Sans avis, les lots des briques, des pièces et du relief
  restent bloqués et dits.
- **API publiques.** Les structures par paquet, les micro-cartes et DGF sont des API publiques. Leur
  emploi par l'API n'appelle pas de licence. Un brevet peut viser une **méthode** hors de l'API :
  c'est ce que la recherche complète vérifie. Les extensions DGF et à plusieurs niveaux disent « aucune
  revendication connue » (registre de Khronos).
- **Licences.** Aucune dépendance neuve n'entre dans le jeu livré. Les exemples de NVIDIA (Apache-2.0) et
  le kit DGF d'AMD servent au banc seulement, comme dans `014`.

## 9. Sources (lues le 2026-12-19)

- Epic Games, *Nanite Foliage*, documentation d'Unreal 5.7 : https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage
- Epic Games, *Unreal Engine 5.7 is now available* : https://www.unrealengine.com/news/unreal-engine-5-7-is-now-available
- Microsoft, *DXR Clustered Geometry and Partitioned TLAS preview*, 2026-10-28 : https://devblogs.microsoft.com/directx/clas-ptlas-preview/
- Microsoft, spécification `Raytracing2` (v0.20) : https://microsoft.github.io/DirectX-Specs/d3d/Raytracing2.html
- Khronos, `VK_NV_cluster_acceleration_structure` : https://docs.vulkan.org/features/latest/features/proposals/VK_NV_cluster_acceleration_structure.html
- Khronos, `VK_NV_partitioned_acceleration_structure` : https://docs.vulkan.org/features/latest/features/proposals/VK_NV_partitioned_acceleration_structure.html
- NVIDIA, *RTX Mega Geometry now available with new Vulkan samples* : https://developer.nvidia.com/blog/nvidia-rtx-mega-geometry-now-available-with-new-vulkan-samples
- AMD, *DGF: an open geometry compression standard* : https://gpuopen.com/learn/amd-dgf-an-open-geometry-compression-standard/ ; *DGF SuperCompression* : https://gpuopen.com/learn/introducing-amd-dgf-supercompression
- B. Karis, *Nanite Tessellation* et suites, février 2026 : https://graphicrants.blogspot.com/2026/02/nanite-tessellation.html
- A. Benyoub, J. Dupuy, *Concurrent Binary Trees for Large-Scale Game Components*, 2024 : https://arxiv.org/abs/2407.02215
- J. Unterguggenberger et coll., *Conservative Meshlet Bounds for Robust Culling of Skinned Meshes*, 2021 : https://diglib.eg.org/handle/10.1111/cgf14401
- Y. Zhou et coll., *Appearance-Preserving Scene Aggregation for Level-of-Detail Rendering*, ACM TOG 44, 2025 : https://sites.cs.ucsb.edu/~lingqi/publications/paper_scenelod.pdf
- J. Fabre et coll., *Fast Voxelization and Level of Detail for Microgeometry Rendering*, arXiv 2604.13191, 2026 : https://arxiv.org/abs/2604.13191
- *SkinCells: Sparse Skinning using Voronoi Cells*, arXiv 2506.14714 : https://arxiv.org/abs/2506.14714
- Apple, `MTLSparsePageSize`, `MTLHeapType.placement` : https://developer.apple.com/documentation/metal/mtlsparsepagesize ; https://developer.apple.com/documentation/metal/mtlheaptype/placement
- Apple, `MTLAccelerationStructureUsage` : https://developer.apple.com/documentation/metal/mtlaccelerationstructureusage
- AMD, *AMD releases Vulkan support for Dense Geometry Format* : https://gpuopen.com/learn/dense-geometry-format-amd-vulkan-extension/
- Khronos, `VK_AMDX_dense_geometry_format` : https://docs.vulkan.org/refpages/latest/refpages/source/VK_AMDX_dense_geometry_format.html
- Khronos, `VK_AMDX_multi_level_acceleration_structure` : https://docs.vulkan.org/refpages/latest/refpages/source/VK_AMDX_multi_level_acceleration_structure.html
- Khronos, `VK_NV_displacement_micromap` : https://docs.vulkan.org/refpages/latest/refpages/source/VK_NV_displacement_micromap.html
- Khronos, `VK_EXT_opacity_micromap` : https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_opacity_micromap.html
- Microsoft, spécification DXR (micro-cartes d'opacité, palier 1.2) : https://microsoft.github.io/DirectX-Specs/d3d/Raytracing.html
- NVIDIA, *Fast Ray Tracing of Dynamic Scenes Using NVIDIA OptiX 9 and NVIDIA RTX Mega Geometry* : https://developer.nvidia.com/blog/fast-ray-tracing-of-dynamic-scenes-using-nvidia-optix-9-and-nvidia-rtx-mega-geometry/
- H. Gruen et coll., *Ray Tracing Massive Amounts of Animated Geometry*, ACM TOG, 2026 : https://dl.acm.org/doi/full/10.1145/3820014 ; résumé d'AMD : https://gpuopen.com/learn/ray-tracing-massive-amounts-animated-geometry/

## 10. Ce qui n'a pas pu être vérifié

- Les structures de rayons par paquet sous Metal : rien trouvé ; à relire dans la documentation d'Apple
  au lot des rayons.
- La prise en charge du format DGF **par le matériel** d'une carte vendue : non annoncée à cette date ;
  l'extension existe, le pilote en aperçu aussi.
- Le numéro de version de Vulkan où DGF est entrée (1.4.324) : vu dans la presse seulement.
- La version de Metal qui apporte chaque option de `MTLAccelerationStructureUsage` : non lue.
- Les brevets : voir §8 ; la recherche complète reste à faire avant la validation.
