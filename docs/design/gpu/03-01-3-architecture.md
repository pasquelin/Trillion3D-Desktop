# gpu — 3. Architecture … 3.7 Le modèle de liaison unique (T-GPU-1, R1, EX-6, Q-4, Q-11)
Index : [gpu.md](../gpu.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```text
 render graph (P2), renderer (P3), effets, physique d'effets, son, interface, éditeur
        │  enregistrent sur les workers de frame, en parallèle, sans toucher un objet natif
        ▼
 t3dd_gpu — le modèle unique, en Rust sûr
   appareils et capacités │ mémoire (tas, sous-allocation, anneaux) │ tables de liaison
   files logiques et compteurs │ bandes de commandes │ anneau de retrait │ lectures
   temps GPU │ marqueurs et rapports │ vérificateur strict (développement) │ commandes, réglages
        │  bandes encodées par blocs équilibrés ; un nœud exclusif soumet ; un fil de veille endormi
        ▼
 dyn DeviceBackend — un appel par bande, par ressource créée, par soumission ; jamais par commande
   ├─ t3dd_gpu_metal  ──► t3dd_metal_bridge  (objc2-metal, objc2-quartz-core)
   ├─ t3dd_gpu_vulkan ──► t3dd_vulkan_bridge (liaisons Vulkan, §10)
   ├─ t3dd_gpu_d3d12  ──► t3dd_d3d12_bridge  (windows)
   ├─ backend de référence (dans t3dd_gpu, option `reference-backend`) : exécute les bandes sur le processeur, pour les essais
   └─ backend d'une console : dans le dépôt du constructeur, même contrat, même jeu d'essais
```

Cinq idées portent le design.

1. **Un modèle, des réalisations minces, peu d'état par ressource en production.** Le render
   graph sait ce que chaque passe lit et écrit ; il émet des **coupures de synchronisation**
   groupées par passe. La couche les exécute sans en déduire aucune (T-GPU-9) ; pour la sûreté,
   elle ne garde que la disposition des images qui en changent et le dernier accès déclaré de
   chaque ressource, qu'elle compare aux coupures reçues (DEC-241, §3.9, écart partiel du §13.1).
   Un vérificateur strict, en développement, rejoue tout contre le modèle le plus exigeant.
2. **La bande de commandes.** Une commande est quelques mots écrits dans un morceau réservé ;
   elle ne contient que des poignées et des nombres, jamais un pointeur, jamais un objet à
   détruire. L'encodage en commandes natives se fait par blocs de bandes, en parallèle, au moment
   de soumettre. Une bande que rien n'a changé n'est ni réécrite ni, là où l'API le permet,
   réencodée (D16).
3. **Les compteurs de file sont la seule synchronisation et la seule durée de vie.** Chaque
   file logique a un compteur monotone de 64 bits. On attend une valeur, on signale une
   valeur ; une ressource détruite est rendue quand chaque file a dépassé la valeur où elle
   a pu la voir. Un seul mécanisme pour toutes les réalisations : `t3dd_gpu` en tient l'ordre,
   la crate-frontière en tient la preuve (§3.12).
4. **Un seul modèle de liaison.** Deux tables (ressources, échantillonneurs), lues par indice
   ; un petit bloc de données poussées ; la résidence déclarée par tas, une fois. Aucun
   « jeu », aucune « disposition », aucun « emplacement » dans l'API du moteur (R1).
5. **Rien n'attend dans une image.** La soumission est un appel non bloquant fait par un nœud
   exclusif ; la fin du travail est lue par un fil de veille par appareil, qui dort sans
   délai quand rien n'est en vol ; les lectures passent par des anneaux ; une attente bornée
   n'existe que pour les outils, hors des fils de l'image.

**Ce qui n'existe pas ici, volontairement** (contre les constats de la spec) : pas de thread
d'encodage ni de thread de soumission dédié (RHI-F3), pas de liste « immédiate », pas de
commande polymorphe ni de fermeture recopiée (RHI-F1), pas de verrou de ressource ni de
rendez-vous, pas de drapeau de contournement d'un backend dans l'API (RHI-F11), pas de
singleton ni de tableau de capacités global (RHI-F14 : les capacités sont une valeur de
l'appareil), pas de deuxième file de suppression propre à un backend (RHI-F12).

### 3.2 Ce que la documentation des plateformes établit (étape 2 du déroulé)

Vérification faite le **2026-11-27** dans la documentation à jour, pour les quinze points
P-1 à P-15 de `docs/specs/rhi.md` §15 et les trois points `[à vérifier en P2]` de
`docs/regles/03-techniques-de-pointe.md`. Chaque affirmation dit sa source ; ce qui n'a pas
pu être établi est écrit « non établi », avec ce qui le lèverait. Un fil de forum n'est
jamais une source d'autorité : il est cité comme indice.

**Sources lues** (consultées le 2026-11-27) :

| Repère | Source | Adresse |
|--------|--------|---------|
| A1 | Apple, *Metal Feature Set Tables*, version datée du 23 octobre 2026 (18 pages ; lues : pages 1 à 12) | https://developer.apple.com/metal/capabilities/ (sert le PDF) |
| A2 | Apple, *Understanding the Metal 4 core API* | https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api |
| A3 | Apple, *Resource synchronization* | https://developer.apple.com/documentation/metal/resource-synchronization |
| A4 | Apple, *Using the Metal 4 compilation API* | https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api |
| A5 | Apple, *Metal binary archives* | https://developer.apple.com/documentation/metal/metal-binary-archives |
| A6 | Apple, *Tailor your apps for Apple GPUs and tile-based deferred rendering* | https://developer.apple.com/documentation/metal/tailor-your-apps-for-apple-gpus-and-tile-based-deferred-rendering |
| A7 | Apple, *CAMetalLayer* | https://developer.apple.com/documentation/quartzcore/cametallayer |
| A8 | Apple, fiche `executeCommands(buffer:indirectBuffer:)` de l'encodeur de rendu de Metal 4 (macOS 26, iOS 26 ; lue en entier le 2026-11-27) ; *Indirect command encoding* (lue en entier) ; *Encoding indirect command buffers on the CPU* (lue en entier) | https://developer.apple.com/documentation/metal/mtl4rendercommandencoder/executecommands(buffer:indirectbuffer:) ; https://developer.apple.com/documentation/metal/indirect-command-encoding ; https://developer.apple.com/documentation/metal/encoding-indirect-command-buffers-on-the-cpu |
| A11 | Apple, fiche `executeCommandsInBuffer:indirectBuffer:indirectBufferOffset:` de l'encodeur de rendu d'avant Metal 4 (macOS 10.14, iOS 13 ; lue en entier) | https://developer.apple.com/documentation/metal/mtlrendercommandencoder/executecommandsinbuffer:indirectbuffer:indirectbufferoffset: |
| A12 | Apple, fiche `framebufferOnly` de la couche de présentation ; fiche `copy(from:to:)` de l'encodeur de copie (lues en entier) | https://developer.apple.com/documentation/quartzcore/cametallayer/framebufferonly ; https://developer.apple.com/documentation/metal/mtlblitcommandencoder/copy(from:to:) |
| A13 | Apple, fiches `MTLResidencySet` (macOS 15, iOS 18), `wait(untilSignaledValue:timeoutMS:)` (macOS 12, iOS 15) et `notify(_:atValue:block:)` (macOS 10.14, iOS 12) de l'événement partagé, `MTL4Archive` (macOS 26, iOS 26) ; disponibilités lues sur les fiches | https://developer.apple.com/documentation/metal/mtlresidencyset ; https://developer.apple.com/documentation/metal/mtlsharedevent/wait(untilsignaledvalue:timeoutms:) ; https://developer.apple.com/documentation/metal/mtlsharedevent/notify(_:atvalue:block:) ; https://developer.apple.com/documentation/metal/mtl4archive |
| A9 | Apple, fiches `addResidencySet(_:)` de la file Metal 4 et `useResidencySets(_:count:)` du command buffer Metal 4 (résumé) | https://developer.apple.com/documentation/metal/mtl4commandqueue/addresidencyset(_:) |
| A10 | Forums des développeurs Apple (indices seulement) : fils 816664 (cibles sans mémoire et ensembles de résidence, macOS 26.3), 773229 (`nextDrawable` à environ une seconde), 721118 et 721349 (files concurrentes), 835743 (horodatages à zéro), 844755 (durée de vie sous Metal 4) | https://developer.apple.com/forums/thread/816664 (même forme pour les autres) |
| A14 | Apple, fiche `supportsRasterizationRateMap(layerCount:)` de l'appareil (macOS 10.15.4, iOS 13) | https://developer.apple.com/documentation/metal/mtldevice/supportsrasterizationratemap(layercount:) |
| K1 | Khronos, proposition `VK_EXT_descriptor_heap` ; Khronos, diapositives *State of Vulkan* de SIGGRAPH 2026 (version KHR « en cours », visée fin 2026) ; NVIDIA, billet sur le tas de descripteurs (pilotes 610 et suivants) | https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_descriptor_heap.html ; https://www.khronos.org/developers/linkto/state-of-vulkan-updates-tools-and-developer-resources-SIGG26-slides ; https://developer.nvidia.com/blog/streamlining-resource-binding-with-end-to-end-support-for-vulkan-descriptor-heaps/ |
| K2 | Khronos, annexe *Vulkan Roadmap Milestones* (2022, 2024, 2026) | https://docs.vulkan.org/spec/latest/appendices/roadmap.html |
| K3 | Khronos, guide `VK_KHR_draw_indirect_count` | https://docs.vulkan.org/guide/latest/extensions/VK_KHR_draw_indirect_count.html |
| K4 | Khronos, proposition `VK_EXT_device_generated_commands` ; AMD, notes de version Vulkan 25.8.1 ; Phoronix (RADV, 2024) | https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_device_generated_commands.html ; https://www.amd.com/en/support/kb/release-notes/rn-rad-win-vulkan ; https://phoronix.com/news/RADV-VK-EXT-DGC |
| K5 | Khronos, proposition `VK_KHR_pipeline_binary` | https://docs.vulkan.org/features/latest/features/proposals/VK_KHR_pipeline_binary.html |
| K6 | Khronos, proposition `VK_EXT_device_fault` et fiche `VK_EXT_device_address_binding_report` ; Arm, billet sur `VK_ERROR_DEVICE_LOST` (octobre 2026) | https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_device_fault.html ; https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_device_address_binding_report.html |
| K7 | Mesa, notes de version 26.0 à 26.2 et présentation de l'état de lavapipe (2025), par résumés | https://docs.mesa3d.org/relnotes/26.1.0.html |
| K8 | Khronos, registre OpenXR 1.1 : `XR_KHR_vulkan_enable2`, `XR_KHR_D3D12_enable`, `XR_KHR_metal_enable` ; inventaire des runtimes | https://registry.khronos.org/OpenXR/specs/1.1/man/html/XR_KHR_vulkan_enable2.html ; https://github.khronos.org/OpenXR-Inventory/extension_support.html |
| M1 | Microsoft, spécification *D3D12 Enhanced Barriers* (lue sur ses 100 000 premiers caractères) | https://microsoft.github.io/DirectX-Specs/d3d/D3D12EnhancedBarriers.html |
| M2 | Microsoft, *Residency* et fiche `MakeResident` | https://learn.microsoft.com/windows/win32/direct3d12/residency |
| M3 | Microsoft, fiche `ExecuteIndirect` ; spécification des mesh shaders (argument indirect de lancement de mesh) | https://learn.microsoft.com/windows/win32/api/d3d12/nf-d3d12-id3d12graphicscommandlist-executeindirect ; https://microsoft.github.io/DirectX-Specs/d3d/MeshShader.html |
| M4 | Microsoft, *Announcing WARP preview with Shader Model 6.7 support* (octobre 2022) | https://devblogs.microsoft.com/directx/announcing-warp-preview-with-shader-model-6-7-support/ |
| M5 | Documentation des liaisons Rust de Windows (présence des interfaces des barrières renforcées et des graphes de travail) | https://microsoft.github.io/windows-docs-rs/ |
| M6 | Microsoft, *Direct3D 12 render passes* (page mise à jour le 15 avril 2025, lue en entier) et l'énumération des paliers des passes de rendu | https://learn.microsoft.com/windows/win32/direct3d12/direct3d-12-render-passes ; https://learn.microsoft.com/windows/win32/api/d3d12/ne-d3d12-d3d12_render_pass_tier |
| M7 | Microsoft, énumération des priorités de file (normale, haute, temps réel global) ; spécification *D3D12 CommandQueue Dynamic Priority* (priorité globale « au repos », non datée) | https://learn.microsoft.com/windows/win32/api/d3d12/ne-d3d12-d3d12_command_queue_priority ; https://microsoft.github.io/DirectX-Specs/d3d/D3D12_CommandQueue_Dynamic_Priority.html |
| M8 | Microsoft, *Testing and Debugging TDR During Driver Development* (page du 5 novembre 2025) : délai de détection d'un GPU bloqué, 2 secondes par défaut | https://learn.microsoft.com/windows-hardware/drivers/display/tdr-registry-keys |
| M9 | Microsoft, structure de l'architecture de l'adaptateur (GPU à tuiles, mémoire unifiée, mémoire unifiée cohérente ; page mise à jour le 12 juillet 2024) | https://learn.microsoft.com/windows/win32/api/d3d12/ns-d3d12-d3d12_feature_data_architecture |
| B1 | Étude « barrières globales sans suivi par ressource » (Blade, juillet 2026), reprise par l'étude GPU | https://huggingface.co/papers/2607.26506 |

**Apple (Metal).**

| Point | Établi | Non établi | Ce que le design en fait |
|-------|--------|------------|--------------------------|
| **P-1** tampons de commandes indirectes | Tampons de commandes indirectes de rendu et de calcul dès Apple3 ; longueur maximale « sans limite » dès Apple3 ; tampons contenant des dessins de mesh dès Apple9 ; barrières mémoire dans un tel tampon : calcul dès Apple3, rendu dès Apple9 ; état de rastérisation et de profondeur par commande dès Apple10 (A1, p. 3 à 5, 8). Un noyau de calcul peut remplir le tampon de ce qu'il juge visible, puis le tampon s'exécute dans la même soumission (A8). Un tampon indirect **se réexécute** : « Metal exécute toutes ses commandes chaque fois qu'on le soumet », contrairement à un command buffer, à usage unique ; ses commandes posent tampons et pipeline (ou les héritent de l'encodeur) et dessinent ; l'état qu'elles ne portent pas (élimination des faces, profondeur) vient de l'encodeur ; les ressources qu'il nomme doivent être déclarées à l'encodeur (Metal 3) ou résidentes (A8). Sous Metal 4, l'exécution prend **une plage lue à une adresse GPU** (format de la plage d'exécution, alignée sur 4 octets), le tampon de la plage et les pipelines nommés doivent être dans un ensemble de résidence (A8). **Avant Metal 4** (macOS 10.14, iOS 13), la même exécution existe avec une plage lue dans un tampon à un décalage, et la longueur d'une plage y est **bornée à 16 384 commandes** (A11) | Les états qu'une commande peut changer au-delà de ces lignes ; le coût par commande ; une borne de la longueur de la plage sous Metal 4 (la fiche n'en dit pas) | Niveau 1 du pilotage par le GPU sur Metal 4 **et** Metal 3 : tampon indirect encodé par un noyau, exécuté sur une plage écrite par le GPU ; sous Metal 3, le noyau écrit une plage par tranche de 16 384 commandes au plus, et la bande en exécute autant que de tranches ; la plage est toujours bornée par nous (le noyau écrit au plus la capacité) ; B-GPU-6 mesure (§3.15). Une bande gardée sous Metal devient un tampon indirect encodé une fois par le processeur (§3.10) |
| **P-2** dessin multiple à compte GPU | Pas d'appel unique de ce nom ; le moyen documenté est le tampon indirect avec plage GPU (A8) | Son coût processeur et GPU face aux autres API | Une seule opération du moteur, « lot de dessins indirect » (§3.15), encodée ainsi |
| **P-3** shaders de mesh et d'amplification | Mesh dès Apple7 (donc la machine de mesure, Apple8) ; arguments indirects d'un dessin de mesh dès **Apple9** ; groupes par grille d'objets : sans limite ; groupes par grille de mesh : 1 024 (Apple7, Apple8), 1 048 575 (Apple9), 4 194 303 (Apple10, Apple11) ; charge échangée : 16 384 octets, moins 16 ou 32 octets dans certains cas ; jusqu'à 4 Go de charge et de géométrie par dessin sur Apple7 et Apple8 ; 1 024 fils par groupe au plus (maximum théorique, la valeur réelle se lit sur le pipeline) ; les pointeurs de fonction et les rayons dans un pipeline de rendu ne se combinent pas avec le mesh (A1, p. 4, 5, 6, 7, 9, 10) | Les maxima de sommets et de primitives par groupe (la spécification du langage n'a pas été lue) ; la valeur 128 de la fiche du moteur étudié n'apparaît nulle part comme limite : **inférence**, c'est un choix | Les limites se lisent sur l'appareil et sur le pipeline, jamais supposées (§3.15) ; sur la machine de mesure, le dessin de mesh indirect est **écrit et bloqué** (Apple9 manque, DEC-142) |
| **P-4** shaders de tuile, cibles sans mémoire | Cibles sans mémoire dès Apple2, mélange programmable dès Apple2, shaders de tuile, blocs d'image et groupes d'ordre de rastérisation dès Apple4 : **tout GPU Apple, Mac compris** (A1, p. 3, 4) ; les GPU des puces Apple « implémentent le rendu différé par tuiles » (A6) ; Metal 4 retire les options d'action de stockage « parce qu'elles ne s'appliquent pas aux GPU des puces Apple » (A2) | Sous Metal 4, une cible sans mémoire ne peut entrer dans un ensemble de résidence et la validation se plaint d'une cible absente de tout ensemble (A10, un seul fil, macOS 26.3) : non confirmé par Apple ; les Mac à processeur Intel (famille Mac2) ne figurent plus dans les tables de 2026 | La machine de mesure est traitée comme un GPU à tuiles, par capacité lue (§3.16) ; le lot Metal des tuiles a un essai sur ce cas de validation |
| **P-5** tuile entre passes | La mémoire de tuile tient le temps d'une passe ; sans shaders de tuile, deux passes « enregistrent le résultat en mémoire puis le rechargent » ; les shaders de tuile et les blocs d'image sont **le** moyen documenté de garder des résultats intermédiaires sur la puce (A6) | Aucune page ne décrit une fusion automatique, par le pilote, de passes consécutives qui partagent leurs cibles | On ne s'y fie jamais : garder en tuile, c'est **une passe à plusieurs phases** que le render graph construit (§3.16) ; B-GPU-4 mesure le gain |
| **P-6** Metal 4 | Modèle de programmation Metal 4 dès Apple7 (A1, note 1) ; files et command buffers découplés, command buffers réutilisables qui **ne retiennent pas** leurs ressources, allocateurs de commandes, tables d'arguments (Apple7), pools de vues de textures (Metal 3 et 4, Apple7), barrières de nouvelle génération, encodeur de calcul unique qui remplace copie, calcul et structures d'accélération, envoi groupé de plusieurs command buffers, engagement depuis n'importe quel thread (A2) ; tas de placement dès Apple2 (A1, p. 3) ; compilateur explicite à files de qualité de service, compilation asynchrone, pipelines non spécialisés puis spécialisés, table de sorties des attachements, sérialiseur de pipelines, archives lisibles par Metal 3 et Metal 4 (A4) ; tas de compteurs de performance (Apple7), éparse à placement (Apple8), construction des structures d'accélération par adresse (Apple9) (A1, p. 5) ; `useResidencySets` du command buffer Metal 4 : macOS 26.0 au minimum (A9) ; l'exécution d'un tampon indirect de Metal 4 et l'archive Metal 4 : macOS 26, iOS 26 (A8, A13) ; les ensembles de résidence eux-mêmes : macOS 15, iOS 18 (A13) | La version minimale du système pour **chaque** type de Metal 4 (lue pour trois fiches, toutes à macOS 26 et iOS 26) ; le gain de Metal 4 sur Metal 3 pour nos charges (DEC-049) | Metal 4 en voie principale dès que la famille et le système le portent (DEC-158), chemin Metal 3 écrit ; le réglage `gpu.metal.api` le force ; le gain se mesure (§12) |
| **P-7** plusieurs files | Les événements synchronisent des passes de toutes les files, les événements partagés le processeur, d'autres appareils et d'autres processus ; ils marchent entre files Metal 3 et Metal 4 (A2, A3) | **Si deux files s'exécutent réellement en même temps sur un GPU Apple** : aucune page ; deux fils de forum disent l'exécution en ordre et le gain rare (A10) | Sur Metal, la file de calcul asynchrone est **repliée** sur la file principale par défaut, jusqu'à ce que B-GPU-3 montre un gain au-delà du bruit (DEC-130) ; le chemin à deux files est écrit (§3.9) |
| **P-8** suivi des dangers | « La valeur de `hazardTrackingMode` d'une ressource n'a aucun effet sur le travail soumis à une file Metal 4 » ; sous Metal 4 « toutes les ressources sont non suivies » ; avant Metal 4, suivies par défaut quand l'appareil les crée, **non suivies** quand un tas les crée, et le suivi ne vaut que pour une ressource liée directement à un encodeur ; mécanismes par portée croissante : barrière dans une passe, fence, barrière de file (consommateur, producteur), événement, événement partagé (A3) ; les familles Apple3 à Apple11 n'acceptent pas une barrière mémoire dont l'« après » est l'étage fragment ou tuile, ni la portée « cibles de rendu » (A1, note 3) | Le coût du suivi du pilote (l'étude Blade, B1, dit que le couper coûte sur certains GPU intégrés et gagne sur des chaînes indépendantes ; rien chez Apple) | Toutes nos ressources viennent de tas : **non suivies partout** ; l'ordre vient de nos coupures, rendues par des barrières de file (Metal 4) ou en fences et barrières (Metal 3) ; B-GPU-2 compare au suivi du pilote (§3.9) |
| **P-9** résidence | Ensembles de résidence dès Apple6, sous Metal 3 comme sous Metal 4 ; au plus **32** par file et 32 par command buffer (A1, p. 5 et 8) ; un ensemble posé sur une file Metal 4 vaut pour ses command buffers à leur engagement (A9) ; la couche de présentation expose son propre ensemble de résidence (A7) ; les encodeurs Metal 4 n'ont plus de déclaration de résidence par ressource (A2) | Le coût d'ajout et de retrait d'une allocation ; le comportement sous pression mémoire | Un ensemble par appareil, qui contient nos tas (quelques dizaines d'objets, pas des milliers de ressources), posé une fois sur chaque file ; changé seulement quand un tas naît ou meurt (§3.7) |
| **P-10** cache de pipelines | Archives binaires dès Apple3 ; Metal 3 et Metal 4 lisent les archives ; une archive contient des binaires propres à un GPU, produits hors ligne par l'outil hors ligne de Metal à partir de la forme intermédiaire et d'une description des pipelines (A4, A5) ; l'archive Metal 4 est en lecture seule et peut contenir forme intermédiaire, binaires propres au GPU et au système, ou les deux (A13, fiche lue en entier) | Les pipelines de mesh dans une archive ; l'invalidation par une mise à jour du système ; ce que Metal fait d'un binaire qui ne correspond plus | `shaders-et-pipelines.md` tient l'inventaire ; la couche fournit l'identité du pilote, du système et du GPU, et ne suppose jamais une archive valide : un binaire refusé retombe sur une compilation au chargement, comptée (§3.14) |
| **P-11** rayons | Rayons dans les pipelines de calcul et de rendu dès Apple6 (incompatibles avec le mesh dans un pipeline de rendu) ; profondeur parcourue : 32 niveaux pour l'intersecteur, 16 pour la requête, un niveau de primitives compris ; tampons de fonctions d'intersection, interpolation de mouvement par composante, accès au stockage du résultat d'intersection sur la puce et options de construction dès Apple9 ; construction par adresse sous Metal 4 (Apple9) ; alignement 64 octets et pas de 4 096 octets au plus pour un tampon de fonctions d'intersection (A1, p. 4, 5, 9, 10) | Nombre maximal d'instances ; présence d'une unité matérielle dédiée (les lignes Apple9 vont dans ce sens, sans la nommer) | Capacités de rayons lues séparément (§3.18) ; repli logiciel de P3c ailleurs |
| **P-12** image à présenter | `nextDrawable` **attend** qu'une image soit libre ; `allowsNextDrawableTimeout` dit si la demande peut expirer ; `maximumDrawableCount` est la taille du pool ; une image n'est reprise que si elle n'est plus à l'écran et que rien ne la retient ; son heure de présentation se lit après coup ; `displaySyncEnabled` existe ; la couche a un ensemble de résidence (A7). Par défaut (`framebufferOnly` vrai), les images de la couche ne servent **que de cibles de rendu** : on ne peut ni les échantillonner, ni les lire, ni y écrire autrement ; le passer à faux le permet, « au prix de performances » (A12). Une copie d'une image dans une autre exige **le même format de pixels et le même nombre d'échantillons** (A12) | Le délai d'expiration (un fil de forum dit une seconde, un autre des attentes d'une seconde après un changement de taille, A10) ; les valeurs admises du pool ; le coût chiffré de `framebufferOnly` à faux | L'acquisition n'a jamais lieu pendant le rendu ni l'encodage natif ; sa durée est mesurée et comptée ; politique à `presentation.md` ; l'image de sortie entre dans l'image acquise par une **passe de rendu** (couche laissée en cible seule) ou par une **copie** (couche réglée, même format), au choix d'un réglage mesuré (§3.20) |

**Vulkan et Direct3D 12.**

| Point | Établi | Non établi | Ce que le design en fait |
|-------|--------|------------|--------------------------|
| **P-13** dessin multiple à compte GPU | Vulkan : les commandes de dessin indirect à compte sont du noyau 1.2, **utilisables seulement si la fonction `drawIndirectCount` est vraie** : elle reste facultative (K3) ; aucune étape de la feuille de route (2022, 2024, 2026) ne l'exige, alors que le dessin indirect multiple sans compte est exigé par celle de 2024 (K2). Direct3D 12 : le compte est lu dans un tampon GPU et borné par le maximum donné (M3) | La part des pilotes qui n'ont pas `drawIndirectCount` | Chaîne de repli écrite : compte GPU, sinon dessins multiples dont le GPU met à zéro ceux qui ne servent pas, sinon boucle (§3.15) |
| P-13 exécution indirecte à changement d'état | Vulkan : `VK_EXT_device_generated_commands`, ratifiée (Vulkan 1.3.296), permet de **changer de shader** sur le GPU, ce que l'exécution indirecte de Direct3D 12 ne permet pas (K4) ; RADV (2024), pilote AMD Windows 25.8.1, lavapipe (2025) | Pilotes NVIDIA et Intel pour la version EXT ; tout état de 2026 | Niveau 2 du pilotage par le GPU (§3.15) |
| P-13 shaders de mesh | Direct3D 12 : un argument indirect de lancement de mesh existe (M3) ; Vulkan : `VK_EXT_mesh_shader` | La part des pilotes Vulkan qui l'ont | Capacité lue (§3.15) |
| P-13 plusieurs files | Direct3D 12 : files directe, calcul, copie ; priorités de création **normale, haute, temps réel global** seulement, pas de priorité basse (M7) ; une priorité globale « au repos » existe par la priorité dynamique d'une file créée avec le drapeau qui la permet, refusée ou ignorée par le système quand il ne la porte pas (M7) ; Vulkan : familles de files | La version de Windows qui porte la priorité dynamique ; son effet sur les autres files du même groupe d'ordonnancement (la spécification dit qu'elle s'applique au groupe entier) | §3.9 : file de fond à la priorité « au repos » si elle est acceptée, sinon tranches bornées |
| P-13 GPU à tuiles | Direct3D 12 : les passes de rendu (Windows 10 1809) sont faites pour les GPU à rendu différé par tuiles : actions de début et de fin par cible (effacer, garder, rejeter, résoudre, aucun accès) ; une passe suspendue reprend dans la liste suivante d'un même envoi ; trois paliers lus (0 : émulées par le système ; 1 : portées par le pilote ; 2 : écritures non ordonnées accélérées) ; une écriture faite dans une passe n'est lisible qu'à la passe suivante (M6). L'architecture de l'adaptateur se lit : **GPU à tuiles** (`TileBasedRenderer`), mémoire unifiée, mémoire unifiée cohérente avec les caches du processeur (M9) | Le gain réel des passes de rendu sur un GPU Windows à tuiles (rien de chiffré) | §3.16 : passes de rendu toujours employées sous Direct3D 12 (elles marchent au palier 0) ; capacité `tile_based` lue par l'architecture de l'adaptateur, palier publié |
| P-13 liaison | Vulkan : `VK_EXT_descriptor_heap` publiée en janvier 2026 (1.4.340) ; version KHR « en cours », visée fin 2026 (diapositives de SIGGRAPH 2026) ; pilotes NVIDIA 610 et suivants (K1) | Pilotes AMD, Intel, Arm, Qualcomm (RADV a fusionné, d'après l'étude GPU) | Tête de la chaîne (DEC-158), repli sur le tampon de descripteurs puis l'indexation (§3.7) |
| P-13 divers | Feuille de route 2026 : Vulkan 1.4, copie d'image depuis l'hôte, taux d'ombrage variable, horloge de shader, matrices coopératives, maintenance 7 à 9 (K2) ; `VK_KHR_pipeline_binary` existe (K5) ; `VK_EXT_device_fault` et le rapport de liaison d'adresses existent, les pilotes Mali les portent (K6) | — | §3.14, §3.21, T-RND-45 |
| **P-14** barrières renforcées | « Les barrières renforcées ne sont pas, aujourd'hui, une exigence du matériel ni du pilote » : un pilote peut ne pas les avoir ; le test se fait par `EnhancedBarriersSupported` ; la disposition commune se lit sur toute file sans changement ; les dispositions propres à une file sont recommandées ; la lecture générique est partagée par les files directe et de calcul (M1). La disposition qui combine la lecture générique de la file directe et l'accès par la file de calcul figure dans les tables de compatibilité, mais son nom d'origine est dit **interne**, et ses accès comprennent la lecture de profondeur et la source de taux d'ombrage, que la liste des accès de calcul n'admet pas (M1) : **le texte public est incohérent ; le trou n'est pas clairement comblé** | Le niveau de pilote requis ; l'état exact du trou dans le dernier kit (fin de la spécification non lue, journal des changements non trouvé) | On ne s'en sert pas : une ressource lue par deux files avec un accès propre au graphique change de file par un transfert, en disposition commune (§3.9) ; un appareil sans barrières renforcées est sous le plancher que DEC-158 a décidé : refusé par son nom et compté dans les rapports (§13.1) |
| **P-15** résidence et mémoire | Direct3D 12 : budget par `QueryVideoMemoryInfo` et notification de changement ; « ne pas compter sur le comportement du noyau au-delà du budget » ; `MakeResident` est compté, peut échouer même quand le budget semble suffire ; `Evict` seulement après la fin du travail GPU qui l'utilise ; priorités de résidence (M2) | Vulkan : `VK_EXT_memory_budget`, mémoire paginable et priorités non relues aujourd'hui | §3.8 |

**Les trois points `[à vérifier en P2]` de la règle 03.**

| Technique | Résultat |
|-----------|----------|
| T-GPU-3 « plusieurs files de commandes et événements partagés » sur Metal | **Établi** pour la synchronisation (A2, A3) ; **non établi** pour l'exécution concurrente : mesurée (B-GPU-3) |
| T-GPU-5 « forme du cache Metal » | **Établi** : archives binaires propres à un GPU, produites hors ligne ou récoltées à l'exécution, lisibles par Metal 3 et Metal 4 ; compilateur explicite et sérialiseur sous Metal 4 (A4, A5). **Non établi** : invalidation et pipelines de mesh |
| T-GPU-8 « architecture à tuiles » | **Établi** : tout GPU d'une puce Apple, Mac compris, est à tuiles et offre cibles sans mémoire, mélange programmable, shaders de tuile et blocs d'image (A1, A6). **Non établi** : un gain chiffré par Apple ; il se mesure (B-GPU-4) |

**Pour la CI des trois réalisations.** WARP (Direct3D 12 logiciel) porte les fonctions
facultatives des modèles de shader 6.3 à 6.7, dont l'indexation directe des tas (6.6), et
les barrières renforcées ; il ne porte ni les rayons ni le mesh ; il se distribue par un
paquet NuGet (M4, billet de 2022 : l'état de 2026 n'est pas établi). lavapipe (Vulkan
logiciel) est conforme à Vulkan 1.3 et liste mesh EXT et commandes générées EXT (K7, 2025) ;
le tampon de descripteurs et le tas de descripteurs n'y sont pas établis. Les machines macOS
hébergées par GitHub : la présence d'un appareil Metal n'est pas établie (un ticket ancien dit
qu'aucun appareil n'est rendu ; l'annonce des machines M1 « larges » dit l'accélération
présente) ; les essais Metal tournent donc sur la machine de mesure par une étape nommée de
`tools/check.sh` (§12), et la CI les tente sans en dépendre.

**Les liaisons Rust, lues le même jour** (§10) : `objc2-metal` 0.3.2 contient les types de
Metal 4 (file, table d'arguments, compilateur, archive), les ensembles de résidence, les
tampons indirects et la file d'entrée-sortie ; elle marque **sûres** la plupart des méthodes
de création de l'appareil, et **non sûres** les dessins de Metal 4, la liaison d'une table,
l'engagement d'un groupe de command buffers, l'exécution d'un tampon indirect et les copies.
`ash` n'a pas publié depuis 0.38.0 (avril 2024, Vulkan 1.3.281) : il lui manque le tas de
descripteurs, les commandes générées EXT, les binaires de pipelines et Vulkan 1.4 (question 1
du §13.4 : `tracel-ash`, DEC-241, §10). Les liaisons de Windows exposent les barrières renforcées et les graphes de travail
(M5).


### 3.3 Module au choix ou socle (DEC-101)

**`gpu` est un module au choix, actif par défaut** (ligne « carte graphique et son backend
de la plateforme » de la table de `core.md` §3.2 : la crate `t3dd_gpu_module` (amendement 10 ligne 28) pose
`active-by-default = true`). Hôtes : `game`, `editor`, `tool` ; jamais `server`. Pourquoi
actif par défaut : un jeu sans image est l'exception (un serveur dédié), et il retire le
module.

| Situation | Ce qui existe |
|-----------|---------------|
| **non choisi** | ni crate dans le binaire, ni commande `gpu.*` (« module absent »), ni réglage, ni fil ; les modules qui le requièrent (render graph, présentation, renderer) ne peuvent pas être pris (`requires`) |
| **choisi, éteint** | aucun appareil ouvert, aucun fil de veille, aucune mémoire GPU, aucune tâche ; les commandes répondent « module éteint » ; test `gpu_off_costs_nothing` (aucun fil, aucune allocation, aucun appel au backend) |
| **choisi, bloqué** (DEC-142) | aucun adaptateur utilisable (aucun GPU, pilote sous le plancher) : le module le dit avec la raison (`module.blocked { capability: "gpu.adapter", reason }`) et écrit à son journal (canal `gpu`) le verdict de chaque carte listée (amendement 10 ligne 159), et s'allume de lui-même si un adaptateur apparaît |
| **hôte sans fenêtre** | deux cas, choisis par `gpu.headless` : `offscreen` (appareil ouvert, aucune surface : rendu hors écran, captures, essais de CI) ; `none` (aucun appareil : capacité d'hôte `gpu` absente, toute commande qui l'exige rend `unsupported_in_mode`, `commandes.md` §3.13) |

**Les réalisations ne sont pas des modules** : elles sont choisies par la cible de compilation
(`cfg(target_os)`), sans option Cargo propre à une plateforme (DEC-117) ; une plateforme qui
en a deux (Windows : Direct3D 12 et Vulkan ; Linux, Android : Vulkan seul ; macOS, iOS,
iPadOS, tvOS, visionOS : Metal seul, amendement 7) choisit au démarrage par `gpu.backend`.
**La liaison d'OpenXR** (amendement 7, DEC-251) n'est pas un module de cette couche : c'est
l'option Cargo `xr` des crates-frontière de Vulkan et de Direct3D 12 et de leurs réalisations,
qu'active la seule crate du module `xr` de `presentation.md` ; non choisi, ce module ne compile
ni `openxr` ni la liaison (§3.20, « la session d'un casque »). L'option compile sur les trois
systèmes de bureau (DEC-117 : les crates sont vides hors de leur cible). Le casque d'Apple, qui
n'a pas OpenXR, passe par la même option `xr` de `t3dd_metal_bridge` et de `t3dd_gpu_metal` : les
services de composition (F34, retouches de l'amendement 7, DEC-251 appliquée par analogie), que
le module `xr` non choisi ne compile pas davantage. Le backend de référence est derrière
l'option `reference-backend` de `t3dd_gpu`, qui compile partout et que les essais et l'intégration sur une machine sans carte (`gpu.backend = reference`, par l'option `reference-backend` de `t3dd_gpu_module`, amendement 10 lignes 31 et 84)
activent. Un backend de console vient d'une crate du dépôt du constructeur, branchée par la
même interface (§3.23).

**Deux modules de plus, demandés par ce design** (une crate neuve chacun, qui porte
`[package.metadata.t3dd.module]`, `core.md` §3.6 point 1) :

| Module | Crate | Défaut | Coût éteint | Pourquoi à part |
|--------|-------|:------:|-------------|------------------|
| `offload` (le répartiteur processeur et carte graphique, DEC-173) | `t3dd_offload` | **actif par défaut**, décidé par le mainteneur (DEC-241, question 6 du §13.4) : la crate pose `active-by-default = true`, et `core.md` reçoit la ligne de sa table des modules (§13.6, amendement demandé mot pour mot) ; tant que cet amendement n'est pas fait, la conformité refuse l'écart entre la crate et la table | nul (aucun nœud, aucune mesure) ; actif sans tâche à double version, il ne fait que lire deux compteurs par image ; essai `offload_off_costs_nothing` | il dépend du GPU, de la boucle et de l'ordonnanceur ; un jeu sans travail déplaçable n'en a pas besoin |
| `gpu_work_graphs` (graphes de travail, niveau 3, T-GPU-12) | `t3dd_gpu_work_graphs` : elle dépend de `t3dd_gpu` et de `t3dd_d3d12_bridge`, n'a de contenu que sous Windows (`cfg(target_os)`, vide ailleurs, DEC-117), et donne à la réalisation Direct3D 12 le niveau 3 par une extension déclarée à l'installation du module (un trait objet, appelé à l'ouverture de l'appareil) | **éteint** (DEC-158) | nul ; **non choisi**, la crate n'est pas compilée et le niveau 3 se lit bloqué (`module_not_chosen`) ; essai `work_graphs_off_costs_nothing` | option propre à Direct3D 12 ; jamais le cœur (T-NON-8) |

Le poids de chaque module dans un jeu livré (avec et sans) se publie au rapport, mesuré par la
taille du binaire de `examples/p2-image-d-essai` (§12).

### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Rien n'est supposé : tout se lit à l'ouverture de l'appareil, et à chaud quand l'API le dit
(adaptateur ajouté ou retiré, budget mémoire changé).

| Fait lu | Très petite machine | Machine de mesure (exemple) | Très grosse machine | Ce que la règle en tire |
|---------|---------------------|------------------------------|---------------------|-------------------------|
| nombre de GPU | un GPU intégré | un GPU intégré | plusieurs GPU séparés, ou un intégré et un séparé | un appareil par GPU, un seul ouvert par défaut ; le second sert le module de calcul peu couplé (§3.19) |
| mémoire | partagée avec le processeur, quelques Gio | unifiée, 96 Go | séparée, 16 à 48 Gio par carte, plus la mémoire visible du processeur (BAR redimensionnable) | les tas, les anneaux et la taille des tables suivent des règles sur le budget lu (§9) ; l'envoi passe par une copie là où la mémoire est séparée, en écriture directe là où elle est visible (§3.8) |
| files | une seule file utile | Metal : files multiples, concurrence non établie (§3.2 P-7) | files graphique, calcul et copie distinctes, priorités | quatre files logiques, repliées quand le matériel n'en a pas ; la file de fond devient des tranches bornées (§3.9) |
| tables de liaison | quelques milliers de cases | Metal : 1 M textures et 996 échantillonneurs par étage (Apple8, §3.2) | un million de descripteurs et plus | la taille se lit ; une table pleine refuse une vue avec une erreur nommée, jamais de croissance en marche |
| pilotage par le GPU | dessin indirect seul, sans compte GPU | tampon indirect encodé par le GPU ; mesh sans lancement indirect | commandes générées, graphes de travail | les trois niveaux, chacun choisi par capacité (§3.15) |
| écran | 60 Hz | jusqu'à 120 Hz, cadence variable | 240 à 480 Hz, plusieurs écrans | la couche n'a aucune cadence à elle : elle sert la présentation, qui lit les écrans |
| cœurs | un ou deux | 8 + 4 | des dizaines | l'encodage natif se répartit sur les workers de frame que l'ordonnanceur donne ; avec un seul worker, elle se fait en série dans le même lot, sans fil de plus ; le fil de veille dort sans occuper de cœur (`Sleeping`) |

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
vaut pour les cinq systèmes d'Apple du plancher (amendement 7, DEC-252) : tvOS et visionOS y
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
| mesh et amplification | modèle 6.5, lancement indirect par exécution indirecte | `VK_EXT_mesh_shader`, indirect à compte | Apple7 ; indirect et dans un tampon indirect : Apple9 | kit | refusé à l'export, nommé (T-WEB-13) | calcul + dessin indirect (P3) | mesh direct : à mesurer ici en P3 (B1 de l'étude du rendu, `renderer.md`) ; indirect **bloqué ici** (Apple8) ; conçu sans être mesuré ailleurs | `gpu.mesh.mode` |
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
| HDR jusqu'à l'écran (T-LAT-12) `[hdr_output]` | espaces de couleur DXGI | `VK_EXT_swapchain_colorspace` | contenu à plage étendue, espace de la couche | kit | selon le navigateur | SDR visible | Metal : vérifié ici à l'écran par `examples/p2-fenetre` (`presentation.md`) ; conçu sans être mesuré ailleurs | `gpu.path.force` (`native`, `off`) |
| session d'un casque (T-XR-1, amendement 7) `[xr_session]` | `XR_KHR_D3D12_enable` (appareil et file) | `XR_KHR_vulkan_enable` si l'instance d'OpenXR l'a, sinon `XR_KHR_vulkan_enable2` (instance, appareil physique, appareil, famille et rang de la file) | OpenXR ne sert pas sous Apple (DEC-251) ; **visionOS** : les services de composition, F34 (retouches de l'amendement 7), sur l'appareil et, sous Metal 4, la file que la couche impose ; macOS, iOS, iPadOS, tvOS : aucun casque, bloqué par son nom | kit | absent | aucun (le module `xr` reste bloqué) | **bloqué**, pour chaque carte, tant qu'une ligne d'audit que sa fonction engage n'est pas lue (Vulkan : P113, P196, P197, P199, et P202, P203 pour la voie `XR_KHR_vulkan_enable2` ; Direct3D 12 : P113, P196, P197, P200, P201 ; Metal : P204 à P206), puis conçu sans être mesuré, bloqué sans casque | le module `xr` (`presentation.md`) ; rien à forcer |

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
  se lisent que sous macOS** (retouches de l'amendement 7) : basse consommation, amovible, sans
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
  de l'API ; c'est la clé que `shaders-et-pipelines.md` met dans son cache (EX-15 de sa spec).
  La version du système (`os_version`) vient, sous toutes les API, du fait `os.version` de la
  façade, lu une fois au démarrage, rangé par `t3dd_gpu` à la liste des adaptateurs : majeur,
  mineur et correctif sur 16 bits chacun, dans l'ordre de comparaison (`Fixed (format)`) ; une
  mise à jour du système change la clé, ce que le cache demande (amendement 8, ligne 35).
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
  question 10 (a) du §13.4, amendement 7) : les ensembles de résidence, qui fondent ce plancher,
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
  l'amendement 7, ci-dessous ; `operatingSystemVersion`, qui existe sur les cinq systèmes, n'est
  plus la lecture du plancher ; que visionOS y rende sa propre numérotation, 2.x, et non celle d'iOS, n'est pas
  écrit dans la fiche lue : non vérifié, §13.3) ; la cible de compilation, elle, n'est pas
  relevée au plancher (amendement 8, ligne 33, ci-dessous). **Le système lu, et son plancher** (retouches de l'amendement 7) :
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
  **Une seule source pour le plancher, et ce qui décide** (amendement 8, ligne 33) : les quatre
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
  que la façade lit une fois au démarrage (`reglages.md`, faits du socle) : `t3dd_gpu` la range
  dans l'identité de chaque adaptateur quand il les liste, hors image, sous **toutes** les API
  (amendement 8, ligne 35) ; aucune fonction de la frontière n'est demandée, et les nombres du
  plancher ne sont écrits nulle part ailleurs. Le même fait la dit à toute commande ;
  `gpu.adapter.list` dit le verdict de chaque adaptateur (`missing: "system.version"`), et le
  plancher de chaque système est au §9. Un appareil Metal au plancher porte donc toujours la liaison de rang
  2 et les ensembles de résidence (macOS 15 et iOS 18 les portent, A13) : la déclaration de nos
  tas par encodeur n'est pas écrite. **Un Mac à processeur Intel** (GPU de la famille Mac2, sans
  famille Apple) est **refusé par son nom** : `gpu.adapter_below_floor { missing:
  "gpu.family.apple7", reason: "Mac à processeur Intel (famille Mac2)" }`. Tout adaptateur sous le
  plancher est listé avec ce qui lui manque (`gpu.adapter.list` ; module bloqué, au journal du module, canal `gpu`, amendement 10 ligne 159), jamais choisi en silence. **Le
  nom de ce qui manque** (amendement 8, ligne 12) est un chemin pointé, de la même forme que
  `system.version` : le fait publié (`gpu.family`, ci-dessus), suivi de la valeur demandée quand
  le fait est un choix parmi plusieurs (`gpu.family.apple7`) ; Vulkan et Direct3D 12 suivent la
  même forme (le niveau d'API ou le modèle de shader demandé derrière le fait publié).
- **Choix de l'adaptateur** (`gpu.adapter.choice`, défaut `auto`) : l'adaptateur qui pilote
  l'écran de la fenêtre s'il est « haute performance » ; sinon l'adaptateur haute performance,
  et le coût de la copie de présentation entre adaptateurs se mesure par les marqueurs de
  latence (`presentation.md`). Le choix se force par identifiant ou par rang.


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
libre est prise dans une file de cases libres sans verrou (`BoundedQueue<u32>` de `core.md`,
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
| Metal 3 | tampon d'arguments de rang 2 de la même forme | idem | octets en ligne de l'encodeur (4 Ko au plus, A1) ; *(amendement 65 : l'adresse du bloc dans l'anneau d'envoi, liée sur l'encodeur, sans copie)* | ensemble de résidence, toujours : le plancher des systèmes d'Apple (macOS 15, iOS 18, DEC-241) le porte (A13) ; la déclaration de nos tas par encodeur n'est pas écrite |
| WebGPU (contrat, §3.24) | liaison bornée : tableaux de textures, atlas, groupes en nombre borné | idem | constantes en tampon | sans objet |

**Taille des tables.** `gpu.table.resource_slots` et `gpu.table.sampler_slots` : défaut
dérivé, la plus petite de la limite lue de l'appareil et d'une règle sur le budget mémoire
(§9). Sur la machine de mesure, la limite lue est d'un million de textures par étage
(Apple8, §3.2) : la règle donne la valeur, jamais ce nombre écrit.

**Ce que coûte une liaison en image.** Rien par ressource : Metal 4 lie une table par
encodeur, Direct3D 12 et Vulkan lient le tas une fois par liste. Le seul coût par dessin est
celui des données poussées, quand un dessin en a. Ces liaisons (tas visible des shaders, tas
ou tampon de descripteurs, table d'arguments, tas déclarés par encodeur sous Metal 3) sont
posées par la frontière seule, au début de chaque liste ou encodeur, avant tout dessin ou
lancement (P138 de l'annexe du §10).

