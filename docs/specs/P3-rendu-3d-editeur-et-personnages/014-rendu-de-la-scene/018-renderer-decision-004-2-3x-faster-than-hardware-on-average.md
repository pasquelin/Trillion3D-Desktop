# renderer — amendement 4, suite 2
Index : [renderer.md](001-renderer-sommaire-et-validation.md) · [amendements](../../P3/014-renderer-scene-et-culling/README.md)

    | Source et date | Ce qu'elle dit (chiffres de la source) | Ce qu'on en prend |
    |----------------|----------------------------------------|-------------------|
    | Cignoni et al., *Batched Multi Triangulation*, IEEE Visualization 2005, https://vcg.isti.cnr.it/Publications/2005/CGGMPS05 | un graphe de morceaux de surface précalculés, stockés hors de la mémoire centrale, choisis à l'exécution | l'origine publique du graphe à bords communs et de sa résidence par morceaux |
    | Karis, Stubbe, Wihlidal, SIGGRAPH 2021, https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf (relu le 2026-12-14) | bords verrouillés ; dessin logiciel « 3x faster than hardware on average » ; fils persistants « 25% faster on average » ; tangentes non gardées ; 433 × 10⁶ triangles de source, 882 × 10⁶ dans la hiérarchie, 7,67 Go au format de mémoire, 11,4 octets par triangle de source sur disque | les principes publiés ; ses chiffres comme planchers |
    | Spec `geometrie-virtualisee.md` du moteur étudié, §3, §4.1, §7, §10 (relue le 2026-12-14) | pages de flux de 128 Kio, réservoir de 512 par défaut, pages racines (2 048 de 32 Kio d'abord), 128 installations par image, parcours testé contre la pyramide et seconde passe, simplification qui pondère les attributs, index en bandes | les chiffres à battre ; ce qui est à égalité (point 11 bis) |
    | meshoptimizer 1.0 (9 décembre 2025, https://zeux.io/2025/12/09/meshoptimizer-v1/) ; l'en-tête `clusterlod` du dossier `demo` de https://github.com/zeux/meshoptimizer (MIT) | `partition_size` 16, `simplify_ratio` 0,5, `simplify_threshold` 0,85 ; sommets partagés verrouillés par position ; une forêt, un arbre par niveau | étalon (DEC-146), deux points de départ, la forme « un arbre par niveau » |
    | zeux.io, *Billions of triangles in minutes*, 30 septembre 2025, https://zeux.io/2025/09/30/billions-of-triangles-in-minutes/ | Zorah construite en 2 min 35 s sur un Ryzen 7950X ; l'effacement d'un tableau entier par groupe dominait ; trier par taille ; « too many roots » | simplification par région ; tri par taille ; borne des racines |
    | zeux.io, *Billions of triangles redux*, 30 septembre 2026, https://zeux.io/2026/09/30/billions-of-triangles-redux/ (relu le 2026-12-14) | codec de paquets de meshoptimizer 1.1 (avril 2026) : environ 6,5 bits par triangle, « up to 10 GB/s of decoding throughput on one CPU core » ; codec de sommets v1, normalisé en `KHR_meshopt_compression` « in early 2026 » : 31,3 Go pour 63,3 Go bruts ; avec zstd par-dessus : 27,4 Go ; « either decoder is noticeably faster than Zstandard » ; décodage pendant le flux « almost invisible in the profiler » ; erreurs d'attributs bornées : géométrie de 996 à 678 Mo | le codage de disque (point 4.8), la couche générale par-dessus, la borne de l'erreur des normales |
    | zeux.io, *Quantizing tangent frames*, 30 avril 2026, https://zeux.io/2026/04/30/quantizing-tangent-frames/ (relu le 2026-12-14) | `oct11x2+a10`, 32 bits : normale à 0,027° d'erreur moyenne, tangente à 0,091° ; le SNORM de 10 bits (60 bits) : 0,031° et 0,033° ; « The orientation is always either +1 or -1 » ; décodage « ~50 ALU ops » | le repère tangent compact (point 4.2) |
    | NVIDIA, `vk_lod_clusters`, https://github.com/nvpro-samples/vk_lod_clusters, `docs/raster_twopass_culling.md`, `docs/streaming.md` (Apache-2.0, relus le 2026-12-14) | listes de rejet ; flux « at the granularity of geometry groups », demandes pendant le parcours, une par image, retraits par âge, groupe le plus grossier toujours chargé ; groupes compressés (positions et coordonnées « bit-packing », index par `meshopt_encodeMeshlet`, « around 3x »), « decoded back on the CPU … fast enough to sit in the streaming path » | raccourci des racines, listes de rejet, unité « groupe », demande unique, décodage pendant le flux |
    | Kuth et al., *Towards Practical Meshlet Compression*, arXiv 2404.06359, 2024 | bandes généralisées optimales ; « 16:1 compared to the vertex pipeline » ; 15,5 × 10⁶ triangles décodés et tramés en 0,59 ms (RX 7900 XTX) | les bandes à accès direct |
    | AMD, DGF, https://gpuopen.com/learn/amd-dgf-an-open-geometry-compression-standard/ (2025) | blocs de 128 octets de 64 sommets et 64 triangles | étalon du banc |
    | Schütz et al., *CuRast*, arXiv 2604.21749, avril 2026 | tramage logiciel CUDA de « hundreds of millions of triangles » : « 2-5x (unique) or up to 12x (instanced) faster than Vulkan », **sans niveaux de détail** (laissés en « future work ») | le tri des triangles par taille ; aucune comparaison avec le moteur étudié n'en est tirée |
    | Bevy, *Virtual Geometry in Bevy 0.16* (27 mars 2025) et *0.15* (14 novembre 2024), https://jms55.github.io/ | atomiques de texture 64 bits, environ 0,42 ms de mieux ; tramage logiciel sous 64 pixels ; « culling is the biggest bottleneck » ; Vulkan et Metal seulement | tampon contre texture au banc |
    | Apple, *Metal Feature Set Tables*, 23 octobre 2026, https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf | Apple8 : minimum et maximum 64 bits « only on macOS » ; tout dès Apple9 ; progression garantie : Apple11 ; éparses à placement : Metal 4, Apple8 | portes du point 14 |
    | Apple, `MTLIOCommandQueue` et `MTLIOCompressionMethod`, https://developer.apple.com/documentation/metal/mtliocompressionmethod (relus le 2026-12-14 : macOS 13, iOS 16 ; méthodes `lz4`, `lzBitmap`, `lzfse`, `lzma`, `zlib`) | une file qui lit les fichiers et écrit dans les ressources de la carte, avec décompression | le chemin Metal du point 4.8 |
    | Khronos, `VK_EXT_memory_decompression`, https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_memory_decompression.html ; `VK_NV_memory_decompression`, https://docs.vulkan.org/refpages/latest/refpages/source/VK_NV_memory_decompression.html (relus le 2026-12-14) | décompression par la carte, méthode GDeflate 1.0, dont les données sont « streamed in 64 KB blocks » ; l'EXT ratifiée | le chemin Vulkan du point 4.8 |
    | GDeflate : projet de norme à l'IETF (2024), https://www.ietf.org/archive/id/draft-uralsky-gdeflate-00.html ; décodeur de calcul publié, `microsoft/DirectStorage`, dossier `GDeflate/shaders` (`GDeflate.hlsl`, **sous Apache-2.0 d'après son en-tête**, dans un dépôt sous MIT, vérifiés le 2026-12-14), https://github.com/microsoft/DirectStorage/tree/main/GDeflate ; débits sous DirectStorage : 21,67 Go/s (Intel, Arc A770, https://www.intel.com/content/www/us/en/developer/articles/news/directstorage-on-intel-gpus.html), 33,12 Go/s (disque PCIe 5.0, https://www.tomshardware.com/news/nvidia-driver-boosts-gpu-decompression-by-17-percent-on-pcie-50-ssds) | un flux ouvert et un décodeur de calcul portable | les chemins Windows et Vulkan du point 4.8 ; le noyau porté en Slang |
    | Microsoft, *HLSL Shader Model 6.6 : Int64 and Float Atomics*, https://microsoft.github.io/DirectX-Specs/d3d/HLSL_SM_6_6_Int64_and_Float_Atomics.html | 64 bits obligatoires sur tampons bruts ; facultatifs sur ressources typées | ligne Direct3D 12 du point 14 |
    | NVIDIA, *RTX Mega Geometry 2.0* (presse, 2026), https://www.tomshardware.com/pc-components/gpus/nvidias-rtx-mega-geometry-2-0-streams-ray-tracing-geometry-into-vram-on-demand-nanite-inspired-design-drops-detail-instead-of-dropping-out ; Microsoft, aperçu des géométries en paquets et des structures partitionnées (octobre 2026), https://devblogs.microsoft.com/directx/clas-ptlas-preview/ | flux de géométrie de rayons sous budget, détail baissé plutôt que perdu ; reconstruction annoncée « jusqu'à dix fois » plus rapide (source de presse et aperçu, non mesurés ici) | pour P3c et P10 (rayons) |
    | Recherche académique 2024 à 2026 sur les graphes de paquets de triangles | rien de neuf trouvé sur les triangles ; les codecs neufs sont des bibliothèques et des billets (ci-dessus) | — |

11 bis. **Meilleur que l'app de référence, à égalité, ou plus tard : la liste honnête** (précisions du mainteneur du
    2026-12-14 ; G-3 de la quatrième conformité). Rien n'y est affirmé sans source vérifiée ou sans le
    défaut de la spec qui le montre ; les chiffres sont des estimations, à mesurer.

    **Vraiment meilleur que le moteur étudié** (pris maintenant) :

    | Technique | Source | Ce qu'elle gagne | Sur quelles plateformes |
    |-----------|--------|------------------|------------------------|
    | Les grands triangles au circuit sans effet de bord dans le fragment, à côté du tramage logiciel | Apple, WWDC20 session 10602 (un effet de bord dans le fragment « fait revenir au cas sans élimination » des surfaces cachées) ; spec §4.1 point 7 (son chemin matériel écrit par atomique) | images par seconde sur les cartes à tuiles | Apple, Arm, Qualcomm (cartes à tuiles) ; ailleurs, à égalité |
    | Une marge par groupe contre le clignotement, qui garde la couverture exacte ; un fondu par groupe en option | ce design (point 4.3) ; spec : aucun mécanisme lu | beauté (stabilité) | toutes |
    | Une unité de résidence sept à huit fois plus fine (groupe de 16 à 18 Kio contre page de 128 Kio) et un budget qui suit l'écran, racines comprises | spec §3 et §7 | mémoire résidente : **de l'ordre de 50 à 110 Mio de moins, estimé** à 4 112 × 2 658 (50 avec tangentes, 110 sans), place perdue de l'allocateur comprise dans la réserve ; environ 468 de moins à 1 920 × 1 080 ; **si la réserve déborde, soit la règle grandit pour garder l'image et la mémoire est comparée de nouveau (au-dessus de la sienne, c'est une perte en mémoire), soit, au choix `coarsen`, l'image est en deçà de la sienne** ; dans les deux cas, dit et rendu au mainteneur ; le cas : une scène dont le détail utile dépasse notre budget mais tient dans son réservoir ; la mesure qui tranche : les planchers (2) et (4) de `bench-cmp-massive` sur la même trajectoire | toutes |
    | L'anticipation des demandes par le mouvement de la caméra (position et orientation), bornée | spec NAN-F2 (aucune anticipation par défaut) | arrivée du détail | toutes |
    | Une règle de fermeture et des racines dans le budget, sans arrêt | spec NAN-F1 (arrêt fatal à l'épuisement des racines) | robustesse | toutes |
    | Les débordements décidés avant la phase 1, repli par région | spec NAN-F6 (troncature silencieuse) | aucun trou, aucune surface en double | toutes |
    | Le plan B en deux passes de 32 bits | spec §15 (sur Mac, sa géométrie virtualisée exige la génération du M2 et macOS 15) | la géométrie dense sans atomique de 64 bits (M1, iPhone d'Apple8, navigateur) | toutes |
    | Les erreurs en flottants de 32 bits ; une construction bornée en mémoire et déterministe | spec NAN-F10, NAN-F11, INV-7 (« non établi ») | précision du choix aux échelles extrêmes, robustesse | toutes |

    **À égalité** (sa forme, ou une capacité qu'il a déjà ; un meilleur défaut au mieux) :
    - **le disque** : **à égalité visée** (point 4.8 : de 10,5 à 11 octets par triangle de source au
      format par défaut, de 9,4 à 10,0 sans tangentes, estimés avant couche générale, contre ses 11,4 couche
      comprise, sur une part supposée des écarts ; strictement moins avec la couche générale et son
      dictionnaire, à mesurer) ; il passe dans la table du dessus seulement si `bench/geometrie-compacte` et le
      plancher (3) de `bench-cmp-massive` le montrent ;
    - **les tangentes** : il les garde en option (jusqu'à 12 bits, 7 par défaut, spec §7) ; nous, par
      défaut, sur un repère compact à 12 bits d'angle (zeux.io, avril 2026) : un meilleur défaut, pas une
      capacité qu'il n'a pas ;
    - **la décompression par le système ou par la carte** : il se sert du décompresseur matériel des
      consoles (Karis 2021) et transcode la géométrie sur la carte ; nos chemins par plateforme (point 4.8)
      l'égalent, sans gain montré ;
    - le tramage logiciel des triangles minuscules (Karis 2021 ; *CuRast* compare au tramage de Vulkan
      sans niveaux de détail, pas à lui) ;
    - la seconde passe d'occlusion et les listes de rejet (spec §4.1 point 6) ;
    - les index en bandes (spec §4.1 point 6, §7), et la topologie de disque visée à 5 bits par triangle
      (la sienne, Karis 2021) ;
    - l'erreur qui compte les normales (spec §4.1 point 4), bornée par la taille des triangles (lui : par
      leur aire cumulée, zeux.io 2026) ;
    - la hiérarchie à bords verrouillés et à erreur monotone ;
    - les fils persistants (lui aussi sur PC ; nous, sûrs partout par l'attente bornée, choisis par la
      mesure) et les arbres de 32 enfants (un gain possible en tours, à mesurer).

    **Ce qui n'est pas une technique** : le temps de construction, la mémoire, le disque, l'arrivée du
    détail sont des **planchers mesurés** de `bench-cmp-massive`, pas des gains affirmés.

    **Plus tard** : une erreur qui tient compte de la silhouette (Surace et al., Eurographics 2023,
    trouvée par la recherche, **non relue**) ; le transcodage par la carte comme chemin par défaut, et les
    ressources éparses (P10) ; les structures de rayons par paquet (P3c, P10).

12. **Essais et bancs** (lignes neuves du §12). Les essais sont aux lignes des lots du point 10.
    `cut_covers_each_surface_once` compare à une coupe de référence calculée par le processeur, **dans les
    essais seulement**. **Bancs** :
    - `bench/geometrie-hierarchie` : construction, contre `clusterlod` ;
    - `bench/geometrie-compacte` : octets en mémoire et sur disque, en 16 et 10 bits, contre le §3.7, les
      bandes optimales, DGF et les codecs de meshoptimizer 1.1 ; débit de décodage par cœur ;
    - `bench/prep-tramage-micro` : circuit contre calcul ;
    - `bench/rendu-dense` (neuf), **sur chaque plateforme disponible** (la machine de mesure d'abord ; les
      autres dès qu'une machine les mesure, DEC-148) : temps de la carte par passe ; tours, arité,
      regroupement ; par tours contre fils persistants (permis partout, sauf sous WebGPU) ; listes de rejet avec et sans,
      part employée ; format contre §3.7 et option à 10 bits ; coût de lecture par chemin de tramage ;
      triangles tramés contre le choix objet par objet ; effacement ; lecture double ; marge ; **résidence** :
      mémoire résidente en fonction de la règle par pixel et de `normal_error_weight`, octets lus,
      **vitesse d'arrivée du détail** après des sauts, avec et sans anticipation, débit par chemin de
      lecture ; **fidélité** : écart FLIP (Andersson et al., NVIDIA, 2020, outil du banc, licence lue au
      lot) à la référence unique, stabilité sous la mire `fine-detail-flicker`, fondu avec et sans ;
    - `bench/cmp-geometrie-massive` : CMP-2, comparé au moteur étudié (point 10).

13. **Les seize défauts.**

    | # | S'applique ? | Réponse de l'amendement | Vérification |
    |---|:---:|---|---|
    | D1 | oui | tableaux `Pod` indexés, aucun objet par groupe ni par nœud, le maillage par sa poignée | revue ; contrôle de conformité ; `stale_view_id_is_refused` |
    | D2 | oui | construction des groupes en parallèle, posée dans un ordre fixé par le contenu ; lectures et décodage en parallèle sur la famille de service | `hierarchy_build_is_deterministic` ; `bench/geometrie-hierarchie` |
    | D3 | oui | rien n'est lu de la carte dans l'image : demandes, âges et compteurs lus des images plus tard ; tours connus du processeur ; débordements traités par la carte | `render_image_never_waits_on_the_gpu` avec un maillage à hiérarchie |
    | D4 | oui | files, listes, réserve de blocs et plan logiciel dimensionnés au point de service ; construction, lecture et décodage hors de l'image, sous leurs budgets | `image_allocates_nothing_once_warm` (blocs qui arrivent) ; `build_stays_under_its_budget` |
    | D5 | oui | `MeshletGroup`, `TreeNode` générés d'une source Slang ; une seule bibliothèque de lecture | `shared_structs_match_their_slang_source` ; `compact_reader_matches_the_reference_decoder` |
    | D6 | oui | douze recettes de calcul de plus (parcours par tours et persistant, coupe, `dense_settle`, demandes, rejets, tramage logiciel, plan B, décodage, recopie des sommets nommés, GDeflate, diagnostic), déclarées au chargement, sans variante par matière ni par maillage | `render_creates_no_pipeline_after_load` |
    | D7 | oui | tout sur la carte ; lancements par vue **bornés par la profondeur** des arbres résidents (par tours), ou un seul plus le relais (persistants), plus un nombre fixe de passes | `draw_count_does_not_grow_with_the_scene`, lancements compris |
    | D8 | oui | toutes les passes déclarées au graphe | validation du graphe ; `split_writes_match_packed` (faute posée sans barrière) |
    | D9 | non | sans objet : aucun script | — |
    | D10 | oui | un réglage reconstruit en fond ; `render.mesh.rebuild` ; conteneur adressé par le contenu ; shaders à chaud | `mesh_reregistered_replaces_in_place` étendu ; `container_is_content_addressed` |
    | D11 | oui | une construction ou une lecture qui échoue laisse plus grossier, dit ; jamais un arrêt | `failed_hierarchy_keeps_the_mesh_drawn` ; `missing_group_shows_coarser_never_a_hole` |
    | D12 | oui | sphères et sommets relatifs à la caméra en deux flottants ; la grille jamais relevée par un grand paquet | `soft_raster_is_millimetric_far_from_origin` ; `wide_span_meshlet_keeps_the_grid` |
    | D13 | oui | lectures asynchrones par chemin de plateforme ; blocs **décodés hors de l'image** sur les tâches de fond, ou par le système, ou par la carte (sur la file de calcul asynchrone là où elle est accordée, sinon une passe déclarée, son temps compté dans C-10), écrits droit dans l'anneau d'envoi ; installations au point de service | `reads_never_run_in_the_image` ; `every_stream_path_decodes_the_same_bytes` |
    | D14 | oui | aucune crate neuve, aucun générique public | C-1 |
    | D15 | oui | caméra lue à son adresse par les passes neuves ; aucun pic à l'arrivée d'un bloc (budget de temps du flux, réenregistrement en fond) | `camera_is_read_by_address_in_every_pass` ; `bench/latence` ; C-6 pendant l'arrivée du détail |
    | D16 | oui | scène et caméra immobiles : aucune passe ; l'interrupteur se réveille une fois à l'arrivée d'un bloc (fait « version de la résidence ») et pendant un fondu ; aucune lecture sans demande | `still_view_submits_none_of_its_passes` ; `arriving_block_wakes_a_still_view_once` ; `bench/scene-immobile-gpu` |

    **Défauts de la spec `geometrie-virtualisee.md`** : NAN-F1 : racines dans le budget, refus par code ;
    NAN-F2 : anticipation par la marge et le mouvement ; NAN-F3 : budget de temps, lectures parallèles,
    aucune allocation par bloc dans l'image ; NAN-F4 : D16 ; NAN-F5, NAN-F9 : recettes fixes, deux chemins
    de tramage ; NAN-F6 : `dense_settle`, régions grossières, compteurs ; NAN-F7 : un paquet, jamais
    l'objet ; NAN-F8 : aucun seuil relevé par la charge, un budget trop petit montre plus grossier, dit ;
    NAN-F10 : 32 bits ; NAN-F11 : budget de construction ; NAN-F12 à F14 : P10. **Exigences** : EX-1
    (point 4.1), EX-2 (limites dites, refus par code), EX-3 (`render.mesh.get`), EX-4 (point 4.3), EX-5
    (point 4.5), EX-6 (`micro_raster`), EX-7 (aucun shader de maillage requis, aucune attente entre
    groupes sans garantie), EX-8 (points 4.7 et 4.8), EX-9 (points 4.5, 4.7, 4.9), EX-10 (D16), EX-11
    (recettes au chargement), EX-14 (vues d'ombre de P3c), EX-15 (point 15) ; EX-12, EX-13, EX-16 à EX-19 :
    P10. **Questions** : Q-1 (bancs), Q-2 (point 4.7), Q-3 (mètre en 32 bits), Q-4 (point 4.4), Q-5 (point
    4.6), Q-6 (D16), Q-7 (demandes de la carte après l'occlusion plus anticipation), Q-8 (point 4.8 : codage
    sur disque, décodage pendant le flux, décompression par le système ou la carte selon la plateforme),
    Q-9, Q-12, Q-14, Q-15 ; Q-10, Q-11, Q-13, Q-16, Q-17 : P10.

14. **Les chemins, plateforme par plateforme** (DEC-148, DEC-142 ; précision du mainteneur : tous les OS).
    Aucune fonction n'est absente : chaque manque est bloqué et dit (`render.status`, `PathState`), et un
    repli tourne toujours. La machine de mesure n'est jamais le cas général ; les chiffres de cet
    amendement sont des estimations valables pour toutes les plateformes, sauf ceux qui nomment un
    exemple (l'écran, la bande passante), et les mesures du banc vaudront pour leur seule machine.

    | Capacité demandée | Windows (D3D12) | Linux et Android (Vulkan) | macOS, iOS, iPadOS (Metal) | Xbox, PlayStation et autres consoles | Export web (WebGPU) | Repli | État |
    |-------------------|-------------------------|---------------------------|------------------------------|-------------|---------------------|-------|------|
    | parcours par tours | oui | oui | oui | kit | oui | — | Metal : à mesurer ici ; autres : conçus |
    | parcours par fils persistants | permis, attente bornée, barrières du producteur et du lecteur ; la garantie, lue si la demande (c) aboutit, lève la borne | permis (le modèle mémoire et sa portée appareil sont requis par Vulkan 1.3, le plancher de `gpu.md`) | permis si le langage lu est MSL 3.2 ou plus (macOS 15, iOS 18) **et** la carte une carte d'Apple ; sinon, par tours (Mac à carte séparée) ; garantie lue dès Apple11 | kit | **par tours seulement** (atomiques relâchés, aucune barrière de portée appareil) | par tours (relais à la fin de chaque lancement) | écrit partout ; choisi carte par carte par la mesure |
    | arité lue de la largeur SIMD (G-R1) | largeur des vagues | taille de sous-groupe | largeur d'exécution | kit | sous-groupes si accordés | le réglage | conçu |
    | lecture du format (opérations de bits) | `countbits`, `firstbithigh` | `bitCount`, `findMSB` | `popcount`, `clz` | kit | `countOneBits`, `firstLeadingBit` | format du §3.7 | Metal : à mesurer ici |
    | lecture du disque | DirectStorage (demande (b)) | `io_uring` (Linux) ; lecture asynchrone du système (Android) | `MTLIOCommandQueue` (demande (a)) | kit (DirectStorage et décompresseur matériel sur Xbox) | lecture du navigateur | tâches bloquantes de la famille de service, puis `t3dd_io` | repli : écrit partout ; chemins natifs : conçus, demandes (a) et (b) |
    | couche générale décompressée par le système ou la carte | **après `flux-gdeflate`**, GDeflate par DirectStorage (demande (b)) | **après `flux-gdeflate`**, `VK_EXT_memory_decompression` ou `VK_NV_memory_decompression`, sinon le noyau GDeflate publié (Apache-2.0) porté en Slang (demande (b)) | la file de Metal, sur **sa variante du conteneur** (`lz4`, `lzBitmap`) | décompresseur matériel de la console | — | décodée sur les tâches de fond | conçus ; macOS : à mesurer ici |
    | codage de disque | sur la carte (`dense_decode.slang`) quand la couche y est décodée, sinon tâches de fond | idem | tâches de fond (mémoire unifiée), ou la carte | selon le kit | tâches de fond | tâches de fond | écrit partout ; temps de carte compté |
    | ressources éparses | réservées, liées par tuiles | liaison éparse, lue | à placement, Metal 4, Apple8 et plus | kit | absent | réserve de blocs sous-allouée sans miroir (point 4.7) | P10 ; la réserve sous-allouée est le chemin de P3 partout |
    | dessin logiciel par atomique de 64 bits | modèle 6.6 : tampons bruts ; textures typées si accordées | `shaderBufferInt64Atomics` ; images par `VK_EXT_shader_image_atomic_int64` (`shaderImageInt64Atomics`), lus | Apple8 macOS : minimum et maximum ; Apple9 et plus : partout | kit | absent | plan B en deux passes de 32 bits, ou circuit seul | Metal macOS : à mesurer ici ; iOS d'Apple8 : plan B ; autres : conçus |
    | plan B en deux passes de 32 bits | oui | oui | oui | kit | oui | circuit seul | essayé sur la référence |
    | mémoire partagée ou séparée pour l'envoi des blocs | selon l'adaptateur | type lu | partagée sur les puces d'Apple | kit | non | copie au point de service | partagée : mesurée ici ; séparée : conçue |

    **Les demandes à `gpu.md`** (leurs numéros accordés à la fusion par l'agent qui conduit ; leur texte) :
    - **(a) La file d'entrées-sorties de Metal dans la frontière** : ouvrir un fichier écrit par le
      contexte de compression de Metal (`MTLIOCompressionContext`, son propre format, par morceaux, méthodes
      `lz4` et `lzBitmap` au moins), y lire une plage vers un tampon de la carte par une file
      `MTLIOCommandQueue`, et rendre la fin de la lecture par une valeur que le point de service lit sans
      attendre ; écrire ces fichiers depuis la construction ; un lot de frontière (DEC-242), dossier de
      l'`unsafe` fait.
    - **(b) La lecture avec décompression par la carte** : sous Direct3D 12, DirectStorage (file, requêtes
      vers un tampon, GDeflate par la carte, fin signalée sans attente) ; sous Vulkan,
      `VK_EXT_memory_decompression` et `VK_NV_memory_decompression` lues comme capacités, et leur
      commande enregistrée dans une bande ; chacune bloquée et dite sans sa capacité.
    - **(c), facultative : la garantie de progression des fils** lue par fabricant et pilote sous
      Direct3D 12 et Vulkan, là où il la documente ; elle ne sert qu'à lever la borne d'attente des fils
      persistants, qui sont sûrs sans elle.
    - **(d) Une réserve à plages sans miroir** (f-5) : un tampon de la carte sous-alloué par l'allocateur à
      deux niveaux de §3.8, qui rend seulement des décalages, **sans copie gardée sur le processeur et sans
      envoi par différences ni de zéros** ; l'écriture se fait par une tranche de l'anneau copiée vers la
      plage, ou par la carte ; le nombre de sous-classes par octave en paramètre de la réserve (de 0 à 4,
      aujourd'hui la constante `SUBDIVISION_BITS = 4`), donné par son propriétaire (ici
      `render.dense.block_fineness_log2`) ; la place libre, la plus grande plage libre et la place perdue
      à l'arrondi du pas de copie, lues, pour que la fragmentation se compte.
    Chacune s'écrit en amendement de `gpu.md`, validé par l'agent qui conduit (DEC-233) ; sans elle, son
    chemin est bloqué et dit, et le repli tourne.
    **L'amendement de `core.md`** (le module connu ; numéro accordé à la fusion) : « la table des modules
    connus (§3.2) gagne `render_dense`, sous-module de `render`, pris par défaut dans les hôtes « jeu » et
    « éditeur », jamais par l'hôte « serveur » ; non pris, son code n'est pas dans le jeu livré ».

15. **Surface de commande** (lignes du §9).

    | Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
    |---------------------|-----------|----------|-------|:---:|-----------------|
    | ✎ `render.mesh.get` | `mesh` | **en plus** : la hiérarchie (niveaux, groupes, paquets, nœuds, profondeur, octets par triangle de source en mémoire et sur disque, racines, groupes résidents, groupes calés, temps de construction, conteneur), ou pourquoi il n'y en a pas | lecture | non | — |
    | ✎ `render.scene.get` | `device?` | **en plus** : mémoire résidente des maillages à hiérarchie (racines, blocs, place perdue, tableaux), le budget et sa règle, temps de flux par image, chemin de lecture pris, demandes pendantes, bits de la vue | lecture | non | — |
    | ⊕ `render.mesh.rebuild` (`render_dense`) | `mesh` | numéro de la construction | reconstruit en fond ; l'ancien reste dessiné jusqu'au point de service qui pose le neuf | non | `render.mesh_ready`, `render.mesh_failed` |
    | ✎ `render.cull.stats` | `view?`, `images?` | **en plus** : tours, nœuds par tour, rejets, groupes à affiner, paquets de la coupe, paquets et triangles par voie, pixels du dessin logiciel, débordements par cause, régions grossières, instances en racines seules, groupes plus grossiers faute de résidence | lecture | non | — |
    | ✎ `render.debug.view` (`render_diag`) | `mode` | **en plus** : `meshlets` (les paquets de la coupe pour un maillage à hiérarchie), `meshlet_groups`, `cut_level`, `residency`, `raster_path` | une passe de diagnostic | non | — |
    | ✎ `render.policy.list`, `render.policy.set`, `render.policy.measure` | `key` | **en plus** : `micro_raster`, `soft_clear`, `traversal`, `traversal_occlusion`, `disk_codec` | comme au §9 | non | `render.policy_measured` |
    | ✎ `render.status` | — | **en plus** : `render_dense` pris ou non, chaque chemin du point 14 et sa raison | lecture | non | — |

    **Événement neuf** : `render.mesh_trimmed`, avec sa cause (`budget_full` : le budget est plein de blocs récents ; `discrete_chain` : un maillage sur sa chaîne discrète n'a que ses niveaux grossiers ; f-d). **Code neuf** : `geometry.build_over_budget`. Rien n'est
    accessible seulement par l'interface.

16. **C-10 et C-11.** **C-10** : le coût de la géométrie suit les pixels, plus la taille de la source ;
    les triangles minuscules passent par le calcul là où il gagne ; sur les cartes à tuiles, les grands
    gardent l'élimination des surfaces cachées ; une vue immobile ne coûte rien. Mesuré par
    `bench-cmp-massive` ; tout chiffre ci-dessus est un ordre de grandeur jusqu'à lui. **Mémoire résidente,
    disque, temps de construction, arrivée du détail** : des planchers de `bench-cmp-massive`. **C-11** :
    normales et coordonnées de 16 bits, tangentes gardées, marge, jamais un trou, précision au millimètre ;
    l'image **strictement plus fidèle** à la référence unique est un plancher de `bench-cmp-massive` ; C-11
    au sens de `docs/regles/05` reste « non mesuré » en P3 (DEC-074).

17. **Alternatives rejetées.**

    | Alternative | Pourquoi non |
    |-------------|--------------|
    | Avancer tout P10 | rien d'autre n'est nécessaire aux planchers de CMP-2 ; des mois de plus |
    | Garder le détail objet par objet seulement | perd sur « énorme maillage » ; refusé par DEC-319 |
    | Tout garder résident | 2,5 à 5 fois sa mémoire résidente |
    | Écrire les demandes pendant le parcours, avant l'occlusion | la mémoire suivrait les couches cachées : de 0,4 à 2,7 Gio (point 4.7) |
    | Un budget fixe tiré de l'écran de la machine de mesure | DEC-148 : la mémoire doit suivre l'écran lu |
    | Un format de fichier propre, sans compression | engagerait P4 contre T-IO-6 et resterait 1,6 fois son disque |
    | Le format en mémoire tel quel sur disque, sous une couche générale | des champs qui ne tombent pas sur l'octet desservent la couche ; d'où des flux alignés et rangés par sorte |
    | Prendre les codecs de meshoptimizer ou le kit DGF comme dépendance | DEC-146 ; ils restent les étalons, leurs idées sont prises dans notre codage |
    | Tenir la mémoire par un format à 10 bits | moins fidèle que le format validé ; « la beauté prime » ; option mesurée |
    | Un seul chemin de lecture (la file de Metal) | précision du mainteneur : tous les OS ; chaque plateforme a le sien, et le repli |
    | Une résidence par niveau entier | la vue n'en voit qu'une part |
    | Un arbre de quatre enfants par niveau, puis un arbre d'arbres | sa forme, et celle que Trillion3D tient de lui (classe 1) ; plus de tours |
    | Un seul arbre sur tous les niveaux | l'élagage par l'erreur ne coupe presque plus |
    | Fils persistants sans borne d'attente | sans garantie de progression, un groupe peut attendre sans fin un autre ; l'attente bornée et le relais à la forme par tours les rendent sûrs partout (Sorensen et al. 2016) |
    | Des blocs fixes de 64 Kio mêlant plusieurs groupes (T-IO-6 à la lettre) | la résidence retombe au grain du bloc, ou les lectures se multiplient par 4 à 5 ; un bloc par groupe, l'écart dit au §13.1 |
    | zstd par sa bibliothèque C | « Tout en Rust » ; `ruzstd` décode en Rust ; à défaut d'un codeur assez serré, LZ4 ou rien |
    | « Racines seules » pour toute l'instance au premier débordement | toute l'image grossière pendant une image ; le repli par région, et des capacités dimensionnées à l'enregistrement |
    | Écrêter les files qui débordent (la forme de `vk_lod_clusters`) | une surface en double ou perdue |
    | Lire la décision dans la couche en cours d'écriture | dépendrait de l'ordre des passes |
    | Le circuit qui écrit la visibilité par atomique dans le fragment | coupe l'élimination des surfaces cachées des cartes à tuiles |
    | Le plan B en une passe, ou sans remise à 0 | une course, ou une charge laissée à la profondeur d'une autre |
    | Les shaders de maillage pour les triangles minuscules | le circuit et le tampon de la tuile restent le goulot |
    | Une crate `t3dd_virtual_geometry` dès maintenant | son design n'existe pas |
    | Mettre la hiérarchie avant `rendu-L1` | au moins sept lots de plus avant la première image |

18. **Notions tirées de Trillion3D, export web, dans l'éditeur.**
    - **Trillion3D** : **retenu**, classe 3 : le plus grand axe (D-5), l'erreur monotone et les parties
      minces (D-3, D-4), la résidence fermée (D-11, ici par groupe), les listes à marge (D-13), le codec de
      pages à références entre paquets (ici dans un groupe), le lot d'installation (D-10, ici sous un budget
      de temps). **Plus tard** : le bord de coupe verrouillé (D-1) pour les tuiles de P6c et les pièces de
      P4. **Non repris**, classe 1 : la forme de sa hiérarchie, son arbre à quatre enfants, le seuil de 32
      pixels, son simplificateur, la pression du réservoir, les noms et défauts de ses précisions.
      **Indices**, classe 2 : ses groupes de 8 à 32 paquets, son seuil d'un pixel, son éviction par dernier
      usage.
    - **Export web** : hiérarchie, format, résidence, coupe et codage de disque **gardés** (calcul WebGPU,
      décodage par le processeur) ; dessin logiciel **réduit** au plan B ou au circuit seul.
    - **Dans l'éditeur** : le menu de diagnostic gagne « paquets de la coupe », « groupes de paquets »,
      « niveau de la coupe », « résidence », « voie de tramage » ; le panneau « Rendu » gagne les compteurs,
      la mémoire résidente et sa règle, le chemin de lecture, et, pour un maillage, sa hiérarchie, sa
      mémoire, son disque et le bouton « reconstruire » ; lot `editeur-rendu-diagnostic` ; rien que des
      commandes du point 15.

19. **Ce qui n'a pas pu être vérifié, et les questions.**
    - **Non vérifié** : le débit du circuit pour des triangles d'un pixel (aucun chiffre public) ; la règle
      de couverture des bords sous Metal ; que Slang compile un maximum atomique de 64 bits vers Metal
      (vérifié par `bench-prep-tramage-micro`) ; les mesures du moteur étudié sur CMP-2 (mémoire résidente,
      disque, construction, arrivée du détail : au mainteneur, au lot `bench-cmp-massive`) ; le coût de
      lecture du format sur la carte ; la taille réelle des bandes de l'ordonnanceur glouton et de notre
      codage de disque ; la licence exacte du kit DGF et de FLIP (outils du banc) ; le flux de Bevy (non
      décrit dans ce qui a été lu) ; Surace et al. 2023 (non relu) ; le débit du noyau GDeflate porté en
      Slang, et sur quelles cartes `VK_EXT_memory_decompression` existe.
    - **Brevets** : `etude-brevets-rendu.md` ne relève rien sur ces sujets ; ce n'est pas une preuve
      d'absence : la recherche de brevets est une condition des lots sur la carte.
    - **Pour le lecteur de specs** (f-12) : `geometrie-virtualisee.md` §2 dit « erreur géométrique » quand
      §4.1 point 4 dit l'erreur pondérée par les attributs ; à corriger.
    - **`docs/specs/A-FAIRE-DANS-L-ORDRE.md`** : remis comme sur `develop` (f-h) ; l'agent qui conduit écrit l'état.
    - **Le codeur de `ruzstd`** : ses niveaux et son taux sont à vérifier au lot ; le chiffre de décodage
      de `lz4_flex` et `ruzstd` sur nos blocs n'est pas publié : mesuré par `bench/geometrie-compacte`.
    - **La part retirée par les écarts** sur des sommets déjà quantifiés (30 à 40 % supposés) n'a aucune
      source : c'est elle qui fait du disque un « strictement moins » ou une égalité.
    - **Questions, tranchées par l'agent qui conduit le 2026-12-14 (DEC-090)** : (1) la mémoire de CMP-2 :
      sans objet, la résidence et le codage de disque sont avancés ; (2) le maillage de la scène : une
      recette à graine fixe qui imite une numérisation, exportée en glTF ; (3) une recherche de brevets
      avant le code des lots sur la carte ; (4) `render_dense` pris par défaut ; (5) la part du chargement
      par pages, le format en 16 bits, la référence unique d'image (seconde conformité) ; (6) les
      demandes après l'occlusion, les listes de rejet par défaut, la compression sur disque avancée, la
      liste honnête du point 11 bis, le budget par pixel, le repère tangent compact, les fils persistants
      écrits et bloqués (troisième conformité) ; (7) un bloc par groupe, de taille variable ; des dépendances de compression en Rust pur, `lz4_flex` et `ruzstd` ; les fils persistants permis partout par l'attente bornée ; le disque visé strictement sous le sien, écrit « à égalité visée, à mesurer » tant qu'aucun banc ne le montre (quatrième conformité) ; (8) la réserve sans miroir, sous-allouée par l'allocateur de `gpu.md` (cinquième et sixième conformités) ; **le défaut `grow` de `render.dense.resident_overflow`** : garder l'image plutôt que le budget quand la réserve déborde, la réserve grandissant par pages jusqu'au budget de `gpu.md` ; c'est un choix entre la mémoire et l'image, qui revient au mainteneur s'il le veut autrement (septième conformité).

20. **Les lignes du design à porter à la validation** (⊕ ligne neuve, ✎ ligne changée).
    - **Résumé pour le mainteneur**, dernier paragraphe : « la perte prévue sur la scène « énorme maillage »
      de CMP-2 avant P10 (question 8, écart à DEC-069) » se lit « la question 8 tranchée (b) par le
      mainteneur (DEC-319) : la géométrie dense avancée, amendement 3 ».
    - **§1, non-objectifs** ✎ : « La géométrie virtualisée (hiérarchie continue de paquets, tramage logiciel,
      pages) | P10 » se lit « Le transcodage des pages par la carte comme chemin par défaut, les ressources
      éparses, les ombres virtuelles, les rayons sur la coupe, les cas difficiles | P10 ; la hiérarchie à
      l'image, son format, sa résidence, son disque compressé et le tramage logiciel sont avancés
      (amendement 3, `render_dense`) ».
    - **§3.2** ⊕ : la ligne `render_dense`.
    - **§3.7** ✎ : « La hiérarchie de paquets, construite hors ligne … **rien ne s'en sert à l'image en P3** »
      se lit « La hiérarchie de paquets (lot `geometrie-hierarchie`), servie à l'image par `render_dense`,
      dans le format de l'amendement 3 » ; « groupe, page (réservés à P10 ; zéro en P3) » se lit « groupe (0
      hors hiérarchie ; le groupe dont le paquet est un enfant, `NO_GROUP` pour une racine), page (réservé à
      P10) » ; « borne de déplacement (demi-flottant, …) et réserve » se lit « borne de déplacement, les
      trois largeurs de position du format de l'amendement 3 (bits 16 à 30) et un bit de réserve ».
    - **§3.10**, « Le piège pour P10 » ✎ : se lit « la phase 1 garde des bits par paquet et par groupe ; la
      pyramide d'avant ne sert qu'aux listes de rejet (amendement 3, point 4.5) ».
    - **§3.12**, « Grain » ✎ : « l'instance pour un maillage sans hiérarchie ; le groupe de paquets pour un
      maillage à hiérarchie (amendement 3) ».
    - **§3.21**, ligne « Géométrie virtualisée (P10) » ✎ : « … ; la hiérarchie, son format, sa résidence, son
      disque compressé, la coupe et le tramage logiciel avancés par l'amendement 3 ».
    - **§3.22** ⊕ : les lignes du point 14.
    - **§4** ✎ : l'esquisse du point 4.1 remplace la ligne `build_cluster_hierarchy` (renommée
      `build_meshlet_hierarchy`, son résultat `MeshletHierarchy` ; « offline only, unused at the image in
      P3 » disparaît).
    - **§6** ⊕ : les lignes du point 9.
    - **§8** ⊕ : « T-RND-6 géométrie virtualisée | SHOULD (P10) | oui, avancée pour sa part (DEC-319) |
      amendement 3 | à mesurer ici (`bench/rendu-dense`, `bench-cmp-massive`) » ; T-IO-6 et T-IO-9 :
      « appliquées pour la géométrie dense dès P3 (amendement 3, point 4.8) » ; la ligne de Karis 2021 ✎ :
      « avancé (amendement 3) » ; **état de l'art** ⊕ : les lignes du point 11.
    - **§9** ⊕ ✎ : les lignes des points 8 et 15 ; la table des constantes gagne `NO_GROUP`.
    - **§12** ⊕ : le point 12 ; ✎ l'essai `cluster_hierarchy_matches_its_reference` devient
      `meshlet_hierarchy_matches_its_reference` (f-5).
    - **§13.1** ✎ : la ligne « Écart à DEC-069 sur CMP-2 » se lit « fermé par DEC-319 et l'amendement 3 ;
      tenu ou manqué selon les planchers de `bench-cmp-massive` » ; ⊕ « le conteneur de la géométrie dense
      range un bloc de taille variable par groupe, et non des blocs fixes de 64 Kio (T-IO-6) : pour une
      résidence fine (amendement 3, point 4.8) » ; ⊕ « sous Apple, une variante de plateforme du conteneur
      dans le format de la file d'entrées-sorties de Metal, et deux choix de couche hors de la liste de
      T-IO-6 » ; ⊕ « deux dépendances hors de la stack, `lz4_flex` et `ruzstd`, en Rust pur, MIT, sans
      dépendance tirée, codecs que T-IO-6 nomme déjà ».
    - **Texte de la décision à inscrire dans `decisions.md`** (M-6 ; l'agent qui conduit l'inscrit à la
      validation) : « T-IO-6, géométrie dense (`renderer.md` amendement 3) : le conteneur range **un bloc
      de taille variable par groupe de paquets**, et non des blocs fixes de 64 Kio, pour une résidence au
      grain du groupe (16 à 18 Kio) ; un bloc de plus de 64 Kio n'est coupé que pour la couche générale.
      Sous Apple, une **variante de plateforme** du conteneur est écrite dans le format de la file
      d'entrées-sorties de Metal (morceaux de `render.dense.metal_chunk_kib`, méthodes `lz4` et
      `lzBitmap`, hors de la liste de T-IO-6). Le sommaire et les blocs de géométrie restent les mêmes
      partout. »
    - **§13.2** ✎ : la ligne CMP-2 se lit « ce qui le lève : l'amendement 3 ; restent à mesurer le coût de
      lecture du format, la vitesse d'arrivée du détail et le débit de chaque chemin de lecture ».
    - **§13.4**, question 8 ✎ : « **Le mainteneur a pris (b) le 2026-12-14 (DEC-319)** : amendement 3 ».
    - **§13.6** ⊕ : les demandes (a), (b) et (c) à `gpu.md` et l'amendement de `core.md` (point 14).
    - **§10** ⊕ : `lz4_flex` 0.14.2 (MIT ; options `std`, `safe-encode`, `safe-decode`, `checked-decode`, sans les options par défaut) et `ruzstd` 0.9.1 (MIT ; option `std`, sans les options par défaut), dépendances de `t3dd_renderer`, aucune dépendance tirée (lues le 2026-12-14).
    - **§14** ⊕ ✎ : les lignes du point 10 et du point 10 bis ; **§14.1**, « Après l'image » ✎ (phrase que
      l'amendement 4 ne touche pas) : « `bench-rendu` et `bench-cmp` pour la comparaison chiffrée » se lit
      « `bench-rendu`, `bench-cmp` (CMP-1) et, après `rendu-hierarchie`, `rendu-flux-geometrie`,
      `rendu-tramage-micro` et `geometrie-compacte`, `bench-cmp-massive` (CMP-2) » ; aucune autre ligne du
      §14.1.

