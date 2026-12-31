# Géométrie dense : essais, défauts, chemins par plateforme, commandes et alternatives

La géométrie dense est le sous-module `render_dense` du module `render` : hiérarchie de paquets, choix du détail par groupe, résidence par groupe, disque compressé, dessin logiciel des triangles minuscules. Les points de cette partie sont numérotés comme dans toutes les références du design (« point 4.2 », « point 11 bis »).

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
    - `bench/scene-geometrie-massive` : CMP-2, mesuré contre ses budgets (point 10).

13. **Les seize défauts.**

    | # | S'applique ? | Réponse | Vérification |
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

    **Risques de `021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md`** : GDN-R1 : racines dans le budget, refus par code ;
    GDN-R2 : anticipation par la marge et le mouvement ; GDN-R3 : budget de temps, lectures parallèles,
    aucune allocation par bloc dans l'image ; GDN-R4 : D16 ; GDN-R5, GDN-R9 : recettes fixes, deux chemins
    de tramage ; GDN-R6 : `dense_settle`, régions grossières, compteurs ; GDN-R7 : un paquet, jamais
    l'objet ; GDN-R8 : aucun seuil relevé par la charge, un budget trop petit montre plus grossier, dit ;
    GDN-R10 : 32 bits ; GDN-R11 : budget de construction ; GDN-R12 à R14 : P10. **Exigences** : EX-1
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
    repli tourne toujours. La machine de mesure n'est jamais le cas général ; les chiffres de la géométrie dense sont des estimations valables pour toutes les plateformes, sauf ceux qui nomment un
    exemple (l'écran, la bande passante), et les mesures du banc vaudront pour leur seule machine.

    | Capacité demandée | Windows (D3D12) | Linux et Android (Vulkan) | macOS, iOS, iPadOS (Metal) | Xbox, PlayStation et autres consoles | Export web (WebGPU) | Repli | État |
    |-------------------|-------------------------|---------------------------|------------------------------|-------------|---------------------|-------|------|
    | parcours par tours | oui | oui | oui | kit | oui | — | Metal : à mesurer ici ; autres : conçus |
    | parcours par fils persistants | permis, attente bornée, barrières du producteur et du lecteur ; la garantie, lue si la demande (c) aboutit, lève la borne | permis (le modèle mémoire et sa portée appareil sont requis par Vulkan 1.3, le plancher de `010-carte-graphique/001-gpu-sommaire-et-validation.md`) | permis si le langage lu est MSL 3.2 ou plus (macOS 15, iOS 18) **et** la carte une carte d'Apple ; sinon, par tours (Mac à carte séparée) ; garantie lue dès Apple11 | kit | **par tours seulement** (atomiques relâchés, aucune barrière de portée appareil) | par tours (relais à la fin de chaque lancement) | écrit partout ; choisi carte par carte par la mesure |
    | arité lue de la largeur SIMD (G-R1) | largeur des vagues | taille de sous-groupe | largeur d'exécution | kit | sous-groupes si accordés | le réglage | conçu |
    | lecture du format (opérations de bits) | `countbits`, `firstbithigh` | `bitCount`, `findMSB` | `popcount`, `clz` | kit | `countOneBits`, `firstLeadingBit` | format du §3.7 | Metal : à mesurer ici |
    | lecture du disque | DirectStorage (demande (b)) | `io_uring` (Linux) ; lecture asynchrone du système (Android) | `MTLIOCommandQueue` (demande (a)) | kit (DirectStorage et décompresseur matériel sur Xbox) | lecture du navigateur | tâches bloquantes de la famille de service, puis `t3dd_io` | repli : écrit partout ; chemins natifs : conçus, demandes (a) et (b) |
    | couche générale décompressée par le système ou la carte | **après `flux-gdeflate`**, GDeflate par DirectStorage (demande (b)) | **après `flux-gdeflate`**, `VK_EXT_memory_decompression` ou `VK_NV_memory_decompression`, sinon le noyau GDeflate publié (Apache-2.0) porté en Slang (demande (b)) | la file de Metal, sur **sa variante du conteneur** (`lz4`, `lzBitmap`) | décompresseur matériel de la console | — | décodée sur les tâches de fond | conçus ; macOS : à mesurer ici |
    | codage de disque | sur la carte (`dense_decode.slang`) quand la couche y est décodée, sinon tâches de fond | idem | tâches de fond (mémoire unifiée), ou la carte | selon le kit | tâches de fond | tâches de fond | écrit partout ; temps de carte compté |
    | ressources éparses | réservées, liées par tuiles | liaison éparse, lue | à placement, Metal 4, Apple8 et plus | kit | absent | réserve de blocs sous-allouée sans miroir (point 4.7) | P10 ; la réserve sous-allouée est le chemin de P3 partout |
    | dessin logiciel par atomique de 64 bits | modèle 6.6 : tampons bruts ; textures typées si accordées | `shaderBufferInt64Atomics` ; images par `VK_EXT_shader_image_atomic_int64` (`shaderImageInt64Atomics`), lus | Apple8 macOS : minimum et maximum ; Apple9 et plus : partout | kit | absent | plan B en deux passes de 32 bits, ou circuit seul | Metal macOS : à mesurer ici ; iOS d'Apple8 : plan B ; autres : conçus |
    | plan B en deux passes de 32 bits | oui | oui | oui | kit | oui | circuit seul | essayé sur la référence |
    | mémoire partagée ou séparée pour l'envoi des blocs | selon l'adaptateur | type lu | partagée sur les puces d'Apple | kit | non | copie au point de service | partagée : mesurée ici ; séparée : conçue |

    **Les demandes à `010-carte-graphique/001-gpu-sommaire-et-validation.md`** (leurs numéros accordés à la fusion par l'agent qui conduit ; leur texte) :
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
    Chacune s'écrit en amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, validé par l'agent qui conduit (DEC-233) ; sans elle, son
    chemin est bloqué et dit, et le repli tourne.
    **L'amendement de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`** (le module connu ; numéro accordé à la fusion) : « la table des modules
    connus (§3.2) gagne `render_dense`, sous-module de `render`, pris par défaut dans les hôtes « jeu » et
    « éditeur », jamais par l'hôte « serveur » ; non pris, son code n'est pas dans le jeu livré ».

15. **Surface de commande** (lignes du §9).

    | Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
    |---------------------|-----------|----------|-------|:---:|-----------------|
    | ✎ `render.mesh.get` | `mesh` | **en plus** : la hiérarchie (niveaux, groupes, paquets, nœuds, profondeur, octets par triangle de source en mémoire et sur disque, racines, groupes résidents, groupes calés, temps de construction, conteneur), ou pourquoi il n'y en a pas | lecture | non | — |
    | ✎ `render.scene.get` | `device?` | **en plus** : mémoire résidente des maillages à hiérarchie (racines, blocs, place perdue, tableaux), le budget et sa règle, temps de flux par image, chemin de lecture pris, demandes pendantes, bits de la vue | lecture | non | — |
    | ⊕ `render.mesh.rebuild` (`render_dense`) | `mesh` | numéro de la construction | reconstruit en fond ; l'ancien reste dessiné jusqu'au point de service qui pose le neuf | non | `render.mesh_ready`, `render.mesh_failed` |
    | ✎ `render.cull.read` | `view?`, `images?` | **en plus** : tours, nœuds par tour, rejets, groupes à affiner, paquets de la coupe, paquets et triangles par voie, pixels du dessin logiciel, débordements par cause, régions grossières, instances en racines seules, groupes plus grossiers faute de résidence | lecture | non | — |
    | ✎ `render.debug.view` (`render_diag`) | `mode` | **en plus** : `meshlets` (les paquets de la coupe pour un maillage à hiérarchie), `meshlet_groups`, `cut_level`, `residency`, `raster_path` | une passe de diagnostic | non | — |
    | ✎ `render.policy.list`, `render.policy.set`, `render.policy.measure` | `key` | **en plus** : `micro_raster`, `soft_clear`, `traversal`, `traversal_occlusion`, `disk_codec` | comme au §9 | non | `render.policy_measured` |
    | ✎ `render.status` | — | **en plus** : `render_dense` pris ou non, chaque chemin du point 14 et sa raison | lecture | non | — |

    **Événement neuf** : `render.mesh_trimmed`, avec sa cause (`budget_full` : le budget est plein de blocs récents ; `discrete_chain` : un maillage sur sa chaîne discrète n'a que ses niveaux grossiers ; f-d). **Code neuf** : `geometry.build_over_budget`. Rien n'est
    accessible seulement par l'interface.

16. **C-10 et C-11.** **C-10** : le coût de la géométrie suit les pixels, plus la taille de la source ;
    les triangles minuscules passent par le calcul là où il gagne ; sur les cartes à tuiles, les grands
    gardent l'élimination des surfaces cachées ; une vue immobile ne coûte rien. Mesuré par
    `bench-scene-massive` ; tout chiffre ci-dessus est un ordre de grandeur jusqu'à lui. **Mémoire résidente,
    disque, temps de construction, arrivée du détail** : des planchers de `bench-scene-massive`. **C-11** :
    normales et coordonnées de 16 bits, tangentes gardées, marge, jamais un trou, précision au millimètre ;
    l'image **fidèle** à la référence unique, sous un écart FLIP à fixer, est un plancher de `bench-scene-massive` ; C-11
    au sens de `docs/regles/05` reste « non mesuré » en P3 (DEC-074).

17. **Alternatives rejetées.**

    | Alternative | Pourquoi non |
    |-------------|--------------|
    | Avancer tout P10 | rien d'autre n'est nécessaire aux planchers de CMP-2 ; des mois de plus |
    | Garder le détail objet par objet seulement | perd sur « énorme maillage » ; refusé par DEC-319 |
    | Tout garder résident | 1,5 à 2,8 Gio pour 10⁸ triangles, contre un budget d'environ 528 Mio |
    | Écrire les demandes pendant le parcours, avant l'occlusion | la mémoire suivrait les couches cachées : de 0,4 à 2,7 Gio (point 4.7) |
    | Un budget fixe tiré de l'écran de la machine de mesure | DEC-148 : la mémoire doit suivre l'écran lu |
    | Un format de fichier propre, sans compression | engagerait P4 contre T-IO-6 et prendrait environ 18 octets par triangle, contre un budget de 11 |
    | Le format en mémoire tel quel sur disque, sous une couche générale | des champs qui ne tombent pas sur l'octet desservent la couche ; d'où des flux alignés et rangés par sorte |
    | Prendre les codecs de meshoptimizer ou le kit DGF comme dépendance | DEC-146 ; ils restent les étalons, leurs idées sont prises dans notre codage |
    | Tenir la mémoire par un format à 10 bits | moins fidèle que le format validé ; « la beauté prime » ; option mesurée |
    | Un seul chemin de lecture (la file de Metal) | précision du mainteneur : tous les OS ; chaque plateforme a le sien, et le repli |
    | Une résidence par niveau entier | la vue n'en voit qu'une part |
    | Un arbre de quatre enfants par niveau, puis un arbre d'arbres | plus de tours |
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
    - **Trillion3D** : **retenu** : le plus grand axe (D-5), l'erreur monotone et les parties
      minces (D-3, D-4), la résidence fermée (D-11, ici par groupe), les listes à marge (D-13), le codec de
      pages à références entre paquets (ici dans un groupe), le lot d'installation (D-10, ici sous un budget
      de temps). **Plus tard** : le bord de coupe verrouillé (D-1) pour les tuiles de P6c et les pièces de
      P4. **À nous** : la forme de la hiérarchie, son arbre, le simplificateur, la pression du réservoir,
      les noms et les défauts des précisions, à prouver par nos bancs.
      **Indices**, à mesurer en natif : ses groupes de 8 à 32 paquets, son seuil d'un pixel, son éviction par dernier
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
      (vérifié par `bench-prep-tramage-micro`) ; les mesures de CMP-2 (mémoire résidente,
      disque, construction, arrivée du détail : au mainteneur, au lot `bench-scene-massive`) ; le coût de
      lecture du format sur la carte ; la taille réelle des bandes de l'ordonnanceur glouton et de notre
      codage de disque ; la licence exacte du kit DGF et de FLIP (outils du banc) ; Surace et al. 2023 (non relu) ; le débit du noyau GDeflate porté en
      Slang, et sur quelles cartes `VK_EXT_memory_decompression` existe.
    - **Brevets** : la recherche de brevets ne relève rien sur ces sujets ; ce n'est pas une preuve
      d'absence : la recherche de brevets est une condition des lots sur la carte.
    - **Rédaction** (f-12) : « erreur géométrique » veut dire partout l'erreur pondérée par les attributs.
    - **`docs/specs/A-FAIRE-DANS-L-ORDRE.md`** : remis comme sur `develop` (f-h) ; l'agent qui conduit écrit l'état.
    - **Le codeur de `ruzstd`** : ses niveaux et son taux sont à vérifier au lot ; le chiffre de décodage
      de `lz4_flex` et `ruzstd` sur nos blocs n'est pas publié : mesuré par `bench/geometrie-compacte`.
    - **La part retirée par les écarts** sur des sommets déjà quantifiés (30 à 40 % supposés) n'a aucune
      source : c'est elle qui fait du disque un disque nettement sous le budget, ou juste dessous.
    - **Questions, tranchées par l'agent qui conduit le 2026-12-14 (DEC-090)** : (1) la mémoire de CMP-2 :
      sans objet, la résidence et le codage de disque sont avancés ; (2) le maillage de la scène : une
      recette à graine fixe qui imite une numérisation, exportée en glTF ; (3) une recherche de brevets
      avant le code des lots sur la carte ; (4) `render_dense` pris par défaut ; (5) la part du chargement
      par pages, le format en 16 bits, la référence unique d'image (seconde conformité) ; (6) les
      demandes après l'occlusion, les listes de rejet par défaut, la compression sur disque avancée, la
      liste honnête du point 11 bis, le budget par pixel, le repère tangent compact, les fils persistants
      écrits et bloqués (troisième conformité) ; (7) un bloc par groupe, de taille variable ; des dépendances de compression en Rust pur, `lz4_flex` et `ruzstd` ; les fils persistants permis partout par l'attente bornée ; le disque visé sous 11 octets par triangle, écrit « visé, à mesurer » tant qu'aucun banc ne le montre (quatrième conformité) ; (8) la réserve sans miroir, sous-allouée par l'allocateur de `010-carte-graphique/001-gpu-sommaire-et-validation.md` (cinquième et sixième conformités) ; **le défaut `grow` de `render.dense.resident_overflow`** : garder l'image plutôt que le budget quand la réserve déborde, la réserve grandissant par pages jusqu'au budget de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; c'est un choix entre la mémoire et l'image, qui revient au mainteneur s'il le veut autrement (septième conformité).



#### Décision sur le conteneur de la géométrie dense (T-IO-6)

- **Texte de la décision à inscrire dans l'ancien registre des décisions (archive)** (M-6 ; l'agent qui conduit l'inscrit à la
  validation) : « T-IO-6, géométrie dense (`001-renderer-sommaire-et-validation.md` géométrie dense) : le conteneur range **un bloc
  de taille variable par groupe de paquets**, et non des blocs fixes de 64 Kio, pour une résidence au
  grain du groupe (16 à 18 Kio) ; un bloc de plus de 64 Kio n'est coupé que pour la couche générale.
  Sous Apple, une **variante de plateforme** du conteneur est écrite dans le format de la file
  d'entrées-sorties de Metal (morceaux de `render.dense.metal_chunk_kib`, méthodes `lz4` et
  `lzBitmap`, hors de la liste de T-IO-6). Le sommaire et les blocs de géométrie restent les mêmes
  partout. »
