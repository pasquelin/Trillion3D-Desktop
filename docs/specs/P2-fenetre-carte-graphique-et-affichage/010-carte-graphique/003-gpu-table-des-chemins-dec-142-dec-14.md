# gpu — 3. Architecture … 3.7 Le modèle de liaison unique (T-GPU-1, R1, EX-6, Q-4, Q-11) (partie 2/2)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 3.5 Table des chemins (DEC-142, DEC-148, T-EFX-28)

Pour chaque capacité : le chemin pris sur chaque plateforme, le repli, l'état, et le réglage
qui le force. « Conçu sans être mesuré » veut dire écrit, compilé et vérifié par la CI là où
un pilote logiciel le permet, sans chiffre. « À mesurer ici » veut dire que la machine de
mesure le portera et que le banc nommé le chiffrera : **aucune ligne n'est encore mesurée**,
aucun banc de cette couche n'ayant tourné. Chaque ligne se lit par `gpu.capability.list`
(chemin pris, forcé ou bloqué, et la raison) et **se force** : par le réglage nommé dans la
dernière colonne, sinon par `gpu.path.force`, réglage à clé dont la clé est le nom de la
capacité (entre crochets ci-dessous) et la valeur l'un des chemins de la ligne ou `off`
(§9). Une ligne qui n'a qu'un chemin par API n'a rien à forcer, et le dit. La colonne de Metal
vaut pour les cinq systèmes d'Apple du plancher (amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](001-gpu-sommaire-et-validation.md), DEC-252) : tvOS et visionOS y
prennent le même chemin que iOS, sous la même famille de carte ; aucun appareil ne les porte
ici, et leur part de chaque ligne est **conçue sans être mesurée** (DEC-142, DEC-148), même là
où la ligne dit « à mesurer ici ».

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS, iPadOS, tvOS et visionOS (Metal) | PlayStation | Autres (WebGPU, chemin 2 de l'export) | Chemin de repli | État | Forcé par |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|------------------------------|-----------------|------|-----------|
| liaison par tables (T-GPU-1) | tas de descripteurs indexés directement (modèle 6.6) | tas de descripteurs EXT ; sinon tampon de descripteurs ; sinon indexation (mise à jour après liaison) | Metal 4 : table d'arguments + tampon d'identifiants ; Metal 3 : tampon d'arguments de rang 2 | interface du kit | liaison bornée (tableaux, atlas, groupes) | chaîne de chaque colonne | Metal 4 et Metal 3 : à mesurer ici (B-GPU-1) ; le reste conçu sans être mesuré | `gpu.vulkan.binding`, `gpu.metal.api` |
| synchronisation entre files (T-GPU-3) | fences à valeur | sémaphores à compteur (noyau 1.2) | événements partagés | kit | une file, rien | file repliée | Metal : à mesurer ici (`bench/gpu-soumission`) ; conçu sans être mesuré ailleurs | un seul chemin par API ; le repli passe par `gpu.queue.*` |
| coupures dans une file (T-GPU-9) | barrières renforcées | `synchronization2` | Metal 4 : barrières de file et de passe ; Metal 3 : fences et barrières mémoire | kit | implicites | — | Metal : à mesurer ici (B-GPU-2) ; conçu sans être mesuré ailleurs | un seul chemin par API (Metal 3 contre Metal 4 : `gpu.metal.api`) |
| calcul asynchrone (R3) | file de calcul | famille de calcul distincte | seconde file, concurrence non établie | kit | absent | file principale | Metal : replié par défaut, à mesurer ici (B-GPU-3) ; conçu sans être mesuré ailleurs | `gpu.queue.compute` |
| file de copie | file de copie | famille de transfert | encodeur de copie sur une file à part | kit | absent | file principale | Metal : à mesurer ici (`bench/gpu-soumission`) ; conçu sans être mesuré ailleurs | `gpu.queue.copy` |
| file de fond à basse priorité (DEC-173) | file de calcul à la priorité globale « au repos » si le système l'accepte (priorité dynamique, M7) ; sinon priorité normale (aucune priorité basse à la création, M7), **et tranches bornées** comme sous Metal | priorité globale basse si `VK_KHR_global_priority` est lue (feuille de route 2022, K2) ; sinon tranches bornées | **aucune priorité de file trouvée** : tranches bornées après l'image | kit | absent | tranches bornées dans la file de calcul ou principale | Metal : tranches, à mesurer ici (`bench/offload`) ; conçu sans être mesuré ailleurs | `gpu.queue.background` |
| pilotage niveau 1 (T-GPU-11) | exécution indirecte à compte | dessin indirect à compte ; sinon multiple sans compte, zéros GPU | Metal 4 : tampon indirect encodé par le GPU, plage lue à une adresse GPU (A8) ; **Metal 3** : le même tampon, plage lue dans un tampon à un décalage, 16 384 commandes au plus par plage, une plage par tranche (A11) | kit | dessin indirect seul | boucle de dessins indirects | Metal 4 et Metal 3 : à mesurer ici (B-GPU-6) ; conçu sans être mesuré ailleurs | `gpu.indirect.max_level` |
| pilotage niveau 2 (T-GPU-12) | exécution indirecte avec constantes et tampons | commandes générées EXT (changement de shader) | tampon indirect dont chaque commande pose son pipeline (Metal 4 et Metal 3) | kit | absent | niveau 1 | Metal : à mesurer ici (B-GPU-6, partie niveau 2) ; conçu sans être mesuré ailleurs | `gpu.indirect.max_level` |
| pilotage niveau 3 (T-GPU-12, T-RND-13) | graphes de travail, module `gpu_work_graphs` éteint | `VK_AMDX_shader_enqueue`, expérience seulement | absent | — | absent | niveau 1 ou 2 | conçu sans être mesuré, bloqué sans le matériel | le module `gpu_work_graphs`, puis `gpu.indirect.max_level` |
| mesh et amplification | modèle 6.5, lancement indirect par exécution indirecte | `VK_EXT_mesh_shader`, indirect à compte | Apple7 ; indirect et dans un tampon indirect : Apple9 | kit | refusé à l'export, nommé (T-WEB-13) | calcul + dessin indirect (P3) | mesh direct : à mesurer ici en P3 (B1 de l'étude du rendu, `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`) ; indirect **bloqué ici** (Apple8) ; conçu sans être mesuré ailleurs | `gpu.mesh.mode` |
| mémoire de tuile (T-GPU-8) | passes de rendu toujours employées (actions de début et de fin, rejet ; suspension et reprise d'une liste à l'autre, M6) ; GPU à tuiles lu par l'architecture de l'adaptateur (M9) ; pas de relecture locale : les phases deviennent des passes successives | mémoire allouée paresseusement, relecture locale de rendu dynamique | cibles sans mémoire, mélange programmable, shaders de tuile | kit | fusion par l'export si permis | passes séparées | Metal : à mesurer ici (B-GPU-4) ; Vulkan et Direct3D 12 à tuiles : conçus sans être mesurés | `gpu.tile.mode` |
| alias des transitoires (T-GPU-10) `[alias]` | ressources placées | mémoire liée à un décalage | tas de placement | kit | absent | une ressource par transitoire | Metal : à mesurer ici (B-GPU-5) ; conçu sans être mesuré ailleurs | `gpu.path.force` (`placed`, `off`) |
| éparse (T-IO-9) `[sparse]` | ressources réservées, paliers lus | liaison éparse | textures éparses (Apple6), éparse à placement (Apple8, Metal 4) | kit | absent | table logicielle (P4) | capacité lue ; chemins en P4 : conçus sans être mesurés en P2 | `gpu.path.force` (`native`, `off`) |
| retour d'échantillonnage (T-IO-9) `[sampler_feedback]` | retour d'échantillonnage (paliers) | non trouvé | non trouvé | kit | absent | retour logiciel (P4) | capacité lue ; conçu sans être mesuré | `gpu.path.force` (`native`, `off`) |
| lecture directe d'un fichier vers la carte (T-IO-8) `[file_to_gpu]` | DirectStorage (bibliothèque chargée au lancement) | aucune | file d'entrée-sortie de Metal (A1 : « chargement rapide des ressources », Apple2) | kit | absent | lecture par `t3dd_io` puis envoi | chemins en P4 : conçus sans être mesurés en P2 | `gpu.path.force` (`native`, `off`) |
| rayons (T-GPU-17) | DXR 1.1 et 1.2 ; réordonnancement, micro-cartes d'opacité si lus | pipeline et requête KHR ; extensions de réordonnancement et d'opacité si lues | requêtes et intersecteur (Apple6), fonctions d'intersection (Apple9) | kit | refusé à l'export, nommé | repli logiciel (P3c) | capacités lues ; usage en P3c et P10, conçu sans être mesuré en P2 | `gpu.rays.mode` |
| matrices coopératives, produit scalaire empaqueté (T-RND-45) `[cooperative_matrix]` | capacités lues (modèles de shader récents) | `VK_KHR_cooperative_matrix`, produit scalaire entier (noyau 1.3) | matrices par groupe SIMD (Apple7), tenseurs (Metal 4) | kit | absent | calcul ordinaire | capacités lues ; usage en P3c, conçu sans être mesuré en P2 | `gpu.path.force` (`native`, `off`) |
| taux d'ombrage variable, densité de fragments (T-XR-4) `[variable_rate]` | taux d'ombrage variable, paliers lus (page de Microsoft non relue aujourd'hui) | `VK_KHR_fragment_shading_rate` (feuille de route 2026, K2) ; carte de densité de fragments si l'extension est lue | carte de taux de rastérisation, portée lue par l'appareil pour un nombre de couches donné (macOS 10.15.4, iOS 13, A14) | kit | absent | taux plein | capacité lue ; usage en P3 (T-XR-4), conçu sans être mesuré en P2 | `gpu.path.force` (`native`, `off`) |
| temps GPU (T-EFX-24) `[timing]` | requêtes d'horodatage | requêtes d'horodatage, étalonnage | Metal 4 : tas de compteurs ; Metal 3 : échantillons aux frontières d'étage | kit | requête d'horodatage si l'extension est accordée | début et fin de command buffer | Metal : vérifié ici par l'essai `timestamp_heap_returns_values` ; coût à mesurer ici (B-GPU-11) | `gpu.path.force` (`native`, `command_buffer`) |
| diagnostic de panne (T-GPU-16) | marqueurs écrits par le GPU, DRED | marqueurs, `VK_EXT_device_fault` et rapport d'adresses | marqueurs, état d'exécution par encodeur | kit | perte de l'appareil rapportée | marqueurs seuls | Metal : à mesurer ici (B-GPU-11) ; conçu sans être mesuré ailleurs | `gpu.diag.markers`, `gpu.diag.api_fault_trail` |
| cache natif de pipelines (T-GPU-5) `[native_pipeline_cache]` | bibliothèque de pipelines | cache de pipelines, binaires KHR si lus | archives binaires, archive Metal 4 | kit | absent | compilation au chargement | Metal : à mesurer ici (`bench/pipelines-chargement`) ; conçu sans être mesuré ailleurs | `gpu.path.force` (`native`, `off`) |
| plusieurs GPU (T-GPU-15) `[multi_gpu]` | tas partagés entre adaptateurs, fences partagées | mémoire et sémaphores externes | événements partagés, surfaces partagées | kit | absent | un GPU | conçu sans être mesuré, bloqué sans second GPU (B-GPU-10) | `gpu.path.force` (`native`, `off`) |
| surfaces partagées entre processus (T-EDI-1) `[shared_surface]` | ressources partagées par poignée | mémoire externe (descripteur de fichier, poignée) | surfaces partagées du système, événement partagé | kit | sans objet | copie par la mémoire du processeur | Metal : vérifié ici par l'essai `shared_surface_between_processes`, mesuré en P3b ; conçu sans être mesuré ailleurs | `gpu.path.force` (`native`, `cpu_copy`) |
| vues multiples, amplification (T-XR-3) `[multiview]` | instanciation de vues | multivue (noyau 1.1) | amplification de sommets (Apple6, 8 au plus) | kit | absent | une passe par vue | capacité lue ; usage P3, conçu sans être mesuré en P2 | `gpu.path.force` (`native`, `off`) |
| atomiques 64 bits `[atomic64]` | modèle 6.6 | `shaderInt64` et atomiques | complètes dès Apple9 ; min et max sur Apple8, macOS seulement (A1, note 7) | kit | absent | plan B en deux écritures 32 bits (DEC-146) | capacité lue ; conçu sans être mesuré | `gpu.path.force` (`native`, `off`) |
| progression garantie des fils de calcul `[forward_progress]` | non lue | non lue | Apple11 (A1) | kit | absent | algorithmes sans attente active | capacité lue ; conçu sans être mesuré | `gpu.path.force` (`native`, `off`) |
| HDR jusqu'à l'écran (T-LAT-12) `[hdr_output]` | espaces de couleur DXGI | `VK_EXT_swapchain_colorspace` | contenu à plage étendue, espace de la couche | kit | selon le navigateur | SDR visible | Metal : vérifié ici à l'écran par `examples/p2-fenetre` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) ; conçu sans être mesuré ailleurs | `gpu.path.force` (`native`, `off`) |
| session d'un casque (T-XR-1, amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](001-gpu-sommaire-et-validation.md)) `[xr_session]` | `XR_KHR_D3D12_enable` (appareil et file) | `XR_KHR_vulkan_enable` si l'instance d'OpenXR l'a, sinon `XR_KHR_vulkan_enable2` (instance, appareil physique, appareil, famille et rang de la file) | OpenXR ne sert pas sous Apple (DEC-251) ; **visionOS** : les services de composition, F34 (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](001-gpu-sommaire-et-validation.md)), sur l'appareil et, sous Metal 4, la file que la couche impose ; macOS, iOS, iPadOS, tvOS : aucun casque, bloqué par son nom | kit | absent | aucun (le module `xr` reste bloqué) | **bloqué**, pour chaque carte, tant qu'une ligne d'audit que sa fonction engage n'est pas lue (Vulkan : P113, P196, P197, P199, et P202, P203 pour la voie `XR_KHR_vulkan_enable2` ; Direct3D 12 : P113, P196, P197, P200, P201 ; Metal : P204 à P206), puis conçu sans être mesuré, bloqué sans casque | le module `xr` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) ; rien à forcer |

