# renderer — amendements 4
Index : [renderer.md](../renderer.md)

   4.9. **La première construction et le repli sur la chaîne discrète** (M-5). **Pendant la première
   construction** d'un maillage (cache vide), ses instances ne se dessinent pas (règle du §3.7),
   comptées (`render.mesh.pending`), et l'éditeur dit « en construction » avec l'avancement ; le
   conteneur adressé par le contenu fait que cela n'arrive qu'une fois par contenu et réglages ; à
   10⁸ triangles, de l'ordre de la dizaine de secondes à quelques dizaines (estimé, mesuré par
   `bench/geometrie-hierarchie`). **Un très gros maillage qui retombe sur sa chaîne discrète**
   (`geometry.build_over_budget`, module éteint en marche) **reste sous le budget résident** : seuls ses
   niveaux les plus grossiers qui tiennent sont envoyés, compté et dit (`render.mesh_trimmed`, cause `discrete_chain`) ; sa
   chaîne entière au format du §3.7 coûterait de l'ordre de 1,8 Gio pour 10⁸ triangles, plus que la
   mémoire du moteur étudié.

5. **Ce qui reste à P10, sans retrait (DEC-264).** `geometrie-virtualisee.md` (P10) part de cet
   amendement et garde :
   - le **transcodage des pages par la carte comme chemin par défaut** sur toutes les API (le point 4.8 en
     écrit déjà les chemins là où l'API le porte) ; les **ressources éparses** : à placement sous Metal 4
     (Apple8 et plus), réservées et liées par tuiles sous Direct3D 12, liaison éparse sous Vulkan (ses
     capacités lues), le kit des consoles ; la crate `t3dd_virtual_geometry` du brief de P10 reste prévue ;
   - les **ombres virtuelles** ; les ombres classiques de P3c profitent déjà de la coupe (EX-14) ;
   - les **rayons sur la coupe** (EX-13, EX-18, Q-11, Q-17, NAN-F13) ;
   - les **cas difficiles** : feuillage, objets animés et leurs formes (EX-16, EX-17, Q-13, Q-16,
     NAN-F12), relief ajouté (EX-19, NAN-F14) ;
   - les **matières programmables** au dessin logiciel (EX-12, Q-10) : d'ici là, un paquet d'une partie
     découpée ou déformée va au circuit, compté ; un seul paquet, jamais tout l'objet (NAN-F7) ;
   - plusieurs cartes ;
   - la mesure de CMP-2 « avec géométrie virtualisée des deux côtés » et image complète que demande le
     brief de P10 (rendue possible dès P3).
   Le brief de P10 et le plan sont à mettre à jour par l'agent qui conduit.

6. **L'ordre face au chemin de la première image 3D. La recommandation est tenable.** Le chemin
   (`frame-canaux-modules` → `rendu-L1`, avec `metal-dessin` et les lots du §14.1) **ne gagne aucun
   lot** : (1) l'en-tête ne change pas de taille, `group` reste 0 hors hiérarchie, le format du point
   4.2 ne vaut que pour les maillages à hiérarchie : `rendu-L1` n'a rien à réécrire ; (2) les parts de
   la carte dépendent de ce que `rendu-L1` n'a pas (`rendu-L2`, `rendu-occlusion`, `rendu-niveaux`,
   `rendu-chemins`) : les mettre avant la première image la retarderait d'au moins sept lots, plus
   `noyaux-L1` ; (3) la part du processeur (`geometrie-niveaux`, `geometrie-hierarchie`,
   `geometrie-compacte`) vit dans une crate pure : elle part **en parallèle**, dès qu'une place est libre
   selon DEC-266. **Cet amendement n'est pas un des amendements de ce design qui précèdent `rendu-L1`** :
   le compte de l'amendement 4 (`design/amendements-shaders`, sa ligne « Ordre 0 ») reste juste, et
   aucune ligne de la table d'ordre du §14.1 que l'amendement 4 réécrit (« Ordre 0 », lignes des shaders)
   n'est touchée ici (f-7). **L'ordre proposé** :

   | Temps | Lots | Attend | Sur le chemin de la première image ? |
   |:---:|------|--------|:---:|
   | dès qu'une place est libre | `geometrie-niveaux`, puis `geometrie-hierarchie`, puis `geometrie-compacte` | `geometrie-L1` (fusionné) | non |
   | dès que possible | la recherche de brevets par un agent `recherche` (point 19) ; les demandes (a), (b) et (d) à `gpu.md` (point 14), et (c), facultative | — | non |
   | dès ses dépendances | `bench-prep-tramage-micro` | `metal-pont-dessin`, `gpu-L7`, `metal-L2`, `slangc` | non |
   | le chemin, inchangé | … → `rendu-L1` (la première image), `rendu-L2` | §14.1 | oui |
   | après la première image | `rendu-occlusion`, `rendu-niveaux`, `rendu-chemins` (déjà au plan) | `rendu-L2` | non |
   | puis | `rendu-hierarchie`, puis, en parallèle, `rendu-flux-geometrie` (puis `flux-gdeflate`) et `rendu-tramage-micro` | point 10 | non |
   | puis | `bench-cmp-massive` : **la première mesure de CMP-2** | point 10 | non |

   **Le retard de la première image 3D, estimé** : **aucun lot de plus sur son chemin** ; de zéro à une
   journée et demie de retard indirect si les lots de la crate pure prennent des places, des relectures
   ou des contrôles complets au moment où un lot du chemin en a besoin ; les lots du chemin passent
   d'abord, comme DEC-258 le fait pour la première fenêtre. **Ce qui recule** : la première mesure de
   CMP-2, de deux lots de la carte en série (`rendu-hierarchie`, puis le plus long de
   `rendu-flux-geometrie` et `rendu-tramage-micro`) ; **aucune mesure de CMP-2 n'est publiée avant**.

7. **Le sous-module `render_dense`** (DEC-101 ; une ligne de plus à la table du §3.2) : la hiérarchie à
   l'image, son format, sa résidence, son flux et le dessin des triangles minuscules. **Pris par défaut**
   dans les hôtes « jeu » et « éditeur » ; jamais par l'hôte « serveur ». **Non pris** : son code n'est
   pas dans le jeu livré (une option de compilation de `t3dd_renderer`), aucune hiérarchie, aucune passe
   ni recette, aucun réglage `render.dense.*`, aucun mode de diagnostic dense. **Son poids dans le jeu
   livré** est mesuré et publié par ses trois lots de la carte. **Pris mais sans maillage assez gros** :
   aucune passe. **Éteint en marche** : retour aux racines, puis au point 4.9. Essai
   `off_dense_module_declares_no_pass_and_no_setting`. Le manifeste gagne son bloc
   `[package.metadata.t3dd.module]` ; `core.md` l'inscrit dans la table des modules connus. **La scène
   « beaucoup d'instances » de CMP-2** (10⁵ instances de **100 maillages uniques** de 10⁴ triangles)
   n'emploie pas `render_dense` au défaut (sous `render.dense.min_triangles`), sauf si `bench/rendu-dense`
   fait baisser ce défaut.