### 3.6 Appareils, adaptateurs, capacités, faits

- **`GpuSystem`** : ce que l'API du système montre (instance Vulkan, fabrique DXGI, liste des
  appareils Metal). Il liste les **adaptateurs** au démarrage et à chaque changement signalé
  (événement de changement d'adaptateurs de DXGI, observateur des appareils Metal là où il
  existe ; Vulkan : relecture à la commande `gpu.adapter.reread`). L'inscription et le retrait
  de ces avis passent par la fonction F26 de la frontière ; l'avis réveille le point de service,
  qui relit (`adapters`, F1).
- **`GpuAdapter`** : identité (fabricant, modèle, identifiant stable de l'adaptateur), genre
  (intégré, séparé, logiciel), mémoire unifiée ou non, budget, écrans qu'il pilote, et les
  **capacités** lues sans ouvrir d'appareil quand l'API le permet. **Sous Metal, trois faits ne
  se lisent que sous macOS** (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](001-gpu-sommaire-et-validation.md)) : basse consommation, amovible, sans
  écran (`isLowPower`, `isRemovable`, `isHeadless`) sont `API_UNAVAILABLE(ios)` dans les
  en-têtes de l'appareil de Metal, dans les SDK d'iOS, de tvOS et de visionOS 27.2, et marqués « Not
  applicable on Apple Silicon » sous macOS, dépréciés à macOS 27 (les quatre SDK de la machine,
  lus le 2026-11-29). Les lire sous ces systèmes enverrait un message que l'objet ne connaît
  pas, ce qui arrête le programme. Ils sont donc lus sous `cfg(target_os = "macos")` seulement ;
  sous iOS, iPadOS, tvOS et visionOS, ils valent `false` tous trois, sans lecture : ces faits ne
  servent qu'au choix entre plusieurs adaptateurs (`gpu.adapter.choice`) et à la liste, et ces
  systèmes n'en donnent qu'un (la liaison y remplace la liste des appareils par l'appareil par
  défaut du système, `objc2-metal` 0.3.2, `src/device.rs`, lu dans le cache le 2026-11-29) : la
  valeur ne change aucun choix. Sous macOS, le plancher ne garde que des puces d'Apple (§3.6,
  plancher), où Apple les dit sans objet : quand la liaison les retirera, ils vaudront `false`
  de même. La règle générale est à l'annexe du §10 (P207).
- **`GpuDevice`** : un par GPU ouvert (T-GPU-4 amendé : un par GPU, un seul par défaut ; la
  scène, l'interface et l'éditeur partagent le principal). Il possède ses files, sa mémoire,
  ses tables, son anneau de retrait, ses morceaux de bandes, ses anneaux d'envoi et de
  lecture, son fil de veille. Aucun singleton : deux appareils vivent côte à côte, et les
  essais en ouvrent plusieurs sur le backend de référence.
- **`GpuCapabilities`** : une valeur de l'appareil, jamais un tableau global (contre RHI-F14) ;
  familles et paliers, limites (tailles de tables, groupes, charge du mesh, profondeur des
  rayons, tailles de descripteurs Vulkan lues), files, mémoire, et pour chaque technique de la
  table des chemins : `PathState::{Taken(path), Blocked { reason }, Forced(path)}`.
- **`DriverIdentity`** : fabricant, appareil, version du pilote, version du système, version
  de l'API ; c'est la clé que `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` met dans son cache (EX-15 de sa spec).
  La version du système (`os_version`) vient, sous toutes les API, du fait `os.version` de la
  façade, lu une fois au démarrage, rangé par `t3dd_gpu` à la liste des adaptateurs : majeur,
  mineur et correctif sur 16 bits chacun, dans l'ordre de comparaison (`Fixed (format)`) ; une
  mise à jour du système change la clé, ce que le cache demande (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](001-gpu-sommaire-et-validation.md), ligne 35).