8. **Réglages** (chacun déclaré par le lot nommé, dans ses propres fichiers, tous du module
   `render_dense` ; `t3dd_geometry` n'en a aucun ; « à mesurer » : le défaut est le point de départ, le
   banc nommé le fixe). **Trente-huit**, dont vingt-neuf pour `rendu-hierarchie`, quatre pour
   `rendu-flux-geometrie` et cinq pour `rendu-tramage-micro`.

   | Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu | Lot |
   |---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|-----|
   | ⊕ `render.dense.min_triangles` | entier | 16 384 ; en deçà, une centaine de paquets, le choix objet par objet suffit ; à mesurer (`bench/rendu-dense`, scène « beaucoup d'instances ») | 0 à 2³² − 1 | triangles | projet | rechargement (reconstruction en fond) | — | `rendu-hierarchie` |
   | ⊕ `render.dense.group_target` | entier | 16 ; indice publié : `partition_size` 16 de l'en-tête `clusterlod` (meshoptimizer, MIT) ; à mesurer | 2 à 64 | paquets | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.stall_permille` | entier | 850 ; indice publié : `simplify_threshold` 0,85 de `clusterlod` ; à mesurer | 500 à 1 000 | ‰ | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.roots_max_permille` | entier | 10 ; une hiérarchie qui ne se réduit pas sous le centième de sa source est mal construite ; à mesurer | 1 à 1 000 | ‰ de la source | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.normal_error_weight` | flottant | 1,0 ; un écart d'angle compte autant que l'écart géométrique qu'il produirait ; borné par la plus longue arête du groupe ; à mesurer (écart d'image et mémoire, `bench/rendu-dense`) | 0 à 16 | — | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.tree_arity` | entier | 32 ; la largeur d'un groupe SIMD sur Apple, NVIDIA et AMD en 32 voies, lue de l'appareil quand G-R1 est là ; à mesurer parmi 8, 16, 32, 64 | 2 à 64 | enfants | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.build_budget_mib` | entier | règle : le quart de la mémoire du système lue au démarrage (DEC-105) | 64 à 2²⁰ | Mio | moteur | la construction suivante | — | `rendu-hierarchie` |
   | ⊕ `render.dense.normal_bits` | entier | 16 ; le format validé ; 10 est l'option mesurée | 6 à 16 | bits par axe | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.tangent_angle_bits` | entier | 12 ; repère compact (zeux.io, avril 2026), plus fin que le SNORM de 10 bits ; à mesurer | 6 à 16 | bits | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.tangents` | choix (`stored`, `derived`) | `stored` (quand le maillage les donne) ; le format validé ; `derived` est l'option mesurée | — | — | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.uv_bits` | entier | 16 ; le format validé (16 bits sur la plage du paquet) ; 10 est l'option mesurée | 8 à 16 | bits | projet | rechargement | — | `rendu-hierarchie` |
   | ⊕ `render.dense.hysteresis` | flottant | 0,15 ; point de départ ; réglé par `bench/rendu-dense` entre 0 et 0,3 | 0 à 0,5 | fraction | projet | immédiat | — | `rendu-hierarchie` |
   | ⊕ `render.dense.traversal` | choix (`auto`, `levels`, `persistent`) | `auto` : la ligne `traversal` de la table, mesurée carte par carte ; `persistent` permis sous toutes les API par l'attente bornée ; sans mesure, `levels` | — | — | appareil | recompilation en fond | — | `rendu-hierarchie` |
   | ⊕ `render.dense.persistent_spin_limit` | entier | 64 ; point de départ : quelques centaines de cycles d'attente, de l'ordre du temps d'une poussée d'un autre groupe ; levée là où la garantie de progression est lue ; à mesurer (`bench/rendu-dense` : la part rendue à la forme par tours) | 1 à 65 536 | tours d'attente | appareil | recompilation en fond | — | `rendu-hierarchie` |
   | ⊕ `render.dense.traversal_occlusion` | choix (`auto`, `off`, `reject_lists`) | `reject_lists` (G-A) ; `auto` prend la table quand le banc l'a écrite | — | — | appareil, vue | recompilation en fond | — | `rendu-hierarchie` |
   | ⊕ `render.dense.queue_capacity` | entier | règle : au moins le nombre de nœuds du plus grand arbre de niveau des maillages enregistrés, et le nombre de nœuds visités à la plus grande vue, avec la marge de `render.scene.headroom_permille` ; grandit au point de service | 2¹⁰ à 2³⁰ | entrées | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.candidate_capacity` | entier | règle : au moins le nombre de paquets du plus grand maillage enregistré, et quatre fois `render.cull.visible_capacity` ; grandit au point de service | 2¹⁰ à 2³⁰ | paquets | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.reject_capacity` | entier | règle : `render.dense.queue_capacity` ; le banc publie la part employée | 2¹⁰ à 2³⁰ | entrées | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.coarse_regions` | entier | 256 ; point de départ : un débordement par sous-arbre, rare par construction (point 4.5) ; à mesurer | 0 à 65 536 | régions | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.resident_bytes_per_pixel` | entier | 41 ; le calcul du point 4.7 au format par défaut, tangentes comprises (de 12 à 41 octets par pixel ; 36 sans tangentes) ; à mesurer : la plus petite règle qui garde l'image et l'arrivée du détail meilleures que les siennes | 1 à 1 024 | octets par pixel | projet, appareil | point de service | une valeur par niveau | `rendu-hierarchie` |
   | ⊕ `render.dense.resident_overflow` | choix (`grow`, `coarsen`) | `grow` : garder l'image d'abord (« la beauté prime »), la réserve grandissant par pages dans la limite du budget de `gpu.md`, puis `coarsen`, compté et dit ; `coarsen` garde le budget et montre plus grossier, dit | — | — | projet | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.reserve_page_mib` | entier | 64 ; point de départ : quelques milliers de blocs par page, peu de pages pour une réserve de quelques centaines de Mio ; à mesurer (pages ajoutées, place perdue en fin de page) | 4 à 4 096 | Mio | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.resident_headroom_permille` | entier | 200 ; réserve pour le mouvement ; à mesurer | 0 à 2 000 | ‰ | projet | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.resident_budget_mib` | entier facultatif | aucun : la règle par pixel ; donné, il la remplace | 16 à 2²⁰ | Mio | projet, appareil | point de service | une valeur par niveau | `rendu-hierarchie` |
   | ⊕ `render.dense.prefetch_permille` | entier | 250 ; demander quand l'erreur atteint les trois quarts du seuil ; à mesurer (images d'arrivée contre octets lus) | 0 à 900 | ‰ du seuil | projet | immédiat | — | `rendu-hierarchie` |
   | ⊕ `render.dense.prefetch_ahead_ms` | entier | 100 ; la latence d'une lecture et d'une installation ; 0 éteint l'anticipation par le mouvement ; à mesurer | 0 à 2 000 | ms | projet | immédiat | — | `rendu-hierarchie` |
   | ⊕ `render.dense.request_capacity` | entier | 4 096 ; quelques centaines de groupes demandés par image en mouvement, avec une marge ; à mesurer ; grandit au point de service | 64 à 2²⁰ | demandes | appareil | point de service | — | `rendu-hierarchie` |
   | ⊕ `render.dense.evict_min_age_images` | entier | règle : le retard de lecture de `gpu.md` §3.13, lu, plus deux | 1 à 1 024 | images | moteur | immédiat | — | `rendu-hierarchie` |
   | ⊕ `render.dense.block_fineness_log2` | entier | 4 : 16 sous-classes par octave, la finesse de l'allocateur de `gpu.md` (`SUBDIVISION_BITS`) ; une valeur plus grossière se prend si le banc la montre meilleure (place perdue et temps publiés par `bench/rendu-dense`) ; demande (d) | 0 à 4 (le champ de 16 bits des listes) | log₂ des sous-classes par octave | appareil | création de la réserve (au point de service) | — | `rendu-hierarchie` |
   | ⊕ `render.dense.read_merge_gap_kib` | entier | 64 ; point de départ : lire jusqu'à 64 Kio de blocs non demandés pour regrouper deux demandes voisines coûte moins qu'une requête de plus ; à mesurer (lectures par image contre octets lus) | 0 à 4 096 | Kio | appareil | immédiat | — | `rendu-flux-geometrie` |
   | ⊕ `render.dense.metal_chunk_kib` | entier | 8 ; la taille moyenne d'un groupe sur disque, pour qu'un groupe se lise en ses seuls morceaux ; à mesurer (facteur de lecture et place perdue sur disque) | 4 à 256 | Kio | projet (variante Apple du conteneur) | à la construction suivante | — | `rendu-flux-geometrie` |
   | ⊕ `render.dense.stream_ms_per_image` | flottant | règle : le temps qu'il faut pour 16 Mio de format en mémoire par image (le plafond du moteur étudié), mesuré au démarrage sur un bloc d'essai ; point de départ 24 ms sur le repli par tâches bloquantes, 12 ms ailleurs ; temps **cumulé** de tous les fils de service | 0,1 à 1 000 | ms cumulées par image | appareil | immédiat | — | `rendu-flux-geometrie` |
   | ⊕ `render.dense.disk_codec` | choix (`auto`, `none`, `lz4`, `zstd`, `gdeflate`, `metal_lz4`, `metal_lzbitmap`) | `auto` : la couche générale que le banc a choisie, par chemin de plateforme, qui tient les planchers du disque et de l'arrivée du détail (point 4.8) ; sans mesure, `lz4` ; les deux choix `metal_*` sont hors de la liste de T-IO-6, dits ; **`gdeflate` n'est offert qu'après la fusion de `flux-gdeflate`** (f-4) | — | — | projet | à la construction suivante | — | `rendu-flux-geometrie` |
   | ⊕ `render.dense.micro_raster` | choix (`auto`, `hardware`, `software`) | `auto` : la table ; sans mesure, `hardware` ; `software` prend le plan B sans atomique de 64 bits | — | — | appareil | recompilation en fond | — | `rendu-tramage-micro` |
   | ⊕ `render.dense.micro_max_px` | flottant | 16 ; 124 triangles sur un disque de 16 pixels font environ 1,6 pixel par triangle ; à mesurer (`bench-prep-tramage-micro`) | 1 à 128 | pixels | projet, appareil | immédiat | — | `rendu-tramage-micro` |
   | ⊕ `render.dense.subpixel_bits` | entier | 8 ; la précision du circuit sous Direct3D ; sous Vulkan, la valeur lue (`subPixelPrecisionBits`) ; sous Metal, non publiée, vérifiée par `no_gap_between_soft_and_hard_clusters` | 4 à 12 | bits | moteur | recompilation en fond | — | `rendu-tramage-micro` |
   | ⊕ `render.dense.soft_clear` | choix (`auto`, `full`, `tiles`) | `auto` : la table ; sans mesure, `full` | — | — | appareil | recompilation en fond | — | `rendu-tramage-micro` |
   | ⊕ `render.dense.soft_clear_tile_px` | entier | 8 ; une carte de 1 bit pour 64 pixels (21 Kio à 4 112 × 2 658) ; à mesurer | 4 à 64 | pixels | appareil | recompilation en fond | — | `rendu-tramage-micro` |

   **Réglages existants qui prennent un sens de plus** : `render.lod.error_px`, `render.lod.bias_eighths`,
   `render.lod.forced`, `render.lod.dither`, `render.lod.dither_ms`, `render.lod.reduction_permille`,
   `render.cull.meshlet_bits_budget_mib`, `render.cull.visible_capacity`. **Constantes gardées en dur** :
   `NO_GROUP = u32::MAX` (« aucun groupe ») ; les tailles de `MeshletGroup` (32 octets) et de `TreeNode`
   (48 octets) et la répartition d'une référence (16 bits), formats versionnés par
   `MESHLET_FORMAT_VERSION` ; la coupe à 64 Kio d'un bloc de plus de 64 Kio, pour la seule couche générale (GDeflate décode par blocs de 64 Ko).

9. **Mémoire et budgets** (calculés, à mesurer ; lignes neuves du §6 ; tout en Mio, f-10).

   | Donnée | Où, forme | Vie | Coût |
   |--------|-----------|-----|------|
   | ⊕ géométrie résidente des maillages à hiérarchie (blocs des groupes et racines) | un tampon de la carte sous-alloué par l'allocateur à deux niveaux de `gpu.md` (16 sous-classes par octave, découpe exacte), **sans copie gardée sur le processeur** (demande (d)) | du bloc installé au bloc retiré | **au plus le budget du point 4.7** (règle par pixel), racines, tableaux et place perdue comprises : environ 528 Mio à 4 112 × 2 658 (tangentes comprises), 108 Mio à 1 920 × 1 080 ; le moteur étudié, au moins 576 Mio quel que soit l'écran |
   | ⊕ groupes, origines, forêt, table de résidence | une quatrième plage de la réserve, toujours résidente | celle du maillage | environ 0,05 octet par triangle de la hiérarchie : **environ 10 Mio pour 10⁸ triangles de source** (M-10), dans le budget |
   | ⊕ conteneur sur disque | disque, dossier de cache du projet | celle du cache | de 10,5 à 11 octets par triangle de source au format par défaut (de 9,4 à 10,0 sans tangentes) avant la couche générale, estimé sur une part supposée des écarts (point 4.8) : de l'ordre de 1 Gio pour 10⁸ ; le moteur étudié : 11,4, couche comprise |
   | ⊕ mémoire du processeur pour le flux | sommaire du conteneur, blocs en vol | celle du maillage | environ 10⁵ groupes × 16 octets : **environ 2 Mio** pour 10⁸ triangles, plus le dictionnaire du maillage, les nœuds de l'allocateur (environ 48 octets, deux par plage : environ 3 Mio employés pour environ 32 000 blocs dans 528 Mio ; le tableau réservé à l'ouverture pour le plus grand nombre de blocs que le budget permet, de l'ordre de 12 Mio au défaut) et les blocs en vol du budget de temps ; **aucune copie de la réserve** (G-1 de la sixième conformité) |
   | ⊕ bits de chaque vue | historiques de la vue, sous `render.cull.meshlet_bits_budget_mib` | ceux de la vue | pour 10⁸ triangles et une vue : environ 195 Kio de bits de paquets, environ 49 Kio de bits de groupe |
   | ⊕ files, listes de rejet, liste de la phase 2, demandes, régions grossières | transitoires du graphe | une image | 8 octets par entrée ; pour 10⁸ triangles, files de l'ordre de 1 Mio et liste de la phase 2 de 16 Mio (point 4.5) ; demandes : 32 Kio au défaut |
   | ⊕ plan logiciel (et, au plan B, deux plans de 32 bits) | transitoire de la vue | une image | 8 octets par pixel : 83 Mio à 4 112 × 2 658 ; carte des tuiles : 21 Kio |

   **Budget d'allocation par image : zéro** ; la construction, les lectures et le décodage allouent hors de
   l'image, sous leurs budgets.

10. **Lots (§14).** Disjoints des lots en cours le 2026-12-14, ceux qui ont une branche (f-7) :
    `frame-canaux-modules`, `metal-pont-dessin`, `graphe-L1`, `calibreur-apercu`, `core-travail-de-fond`,
    `doublons-17-macros`, `doublons-42-bancs`, `doublons-43-charge-evenements`, `P1-audit-macros` ; aucun ne
    touche `crates/t3dd_geometry/`, `crates/t3dd_renderer/` ni les bancs nommés ici (`doublons-42-bancs`
    touche `bench/shared/**`, que cet amendement n'a pas). Les lots neufs n'écrivent dans les fichiers de
    `rendu-L1`, prochain lot de cette crate, que des lignes de couture, après sa fusion. `R/` et `G/` comme
    au §14. **La recherche de brevets** est une condition des trois lots sur la carte.

    | Lot | Contenu | Fichiers possédés | Lignes hors de ses fichiers (coutures) | Dépend de | Critère de fin (mesurable) |
    |-----|---------|-------------------|----------------------------------------|-----------|----------------------------|
    | ✎ `geometrie-niveaux` | **en plus** : sommets verrouillés (par position), écart des normales rendu, simplification d'une **région** sur des tableaux locaux | inchangés | inchangées | inchangé | en plus : `locked_vertices_never_move`, `region_simplification_touches_only_its_region`, `normal_deviation_is_reported` ; un compte : le nombre d'éléments lus et écrits pour simplifier un même groupe est le même dans un maillage de 10⁴ et de 10⁷ triangles |
    | ✎ `geometrie-hierarchie` | **servie à l'image** : regroupement, simplification à bords verrouillés, écart des normales borné, calage, borne des racines, erreurs monotones, sphères emboîtées, `MeshletGroup`, origines, forêt (deux regroupements pour le banc), bornes des sous-arbres, paquets rangés par groupe-enfant, `group` et `NO_GROUP`, version du format, budget, déterminisme ; `shaders/hierarchy.slang` ; son banc contre `clusterlod` | `G/src/hierarchy/**`, `G/shaders/hierarchy.slang`, `G/tests/hierarchy.rs`, `bench/geometrie-hierarchie/**` | voir le point 10 bis ; sa section de `docs/help/en/rendering/geometry.md` | `geometrie-niveaux` | `error_is_monotone_or_refused`, `lod_spheres_nest`, `group_borders_stay_locked`, `root_meshlet_has_no_group`, l'essai de `tests/build.rs` (`group` à 0) vert, `hierarchy_build_is_deterministic`, `build_stays_under_its_budget`, `meshlet_hierarchy_matches_its_reference` ; **banc** : à erreur égale, autant de triangles que `clusterlod` ou moins ; temps de construction dans le bruit ou meilleur, à 10⁶, 10⁷ et 10⁸ triangles |
    | ⊕ `geometrie-compacte` | le format en mémoire (point 4.2) et **le codage de disque** (point 4.8, la part de `t3dd_geometry` : le codeur et son décodeur, purs) ; `shaders/compact.slang` et son décodeur de référence sur le processeur (pour les essais seulement) ; son banc contre le §3.7, les bandes optimales, DGF, et les codecs de sommets et de paquets de meshoptimizer 1.1 (outils du banc) | `G/src/compact/**`, `G/src/disk_codec/**`, `G/shaders/compact.slang`, `G/tests/compact.rs`, `G/tests/disk_codec.rs`, `bench/geometrie-compacte/**` | voir le point 10 bis ; sa section du manuel | `geometrie-hierarchie` | `compact_decodes_like_the_reference`, `strip_triangle_decodes_alone` (redémarrages compris), `shared_vertices_decode_the_same`, `references_never_leave_their_group`, `wide_span_meshlet_keeps_the_grid`, `tangent_frame_holds_its_precision` (erreur moyenne du repère sous celle du SNORM de 10 bits), `disk_codec_round_trips_exactly` ; **banc** : octets en mémoire et sur disque par triangle de source, en 16 et 10 bits, sur le corpus et sur le maillage de CMP-2, contre les 11,4 du moteur étudié ; débit de décodage par cœur |
    | ✎ `bench-prep-tramage-micro` | **en plus** : la chaîne `slangc` → `metallib` compile un maximum atomique de 64 bits et le plan B ; le croisement qui fixe `micro_max_px` | inchangés | — | `metal-pont-dessin`, `gpu-L7`, `metal-L2` (l'heure de la carte, absente de `metal-pont-dessin`) | fiche, commande, résultat versé : temps de la carte du circuit et du calcul pour des triangles de 0,5 à 64 pixels, rendus partiels relevés |
    | ⊕ `rendu-hierarchie` | `render_dense` (manifeste, option de compilation, installation, ses vingt-neuf réglages) ; tableaux de la hiérarchie ; **résidence par groupe sous la règle par pixel**, depuis la mémoire du processeur (fermeture, demandes après l'occlusion, anticipation par le mouvement, âges gardés, installations, allocateur à sous-classes de `gpu.md`) ; lecture du format ; parcours par tours et par fils persistants (sûrs partout par l'attente bornée, choisis par la mesure) ; `refine`, marge, fondu ; raccourci ; bits ; liste de la phase 2 ; listes de rejet par défaut ; `dense_settle`, réserves, régions grossières ; réserve grossière ; compteurs ; `render.mesh.rebuild` ; modes `meshlets` (pour les maillages à hiérarchie), `meshlet_groups`, `cut_level`, `residency` (f-6, à lui) ; `bench/rendu-dense` | `R/src/dense/mod.rs`, `R/src/dense/cut.rs`, `R/src/dense/traverse.rs`, `R/src/dense/settle.rs`, `R/src/dense/residency.rs`, `R/src/dense/diag.rs`, `R/src/commands/dense.rs`, `R/src/settings/dense.rs`, `R/shaders/dense_traverse.slang`, `R/shaders/dense_traverse_persistent.slang`, `R/shaders/dense_cut.slang`, `R/shaders/dense_settle.slang`, `R/shaders/dense_requests.slang`, `R/shaders/dense_diag.slang`, `R/tests/dense.rs`, `bench/rendu-dense/**` | voir le point 10 bis ; `docs/design/core.md` (amendement : le module connu) | `rendu-L2`, `rendu-occlusion`, `rendu-niveaux`, `geometrie-hierarchie`, `geometrie-compacte` ; la recherche de brevets ; R-R1 ; G-R1 (sinon l'arité du réglage) | `cut_covers_each_surface_once`, `tree_pruning_never_drops_a_cut_cluster`, `group_margin_keeps_the_cut_valid`, `group_fade_keeps_the_cover_exact`, `hierarchy_cut_has_no_crack`, `forced_level_gives_a_valid_cut`, `occlusion_never_loses_a_visible_meshlet_across_cut_changes`, `queue_overflow_never_doubles_a_surface`, `visible_reserve_is_taken_before_phase_one`, `coarse_region_keeps_the_rest_of_the_instance`, `reject_lists_change_no_decision`, `persistent_traversal_finishes_without_progress_guarantee`, `motion_prefetch_requests_ahead_of_rotation`, `persistent_and_level_traversals_give_the_same_cut`, `residency_closure_keeps_the_cut_exact`, `hidden_groups_request_nothing`, `fresh_block_is_not_evicted`, `missing_group_shows_coarser_never_a_hole`, `deeper_mesh_draws_its_roots_until_rerecorded`, `reserve_overflow_grows_by_pages_or_coarsens`, `persistent_is_refused_off_apple_metal`, `compact_reader_matches_the_reference_decoder`, `arriving_block_wakes_a_still_view_once`, `off_dense_module_declares_no_pass_and_no_setting`, et, avec un maillage à hiérarchie, `still_view_submits_none_of_its_passes`, `image_allocates_nothing_once_warm`, `render_image_never_waits_on_the_gpu`, `draw_count_does_not_grow_with_the_scene` ; **banc** `bench/rendu-dense` (point 12) ; poids publié |
    | ⊕ `rendu-flux-geometrie` | **le disque** (point 4.8) : le conteneur (T-IO-6, un bloc par groupe, l'écart dit), écrit par la construction, adressé par le contenu, et sa variante de plateforme sous Apple ; le sommaire ; le codage de disque à nous (son codeur et son décodeur purs sont à `geometrie-compacte`) ; la recopie des sommets nommés sur la carte ; la couche générale par `lz4_flex` et `ruzstd` (dépendances neuves de `t3dd_renderer`, sans options par défaut), avec un dictionnaire par maillage ; le regroupement des lectures voisines ; les morceaux de la variante Apple ; les lectures et le décodage **sur chaque chemin du tableau du point 4.8, hors GDeflate** (repli des tâches de fond partout ; DirectStorage sans GDeflate ; `io_uring` ; file d'entrées-sorties de Metal, mémoire unifiée ou carte séparée), chacun bloqué et dit sans sa capacité ou sans le lot de frontière qui le porte ; la réserve de blocs sans miroir et l'ordre « plage prise, bloc écrit, case résidente » sur chaque chemin ; le budget en millisecondes, cumulé ; ses quatre réglages | `R/src/dense/stream.rs`, `R/src/dense/container.rs`, `R/src/dense/stream_paths.rs`, `R/src/settings/dense_stream.rs`, `R/shaders/dense_decode.slang`, `R/shaders/dense_patch_refs.slang`, `R/tests/dense_stream.rs` | une ligne de `R/src/dense/mod.rs`, de `R/src/settings/mod.rs` et de `R/src/dense/residency.rs` (la source des blocs) ; manifeste (trois recettes) ; `R/Cargo.toml` (les deux dépendances) ; la ligne d'écart de la stack, si `docs/regles/04` en tient une liste | `rendu-hierarchie`, `geometrie-compacte` ; la recherche de brevets ; pour chaque chemin de carte ou de système, son lot de frontière demandé à `gpu.md` (demandes (a) et (b)) : sans lui, ce chemin est bloqué et dit, le repli tourne | `container_is_content_addressed`, `reads_never_run_in_the_image`, `cold_start_shows_roots_then_detail`, `stream_time_budget_is_kept`, `every_stream_path_decodes_the_same_bytes` (chaque chemin disponible donne les mêmes blocs que le repli, au bit près), `missing_path_is_blocked_and_said`, `named_vertices_are_copied_on_the_card`, `neighbour_reads_are_merged`, `block_is_written_before_its_slot_is_resident` (sur chaque chemin disponible), `block_reserve_keeps_no_mirror` (aucune copie du processeur, aucun envoi de zéros) ; **banc** : taille sur disque, taux de la couche selon la taille de bloc avec et sans dictionnaire, lectures par image, débit par chemin, temps de carte du décodage et de la recopie, facteur de lecture sous Apple, vitesse d'arrivée du détail avec le disque, sur chaque plateforme disponible |
    | ⊕ `flux-gdeflate` | **un codeur et un décodeur GDeflate sur le processeur, écrits par nous, en Rust**, d'après la description du flux de `draft-uralsky-gdeflate-00` (brouillon individuel expiré ; aucune crate en Rust pur ne l'offre : `gdeflate` 0.4.1 lie une bibliothèque C) ; **tous les chemins GDeflate** (M-5) : DirectStorage avec GDeflate par la carte, `VK_EXT_memory_decompression` et `VK_NV_memory_decompression`, le noyau de calcul porté en Slang (`microsoft/DirectStorage`, `GDeflate.hlsl`, Apache-2.0 d'après son en-tête, son avis gardé) ; le choix `gdeflate` de `render.dense.disk_codec` ; il passera à `t3dd_io` en P4, avec les autres codecs de T-IO-6 | `R/src/dense/gdeflate/**`, `R/shaders/gdeflate.slang`, `R/shaders/NOTICE`, `R/tests/gdeflate.rs`, `R/tests/data/gdeflate/**` (vecteurs de référence) | une ligne de `R/src/dense/mod.rs` et de `R/src/dense/stream_paths.rs` ; la ligne `gdeflate` de `disk_codec` ; manifeste (une recette) | `rendu-flux-geometrie` ; demande (b) à `gpu.md` pour les chemins de la carte | `gdeflate_round_trips_exactly` ; **`gdeflate_matches_external_vectors`** : des flux de référence **écrits une fois par le codeur publié** (la bibliothèque du processeur de `microsoft/DirectStorage`), rangés comme données d'essai avec leur avis de licence, lus par notre décodeur et par le noyau porté, et nos flux lus par le décompresseur du pilote là où il existe (DirectStorage, l'extension de Vulkan), au bit près ; débit publié |
    | ⊕ `rendu-tramage-micro` | le tri, les deux sortes dans la réserve, le dessin logiciel en 64 bits sur chaque API (point 4.6) et le plan B, la lecture du plan logiciel par `surface.slang` et la pyramide, l'effacement, les lignes `micro_raster` et `soft_clear` ; le mode `raster_path` (f-6, à lui) | `R/src/dense/micro.rs`, `R/src/settings/dense_micro.rs`, `R/shaders/raster_micro.slang`, `R/shaders/raster_micro_split.slang`, `R/tests/micro.rs` | voir le point 10 bis ; une ligne de `R/src/settings/mod.rs` et de `R/src/dense/mod.rs` | `rendu-hierarchie`, `rendu-occlusion`, `rendu-chemins` (`raster_packed.slang`, lu sans le changer), `bench-prep-tramage-micro` publié ; la recherche de brevets | `soft_and_hard_raster_agree`, `no_gap_between_soft_and_hard_clusters`, `soft_raster_is_deterministic`, `split_writes_match_packed` (deux phases, la phase 2 plus proche, dix mille triangles dans un ordre tiré au hasard, cent essais ; fautes posées : sans barrière, sans remise à 0), `soft_raster_is_millimetric_far_from_origin`, `micro_raster_blocked_without_atomic64_is_said` ; la table écrite sur la machine de mesure ; logiciel plus rapide que le circuit au-delà du bruit sur la scène de triangles minuscules, **ou** la table dit `hardware` pour cette machine, chiffres au rapport ; poids publié |
    | ✎ `bench-cmp` | **ne garde que CMP-1** ; un découpage, rien de retiré | `bench/cmp-objets-dynamiques/**` | — | inchangé | C-10 publié pour CMP-1 |
    | ⊕ `bench-cmp-massive` | **CMP-2, comparé au moteur étudié sur la machine de mesure**, en deux scènes : « un énorme maillage » (au moins 10⁸ triangles, recette de `render.mesh.register {generator}` à graine fixe qui imite la répartition du détail d'une numérisation, écrit aussi en glTF binaire par le banc, sans dépendance neuve, importé à l'identique dans le moteur étudié, sa géométrie virtualisée allumée) et « beaucoup d'instances » (10⁵ instances de 100 maillages uniques de 10⁴ triangles ; **sa géométrie virtualisée mesurée allumée et éteinte**, la meilleure des deux pour lui retenue, f-14) ; la fiche : taille, trajectoire de la caméra (de l'intérieur, avec des sauts), durée, définition (plein écran), mêmes fonctions des deux côtés (sans ombres, ciel ni post-traitement en P3 ; aucun agrandisseur, ou le même réglage), son meilleur réglage raisonnable, jamais bridé, son réservoir à son défaut, notre règle à son défaut ; relevés : images par seconde (moyenne, 1 % le plus lent), temps de la carte, mémoire de géométrie résidente (`render.scene.get` contre son réservoir plus ses racines), taille sur disque, temps de construction (le sien à l'import du glTF), vitesse d'arrivée du détail, écart d'image, captures ; le côté du moteur étudié lancé par le mainteneur | `bench/cmp-geometrie-massive/**` | — | `bench-rendu`, `rendu-hierarchie`, `rendu-flux-geometrie`, `rendu-tramage-micro`, `geometrie-compacte` | **sur chacune des deux scènes, des planchers** : (1) **C-10**, strictement plus d'images par seconde, en moyenne et sur le 1 % le plus lent, le double publié comme cible ; (2) **mémoire de géométrie résidente** au plus la sienne, l'écart publié en Mio et en part ; (3) **taille sur disque** au plus **sa taille mesurée sur sa version 5.8** (à égalité visée au format par défaut, strictement moins avec la couche générale ; le rapport écrit ce qui est tenu) ; (4) **image strictement plus fidèle** : un écart FLIP plus faible que le sien à une seule référence, notre tramage à 16 échantillons par pixel du maillage entier, sans hiérarchie, ou le rendu de référence du moteur (T-RND-18) quand il existe ; (5) **arrivée du détail plus rapide**, sans trou ni attente visible plus longue ; (6) **temps de construction** au plus le sien à l'import (M-8) ; un plancher manqué s'écrit « manqué » avec son chiffre et sa cause, et revient au mainteneur (`docs/regles/05`) ; les chiffres valent pour la machine de mesure, et le rapport ne les transpose à aucune autre plateforme (DEC-148) |

    **10 bis. Les coutures neuves** (⊕ lignes de la table des coutures du §14) :

    | Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
    |---------|-----------------------|-----------------------|
    | ⊕ le bloc d'un module | `R/Cargo.toml` (`rendu-L1`) | le bloc de `render_dense` et son option de compilation (`rendu-hierarchie`) |
    | ⊕ l'envoi d'un maillage construit | le fichier de l'enregistrement des maillages de `rendu-L1` (nommé à son départ) | une ligne d'appel pour la hiérarchie et la résidence (`rendu-hierarchie`) |
    | ⊕ le tramage du circuit | le shader de tramage du chemin `instances` de `rendu-L1` (nommé à son départ), `R/shaders/raster_indices.slang`, `R/shaders/raster_mesh.slang` (`rendu-chemins`) | la lecture par `compact.slang`, une ligne chacun (`rendu-hierarchie`) |
    | ⊕ la reconstruction au pixel | `R/shaders/surface.slang` (`rendu-L1`) | la lecture par `compact.slang` (`rendu-hierarchie`) ; la lecture du plan logiciel (`rendu-tramage-micro`) |
    | ⊕ le test d'occlusion | `R/shaders/occlusion.slang`, `R/src/cull/occlusion.rs` (`rendu-occlusion`) | le bit de groupe, les listes de rejet, les demandes après le test, une ligne d'appel chacun (`rendu-hierarchie`) |
    | ⊕ la pyramide | `R/shaders/pyramid.slang` (`rendu-occlusion`) | la lecture du plan logiciel (`rendu-tramage-micro`) |
    | ⊕ la réserve grossière | `R/src/cull/coarse_reserve.rs` (`rendu-niveaux`) | la source « racines » (`rendu-hierarchie`) |
    | ⊕ le choix du niveau | `R/shaders/lod.slang` (`rendu-niveaux`) | le renvoi vers la forêt, une ligne (`rendu-hierarchie`) |
    | ⊕ l'élimination des instances | `R/shaders/cull_instances.slang` (`rendu-L1`, déjà couture) | la semence des racines des arbres de niveau (`rendu-hierarchie`) |
    | ⊕ les modes de diagnostic | `R/src/diag/mod.rs` (`rendu-diagnostic`) | une ligne par mode, qui renvoie au lot qui le possède, si `rendu-diagnostic` est fusionné ; sinon il les ajoute à son départ |
    | ⊕ la grille et le découpeur | `G/src/grid.rs`, `G/src/cluster.rs` (`geometrie-L1`) | la borne d'étendue de la disposition, la borne de l'étendue du maillage pour le format serré, l'entrée « région » (`geometrie-hierarchie`) |
    | ⊕ la construction | `G/src/lib.rs`, `G/src/input.rs`, `G/src/build.rs`, `G/src/built.rs`, `G/src/format.rs`, `G/shaders/meshlet.slang` (`geometrie-L1`) | le module, le champ `hierarchy`, l'appel, l'accesseur, la version, `NO_GROUP` (`geometrie-hierarchie`) ; la disposition `Compact`, les bits 16 à 30 de `displacement_bound`, le sens des champs (`geometrie-compacte`) |
    | ⊕ les paramètres de la hiérarchie | `G/src/hierarchy/params.rs` (`geometrie-hierarchie`) | `CompactParams` (`geometrie-compacte`) |
    | ⊕ la source des blocs | `R/src/dense/residency.rs` (`rendu-hierarchie`) | la lecture du disque (`rendu-flux-geometrie`) |

    Les coutures existantes du §14 restent. **Ce qui ne change pas** : `rendu-L1`, `rendu-L2`,
    `rendu-occlusion`, `rendu-niveaux`, `rendu-chemins` et leurs critères.

11. **État de l'art (DEC-313), vérifié sur le web le 2026-12-14.** Les lignes du §8 restent ; celles-ci
    s'ajoutent (la ligne de Karis 2021 du §8 passe à « avancé, amendement 3 » ; T-RND-6, au point 20).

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

11 bis. **Meilleur qu'Unreal, à égalité, ou plus tard : la liste honnête** (précisions du mainteneur du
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
    - **`docs/plan/ETAT.md`** : remis comme sur `develop` (f-h) ; l'agent qui conduit écrit l'état.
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

### Amendement 4 (2026-12-14 ; **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre lectures de conformité et sa relecture des reprises de la quatrième (`afe4c12bf`)** ; écrit par l'architecte, branche `design/amendements-shaders`, partie de `develop` à `41401e338`, **repris deux fois le même jour**, après la première lecture de conformité (M16, M17) puis après la seconde (M6) ; demandé par `shaders-et-pipelines.md` §13.6, ligne `renderer.md` « mettre à jour son §14.1 », et par le bloc « Validation » de ce design (validé par délégation le 2026-12-14, DEC-318) ; **numéro** : 4, vérifié le 2026-12-14 sur `develop` (2 le plus haut), sur toutes les branches locales et distantes et dans les arbres de `git worktree list` : **l'amendement 3** est écrit par un autre architecte sur la branche `design/geometrie-massive` (DEC-319) ; **celui-ci ne le touche pas** : il ne change que les lignes des shaders, de la porte des shaders et de leurs prérequis dans le §14.1, et laisse à l'amendement 3 ce qu'il change pour la géométrie massive ; si les deux changent la même ligne de la table, celle de l'amendement 3 garde ses colonnes « Ce qu'il apporte » et la place des lots de géométrie, celle-ci la colonne « Attend » des lots des shaders ; **aucune promesse retirée (DEC-264)** ; aucun réglage, code, commande ni dépendance neufs ; aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

1. **Ce qui a changé depuis l'écriture du §14.1.** (a) **`shaders-et-pipelines.md` est VALIDÉ** le 2026-12-14, par délégation du mainteneur à l'agent qui conduit (DEC-318) : la porte des shaders ne reste plus au mainteneur. Restent à lui, hors du chemin de Metal, ses questions 1 (C-3 dans un monde ouvert), 5 (shaders en Rust) et 7 (DXC). (b) **La question 10 de ce design est tranchée** (DEC-318) : les lots du chemin se fusionnent dès leur relecture complète, leur conformité et leur contrôle complet, **avant la porte de P1**, qui reste au mainteneur. (c) **Plus aucun lot du chemin n'attend le mainteneur**, sauf la part DXIL de `shader-build-L1` (question 7), hors du chemin de Metal. Les phrases du §14.1 « La porte », les listes « attend le mainteneur, porte de P1 seule » et « attend le mainteneur, les deux portes », et la colonne « Sans le mainteneur ? » se lisent donc : **oui**, pour chaque lot du chemin, une fois ses prérequis fusionnés.
2. **La ligne « Ordre 0 », table des prérequis, se lit ainsi.** « `shaders-et-pipelines.md` » : **VALIDÉ** (DEC-318). « Ses six demandes » deviennent **ses demandes, telles que son §13.6 les nomme** : à `gpu.md`, **G-S2, G-S3, G-S8 (a) et G-S9** (avant `gpu-L6`), G-S1, G-S5, G-S6 et G-S7 (hors du chemin), **G-S4 seulement sous la lecture (a) de sa question 1** ; à `core.md`, **les points (1) à (3)** (la fenêtre de chargement de la façade et son dépôt, `ToolRuns`, `programs_on_path`) ; à `workspace.md`, **l'amendement de précision** (la clé pour lancer l'éditeur et les exemples, `dev.program.launch`) ; à `ordonnanceur.md`, la fenêtre de préparation, **prérequis d'aucun lot** ; à `render-graph.md`, **rien pour S1** (la liste que tient la forme compilée, écrite par `graphe-L1`, est reçue telle quelle), un amendement en deux points pour le lot `graphe-accord-pipelines`, hors du chemin. **État** : écrits en brouillon le 2026-12-14 sur la branche `design/amendements-shaders` (`gpu.md` amendement 67, `core.md` amendement 90, `workspace.md` amendement 53, `ordonnanceur.md` amendement 72, `render-graph.md` amendement 2, `shaders-et-pipelines.md` amendement 1, et celui-ci), à valider par l'agent qui conduit (DEC-233). **La phrase « En tout, treize amendements… »** se lit : « En tout, les sept amendements écrits pour `shaders-et-pipelines.md` (`gpu.md` 67, `core.md` 90, `workspace.md` 53, `ordonnanceur.md` 72, `render-graph.md` 2, `shaders-et-pipelines.md` 1 et celui-ci), ceux de ce design (cinq, validés ou écrits) et les deux de `render-graph.md` (F1, P1) précèdent `rendu-L1` » (repris M17).
3. **Les lignes des shaders, dans la table « Les lots, dans l'ordre », se lisent ainsi** (les autres lignes ne changent pas par cet amendement) :

| Ordre | Lot | Design | Ce qu'il apporte à l'image | Attend | Sans le mainteneur ? |
|:---:|-----|--------|----------------------------|--------|:---:|
| 1 | `bench-prep-shaders-metal` | `shaders-et-pipelines.md` (B-GPU-8) | le choix mesuré de la chaîne vers Metal, parmi les chaînes admises | un agent de mesures ; la chaîne (4), par DXC, attend la question 7 | oui, tout de suite |
| 1 | `graphe-L1` | `render-graph.md` (VALIDÉ) | les passes déclarées, la liste des pipelines de chaque forme | lancé ; **fusion permise** (DEC-318) | oui |
| 1 | `core-travail-de-fond` | `core.md` (amendement 86) | le travail de fond d'un module (lecture des paquets de shaders, tables refaites) ; le champ `indivisible` d'un travail | l'amendement 86 validé | oui |
| 1 | `core-lancements-ponctuels` | `core.md` (amendement 90, partie B) | les compilateurs lancés sans attente, arbres arrêtés ; une seule recherche d'un programme dans le chemin | l'amendement 90 validé | oui |
| 1 | `core-porte-de-chargement` | `core.md` (amendement 90, partie A) | la fenêtre de chargement de la façade et son dépôt | l'amendement 90 validé ; la fusion de `core-travail-de-fond`, `frame-canaux-modules`, `commandes-L6` et `doublons-43-charge-evenements` | oui |
| 2 | `gpu-L6` | `gpu.md` | les types d'un pipeline, sa création en fond, le sceau vérifié par le moteur de référence | `gpu-L3` (fusionné) ; **G-S2, G-S3, G-S8 (a) et G-S9 validés** (`gpu.md` amendement 67) ; **`core-travail-de-fond`** (chaque création est un travail indivisible, amendement 67 ligne 7) ; **`metal-pont-dessin`** (il touche `src/lib.rs` et emploie `gpu.push_data_bytes`, amendement 65) | oui |
| 3 | `shader-L1` | `shaders-et-pipelines.md` | les pipelines demandés au chargement, jamais pendant le jeu | `gpu-L6`, `core-travail-de-fond` ; il **n'attend plus** l'amendement d'`ordonnanceur.md` | oui |
| 3 | `metal-dessin` | `gpu.md` (G-R2) | les dessins et lancements encodés sous Metal | `metal-L1` (fusionné), `metal-pont-dessin`, `gpu-L6`, `gpu-L5`, `gpu-L7` | oui |
| 4 | `shader-build-L1` | `shaders-et-pipelines.md` | les shaders écrits en Slang, compilés pour Metal, signés par la clé de la machine | `shader-L1` ; `bench-prep-shaders-metal` publié ; `core-lancements-ponctuels` ; l'amendement de précision de `workspace.md` (amendement 53) ; il **n'attend plus** d'amendement de `workspace.md` sur les essais sans carte (ils vont sous le garde `sealed-draw`) ; la part DXIL attend la question 7 | oui pour Metal et Vulkan |
| 4 | `noyaux-L1` | `gpu.md` | somme préfixe, tri, encodage des arguments (pour `rendu-L2`, pas pour la première image) | `gpu-L6` ; `shader-L1` | oui |
| 5 | `porte-chargement-modules` | `core.md` (amendement 90, point 5) ; `render-graph.md` (amendement 2) | la liste de chaque forme remise à `shader`, la porte attendue avant `mark_loading_done` | `core-porte-de-chargement`, `gpu-L6`, `graphe-L1`, `graphe-compilation-de-fond`, `shader-L1` | oui |
| 5 | `present-passe-finale` | `presentation.md` (P-R3) | la passe finale jouée dans l'image et copiée, en SDR | `shader-build-L1`, `graphe-sortie` | oui |
| 6 | **`rendu-L1`** | ce design | **la première image 3D** | tout ce qui précède, **sauf `noyaux-L1`** ; **avec `porte-chargement-modules`** | oui (par ses dépendances) |
| après | `graphe-accord-pipelines` | `render-graph.md` (§13.6 de `shaders-et-pipelines.md`) | le refus nommé d'un écart de cibles, les replis déclarés d'eux-mêmes | `graphe-L1`, `gpu-L6` | oui ; **hors du chemin** : la première image a un inventaire complet et n'emploie pas le repli |
| hors du chemin | `outils-lancer-avec-la-cle` | `workspace.md` (amendement 53) | l'éditeur et les exemples lancés en développement avec la clé de la machine, par `dev.program.launch` | `core-lancements-ponctuels`, `commandes-L6`, `shader-build-L1` | oui |
| hors du chemin | `metal-concurrence-porte`, `taches-pret-de-preparation` ; `metal-pipelines-asynchrones` (la forme asynchrone, mesurée contre le travail indivisible par B-GPU-7, la plus rapide gardée) | `gpu.md` (amendement 67 ligne 6), `ordonnanceur.md` (amendement 72) | la compilation concurrente maximale de Metal pendant une porte ; toute la machine pour préparer à l'écran de chargement (fils de préparation) | leurs lignes (`taches-pret-de-preparation` après `core-porte-de-chargement`, `shader-L1` et `gpu-L6`) ; prérequis d'aucun lot du chemin | oui |

4. **Ce que cela change à la date de la première image.** Deux lots courts s'ajoutent au chemin, `core-porte-de-chargement` (parallèle, à l'ordre 1) et `porte-chargement-modules` (court, après `shader-L1`) : sans eux, personne n'appelle `mark_loading_done` et la porte des pipelines ne retient pas le chargement (`core.md` amendement 90, point 1). `gpu-L6` attend en plus `core-travail-de-fond`, déjà un prérequis de `shader-L1`, à l'ordre 1 et dont l'amendement est validé. Aucun lot n'attend plus le mainteneur.
5. **Défauts, C-10 et C-11.** Un ordre de lots : sans objet pour D1 à D16 et pour C-10 et C-11 ; les lots nommés portent leurs défauts dans leurs designs.
6. **État de l'art (DEC-313) : sans objet**, vérifié le 2026-12-14 : un ordre de lots n'a pas de méthode propre ; les méthodes des lots nommés sont sourcées dans leurs amendements (`gpu.md` 67, `core.md` 90, `workspace.md` 53, `ordonnanceur.md` 72).