- **Faits publiés au registre des réglages** (`reglages.md` §3.6, ligne `gpu.*` réservée à ce
  design) : `gpu.adapter_count`, `gpu.unified_memory`, `gpu.memory.device_bytes`,
  `gpu.memory.budget_bytes` (relu à chaque changement de budget), `gpu.tile_based`,
  `gpu.render_pass_tier` (Direct3D 12 seulement, absent ailleurs),
  `gpu.api` (`metal4`, `metal3`, `vulkan13`, `vulkan14`, `d3d12`), `gpu.family` (texte : la
  famille Apple, le niveau Vulkan, le modèle de shader), `gpu.queue.async_native`,
  `gpu.indirect_level`, `gpu.mesh`, `gpu.rays`. Les réglages à défaut dérivé des autres
  designs les lisent (l'exemple de `reglages.md` §3.3 lit déjà `gpu.memory_bytes` : le nom
  exact publié est `gpu.memory.budget_bytes`, ce que §13.6 demande d'aligner).
- **Plancher.** Décidé par DEC-158 : Direct3D 12 au modèle de shader 6.6 avec barrières
  renforcées ; Vulkan 1.3 ; Metal 4 en voie principale dès que la famille et le système le
  portent, avec un chemin Metal 3 écrit. **Sous Apple, le plancher est décidé** (DEC-241,
  questions 4 et 5 du §13.4) : la famille de GPU **Apple7** au moins, et **macOS 15, iOS 18 et
  iPadOS 18** au moins ; **tvOS 18 et visionOS 2** y entrent sous la même famille (DEC-252,
  question 10 (a) du §13.4, amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](001-gpu-sommaire-et-validation.md)) : les ensembles de résidence, qui fondent ce plancher,
  existent dès ces versions (fiche `MTLResidencySet`, plateformes lues le 2026-11-29 : iOS et
  iPadOS 18.0, macOS 15.0, tvOS 18.0, visionOS 2.0), et la couche de présentation et son lien
  d'affichage y existent aussi (fiches `CAMetalLayer` : tvOS 9.0, visionOS 1.0 ;
  `CAMetalDisplayLink` : tvOS 17.0, visionOS 1.0, lues le même jour). Un système d'Apple sous sa
  version est refusé par son nom (`gpu.adapter_below_floor { missing: "system.version" }`), comme
  un adaptateur sous le plancher ; plus aucun système de Metal n'est « non décidé ». Ces deux
  systèmes sont **conçus sans être mesurés** tant qu'aucun appareil ne les porte (DEC-142,
  DEC-148) ; quels modèles d'Apple TV et de casque portent une puce de la famille Apple7 ou plus
  n'est pas vérifié ici (une puce A12 est Apple5 et reste refusée, *Metal Feature Set Tables*,
  lue). Les deux planchers sont de `t3dd_metal_bridge` (`APPLE_FAMILY_FLOOR`, et les nombres
  d'`APPLE_SYSTEM_FLOOR` : table des constantes, §9), vérifiés à l'ouverture : la famille,
  constante lue en production, par la question que l'appareil Metal pose sur ses familles ; le
  système par `system_meets_floor()`, dont l'appel porte les nombres d'`APPLE_SYSTEM_FLOOR`
  (cette table-là n'est compilée que pour les essais, ci-dessous), soit sa version lue au
  démarrage (par `objc2::available!` depuis les retouches de
  le amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](001-gpu-sommaire-et-validation.md), ci-dessous ; `operatingSystemVersion`, qui existe sur les cinq systèmes, n'est
  plus la lecture du plancher ; que visionOS y rende sa propre numérotation, 2.x, et non celle d'iOS, n'est pas
  écrit dans la fiche lue : non vérifié, §13.3) ; la cible de compilation, elle, n'est pas
  relevée au plancher (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](001-gpu-sommaire-et-validation.md), ligne 33, ci-dessous). **Le système lu, et son plancher** (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](001-gpu-sommaire-et-validation.md)) :
  le système est celui de la cible de compilation (iPadOS est iOS pour le compilateur : quatre
  entrées pour cinq systèmes), et sa version se compare à **son** entrée ; sous elle, le refus
  vient **avant tout appel à Metal**. **Le binaire d'iOS** tourne aussi sur un Mac à puce
  d'Apple et sur le casque (« iOS apps on Mac runs your unmodified iPhone and iPad apps »,
  *Running your iOS apps in macOS*, lue le 2026-11-29 ; `isiOSAppOnMac` et `isiOSAppOnVision`,
  en-tête des informations du processus, dans le SDK 27.2 de la machine, lu le même jour) ; quelle numérotation
  `operatingSystemVersion` y rend n'est écrit nulle part chez Apple (non vérifié, §13.3). La
  version ne se lit donc pas par `operatingSystemVersion`, mais comme Apple la lit pour ses
  propres contrôles de disponibilité, par la macro sûre `objc2::available!` (`objc2` 0.6.5,
  `__macro_helpers/os_version/apple.rs`, lu dans le cache le 2026-11-29) : pour un binaire d'iOS,
  elle lit la version d'iOS que le système hôte porte (`kern.iossupportversion`, posée sur un Mac
  et sur le casque qui font tourner une application d'iPad ; sur un iPhone, la version d'iOS
  elle-même), sinon la version du système ; un binaire d'iOS se compare donc à iOS 18 partout où
  il tourne, et aucun Mac sous macOS 15, aucun casque sous visionOS 2 n'est refusé à tort.
  **Une seule source pour le plancher, et ce qui décide** (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](001-gpu-sommaire-et-validation.md), ligne 33) : les quatre
  nombres du plancher ne sont écrits **qu'une fois**, dans l'appel d'une macro de la crate
  (`macro_rules!`, sans `unsafe`), qui en tire deux choses : la fonction qui décide en
  production, `system_meets_floor() -> bool`, un appel d'`objc2::available!` avec ces nombres
  (cette macro ne prend que des nombres écrits, pas une constante : sa définition, lue), et la
  table `APPLE_SYSTEM_FLOOR`, compilée pour les seuls essais. La crate n'a **aucune fonction à
  elle qui compare des versions** : `available!` ne rend qu'un booléen, et une comparaison gardée
  pour l'essai seul serait du code mort qui n'essaierait plus la production. Ce qui s'essaie : la
  table est le plancher décidé (DEC-241, DEC-252 ; ses nombres, écrits dans l'essai, sont son
  oracle, que le programme ne lit pas : changer le plancher est une décision, qui change l'essai
  avec lui), l'appel rend vrai sur la machine de l'essai, le refus a son code, et un système
  refusé l'est avant toute question à Metal ; la comparaison elle-même est celle d'`objc2`, que la
  crate ne réécrit pas. **Ce qu'elle coûte** : la cible de compilation n'est pas relevée au
  plancher (aucune variable de version minimale n'est posée dans le dépôt, constaté le
  2026-11-29 : celle du compilateur, plus basse, reste), donc la macro lit la version à
  l'exécution : une lecture du système (`sysctl`) au premier appel du processus, gardée par
  `objc2` dans un mot atomique, puis la lecture de ce mot à chaque appel (sa documentation et son
  source, lus) ; l'appel est fait à l'ouverture et à la liste des adaptateurs, hors image. Avant :
  un message à l'objet des informations du processus à chaque appel. Relever la cible de
  compilation écrirait les nombres une seconde fois, hors de la crate : non fait. **La crate-frontière
  ne lit ni ne publie de version** : `available!` n'en donne pas. Ce qui la demande,
  `DriverIdentity.os_version` (clé du cache des pipelines, §3.14), la prend au fait `os.version`
  que la façade lit une fois au démarrage (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, faits du socle) : `t3dd_gpu` la range
  dans l'identité de chaque adaptateur quand il les liste, hors image, sous **toutes** les API
  (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](001-gpu-sommaire-et-validation.md), ligne 35) ; aucune fonction de la frontière n'est demandée, et les nombres du
  plancher ne sont écrits nulle part ailleurs. Le même fait la dit à toute commande ;
  `gpu.adapter.list` dit le verdict de chaque adaptateur (`missing: "system.version"`), et le
  plancher de chaque système est au §9. Un appareil Metal au plancher porte donc toujours la liaison de rang
  2 et les ensembles de résidence (macOS 15 et iOS 18 les portent, A13) : la déclaration de nos
  tas par encodeur n'est pas écrite. **Un Mac à processeur Intel** (GPU de la famille Mac2, sans
  famille Apple) est **refusé par son nom** : `gpu.adapter_below_floor { missing:
  "gpu.family.apple7", reason: "Mac à processeur Intel (famille Mac2)" }`. Tout adaptateur sous le
  plancher est listé avec ce qui lui manque (`gpu.adapter.list` ; module bloqué, au journal du module, canal `gpu`, §15.10 ligne 159), jamais choisi en silence. **Le
  nom de ce qui manque** (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](001-gpu-sommaire-et-validation.md), ligne 12) est un chemin pointé, de la même forme que
  `system.version` : le fait publié (`gpu.family`, ci-dessus), suivi de la valeur demandée quand
  le fait est un choix parmi plusieurs (`gpu.family.apple7`) ; Vulkan et Direct3D 12 suivent la
  même forme (le niveau d'API ou le modèle de shader demandé derrière le fait publié).
- **Choix de l'adaptateur** (`gpu.adapter.choice`, défaut `auto`) : l'adaptateur qui pilote
  l'écran de la fenêtre s'il est « haute performance » ; sinon l'adaptateur haute performance,
  et le coût de la copie de présentation entre adaptateurs se mesure par les marqueurs de
  latence (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`). Le choix se force par identifiant ou par rang.


### 3.7 Le modèle de liaison unique (T-GPU-1, R1, EX-6, Q-4, Q-11)

**Ce que voit un shader.** Deux tables par appareil : la **table des ressources** (vues de
textures, vues de tampons, structures d'accélération) et la **table des échantillonneurs**.
Un shader lit `table[indice]`. Les indices arrivent par un **bloc de données poussées** de
`gpu.push_data_bytes` octets (réglage de build : sa taille entre dans la forme des shaders),
ou par des tampons que le GPU lit (le cas normal du rendu piloté par le GPU : les indices
sont dans la scène GPU). Le défaut, 128 octets, est le minimum que Vulkan garantit pour les
constantes poussées (`standard:`) ; un appareil qui offre moins est sous le plancher.

**Ce que voit le moteur.** `BindIndex(u32)` et `SamplerIndex(u32)`, obtenus en créant une
vue ; rien d'autre. Ni jeu, ni disposition, ni emplacement, ni table d'arguments.

**Écriture d'une case, sans copie ni rendez-vous (Q-11, RHI-F17, CL-3, CL-15).** Une case
libre est prise dans une file de cases libres sans verrou (`BoundedQueue<u32>` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
remplie à l'ouverture) ; son descripteur s'écrit **directement dans la mémoire de la table
visible du GPU**. Une case n'est rendue à la file qu'après le retrait au compteur (§3.12) : le
GPU ne lit donc jamais une case pendant qu'on l'écrit, et aucune copie du tas n'est jamais
faite. **Seule la crate-frontière écrit dans les tables** : la création d'une vue lui donne la
case, elle y écrit le descripteur et note le lien case, vue, ressource ; elle refuse une case
déjà occupée. Au rendu d'une vue, **la frontière elle-même écrit un descripteur nul dans sa
case, puis attend que le GPU ait fini tout ce qui a été soumis jusque-là, et seulement ensuite
détruit l'objet natif** (§3.12, rendu en deux temps) ; la case revient alors à la file des
cases libres. Un indice périmé lu par un shader lit donc la vue vivante (avant l'écriture du
nul) ou une case vide (après), jamais une mémoire rendue (Direct3D 12
définit la lecture d'un descripteur nul, Vulkan quand la fonction de descripteur nul de son
extension de robustesse est lue ; ailleurs, et sous Metal, la case reçoit la vue d'une
ressource neutre de l'appareil, créée à l'ouverture). Une table pleine refuse la vue (`gpu.table_full`, avec la taille et le réglage qui la
fixe) ; elle ne grandit jamais en marche.

| Réalisation | Table des ressources | Échantillonneurs | Données poussées | Résidence |
|-------------|----------------------|------------------|------------------|-----------|
| Direct3D 12 | un tas visible du shader, indexé directement (modèle 6.6) ; descripteurs écrits à leur case | tas d'échantillonneurs indexé directement | constantes de racine | résident par défaut ; sous pression, les tas de chargement progressif sont évincés après leur dernier usage au compteur et rendus résidents avant usage (§3.8) |
| Vulkan, tas EXT | tas de ressources en mémoire que nous gérons, descripteurs écrits par lots, tailles lues | tas d'échantillonneurs | données poussées du tas | mémoire résidente ; priorités et mémoire paginable si l'extension est lue |
| Vulkan, tampon EXT | tampon de descripteurs, décalages lus | idem | constantes poussées | idem |
| Vulkan 1.3 seul | un grand jeu à mise à jour après liaison, lié une fois | idem | constantes poussées | idem |
| Metal 4 | un tampon d'identifiants (identifiant GPU de chaque texture et de chaque vue d'un pool de vues, adresse GPU de chaque tampon) ; **une** table d'arguments par genre d'encodeur, qui ne porte que l'adresse de ce tampon, celle des échantillonneurs et celle des données poussées | tampon d'identifiants d'échantillonneurs | adresse d'une tranche de l'anneau d'envoi, posée dans la table avant le dessin | **un** ensemble de résidence par appareil, qui contient nos tas, posé sur chaque file une fois ; la couche de présentation garde le sien pour ses images (§3.2 P-9) |
| Metal 3 | tampon d'arguments de rang 2 de la même forme | idem | octets en ligne de l'encodeur (4 Ko au plus, A1) ; *(amendement [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](001-gpu-sommaire-et-validation.md) : l'adresse du bloc dans l'anneau d'envoi, liée sur l'encodeur, sans copie)* | ensemble de résidence, toujours : le plancher des systèmes d'Apple (macOS 15, iOS 18, DEC-241) le porte (A13) ; la déclaration de nos tas par encodeur n'est pas écrite |
| WebGPU (contrat, §3.24) | liaison bornée : tableaux de textures, atlas, groupes en nombre borné | idem | constantes en tampon | sans objet |

**Les échantillonneurs, précision du 2026-12-22 (lot `gpu-echantillonneurs-metal`).** Un
échantillonneur suit la règle d'une vue : une case, une écriture par la frontière, un rendu en
deux temps.

1. *Une seule case par description vivante* (choix du 2026-12-22, délégation du mainteneur,
   issue #145). Une demande égale à une description vivante rend la même case et le même
   `SamplerId`, avec un emploi de plus. Chaque `destroy` rend un emploi. La case part en retrait
   au dernier emploi, et revient à la table quand la carte a fini les images en vol. Une
   description dont l'échantillonneur est en retrait reçoit une case neuve.
   - *Le compte* est celui des dépendants, dans le mot d'état de la case. Rendre le dernier emploi
     et marquer le retrait sont un seul échange : aucun emploi ne se prend sur un échantillonneur
     qui part. `destroy` ne prend aucun verrou.
   - *La fin des images* est prouvée par la réalisation, comme pour une vue. Elle compte les listes
     que la carte a reçues : une panique après l'envoi (§3.10) ne rend donc pas la case trop tôt.
     L'empreinte d'une passe suit la case de l'échantillonneur que ses commandes nomment (spec 012,
     §3.13) : une bande gardée ne lit jamais une case passée à une autre description.
   - *La création* se fait hors de l'image, une à la fois, sous un verrou à elle. Elle parcourt les
     échantillonneurs tenus. Une demande égale n'alloue rien. Il y a 216 descriptions différentes :
     le parcours reste court, et une table de recherche n'apporterait rien.
   - *Un propriétaire* rend chaque emploi une fois. Le même `SamplerId` sert à tous : un `destroy`
     de trop rend l'emploi d'un autre.
2. *La case vide* garde l'échantillonneur neutre de l'appareil : celui de la description par
   défaut (le texel le plus proche, le bord répété). Il est fait à l'ouverture et vit autant que
   la table.
3. *Sous Metal*, chaque case porte 64 bits : le `gpuResourceID` de l'échantillonneur, fait avec
   `supportArgumentBuffers`. Chaque passe de dessin et de calcul lie la table entière à la
   liaison 1. Un échantillonneur n'a pas d'allocation : il n'entre pas dans l'ensemble de
   résidence.
4. *Tous les champs* de `SamplerDesc` ont leur valeur native sur tout appareil du plancher.
   Une création que l'interface native refuse rend `gpu.native_refused`, et la case redevient libre.
5. *Le nombre d'échantillonneurs différents* est borné par `gpu.table.sampler_slots` seul.

**Taille des tables.** Le défaut de chacune est dérivé (§9).

- `gpu.table.resource_slots` : la plus petite de la limite lue de l'appareil et d'une règle sur le
  budget mémoire. Sur la machine de mesure, la limite lue est d'un million de textures par étage
  (Apple8, §3.2) : la règle donne la valeur, jamais ce nombre écrit.
- `gpu.table.sampler_slots` : la plus petite de la limite lue de l'appareil et du plafond
  `gpu.table.sampler_slots_ceiling`, 2 048 par défaut (choix du 2026-12-22, délégation du
  mainteneur, issue #145). Le budget mémoire n'entre pas dans cette règle : le nombre de
  descriptions borne le besoin. Sans plafond, une carte qui annonce 500 000 cases ferait une table
  de plusieurs Mio et ralentirait l'ouverture. Une taille écrite par le projet passe le plafond,
  jamais la limite de l'appareil.

**État de l'art des tables d'échantillonneurs**, vérifié sur internet le 2026-12-22 (DEC-313).

| Technique | Source | Retenue ? |
|-----------|--------|-----------|
| un seul tas par appareil, une case par description, un compte des emplois ; taille = min(limite de l'appareil, plafond de 65 536) | `wgpu`, https://github.com/gfx-rs/wgpu/blob/trunk/wgpu-hal/src/dx12/sampler.rs | oui pour le partage, le compte et la forme de la règle ; la case attend en plus la fin des images en vol |
| 2 048 échantillonneurs au plus dans un tas visible des shaders | Direct3D 12, https://learn.microsoft.com/en-us/windows/win32/direct3d12/hardware-support | oui : le défaut du plafond |
| 4 000 créations au moins, comptées par appareil (`maxSamplerAllocationCount`) | Vulkan, chapitre des limites, https://docs.vulkan.org/spec/latest/chapters/limits.html | le plafond reste dessous |
| échantillonneurs écrits par l'application dans un tas à elle (`VK_EXT_descriptor_heap`) | https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_descriptor_heap.html | déjà la première voie de Vulkan ; la règle du partage vaut pour elle |
| échantillonneurs fixes, écrits dans le shader ou la signature | mêmes pages | non : la description vient du projet, et changer un filtre recompilerait un shader |

**Ce que coûte une liaison en image.** Rien par ressource : Metal 4 lie une table par
encodeur, Direct3D 12 et Vulkan lient le tas une fois par liste. Le seul coût par dessin est
celui des données poussées, quand un dessin en a. Ces liaisons (tas visible des shaders, tas
ou tampon de descripteurs, table d'arguments, tas déclarés par encodeur sous Metal 3) sont
posées par la frontière seule, au début de chaque liste ou encodeur, avant tout dessin ou
lancement (P138 de l'annexe du §10).

