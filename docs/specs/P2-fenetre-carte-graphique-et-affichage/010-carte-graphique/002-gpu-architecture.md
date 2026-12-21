# gpu — 3. Architecture … 3.7 Le modèle de liaison unique (T-GPU-1, R1, EX-6, Q-4, Q-11) (partie 1/2)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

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
P-1 à P-15 de `docs/specs/000-etudes/010-gpu/etude-reference.md` §15 et les trois points `[à vérifier en P2]` de
`docs/regles/03-techniques-de-pointe/00-sommaire.md`. Chaque affirmation dit sa source ; ce qui n'a pas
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
| **P-10** cache de pipelines | Archives binaires dès Apple3 ; Metal 3 et Metal 4 lisent les archives ; une archive contient des binaires propres à un GPU, produits hors ligne par l'outil hors ligne de Metal à partir de la forme intermédiaire et d'une description des pipelines (A4, A5) ; l'archive Metal 4 est en lecture seule et peut contenir forme intermédiaire, binaires propres au GPU et au système, ou les deux (A13, fiche lue en entier) | Les pipelines de mesh dans une archive ; l'invalidation par une mise à jour du système ; ce que Metal fait d'un binaire qui ne correspond plus | `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` tient l'inventaire ; la couche fournit l'identité du pilote, du système et du GPU, et ne suppose jamais une archive valide : un binaire refusé retombe sur une compilation au chargement, comptée (§3.14) |
| **P-11** rayons | Rayons dans les pipelines de calcul et de rendu dès Apple6 (incompatibles avec le mesh dans un pipeline de rendu) ; profondeur parcourue : 32 niveaux pour l'intersecteur, 16 pour la requête, un niveau de primitives compris ; tampons de fonctions d'intersection, interpolation de mouvement par composante, accès au stockage du résultat d'intersection sur la puce et options de construction dès Apple9 ; construction par adresse sous Metal 4 (Apple9) ; alignement 64 octets et pas de 4 096 octets au plus pour un tampon de fonctions d'intersection (A1, p. 4, 5, 9, 10) | Nombre maximal d'instances ; présence d'une unité matérielle dédiée (les lignes Apple9 vont dans ce sens, sans la nommer) | Capacités de rayons lues séparément (§3.18) ; repli logiciel de P3c ailleurs |
| **P-12** image à présenter | `nextDrawable` **attend** qu'une image soit libre ; `allowsNextDrawableTimeout` dit si la demande peut expirer ; `maximumDrawableCount` est la taille du pool ; une image n'est reprise que si elle n'est plus à l'écran et que rien ne la retient ; son heure de présentation se lit après coup ; `displaySyncEnabled` existe ; la couche a un ensemble de résidence (A7). Par défaut (`framebufferOnly` vrai), les images de la couche ne servent **que de cibles de rendu** : on ne peut ni les échantillonner, ni les lire, ni y écrire autrement ; le passer à faux le permet, « au prix de performances » (A12). Une copie d'une image dans une autre exige **le même format de pixels et le même nombre d'échantillons** (A12) | Le délai d'expiration (un fil de forum dit une seconde, un autre des attentes d'une seconde après un changement de taille, A10) ; les valeurs admises du pool ; le coût chiffré de `framebufferOnly` à faux | L'acquisition n'a jamais lieu pendant le rendu ni l'encodage natif ; sa durée est mesurée et comptée ; politique à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; l'image de sortie entre dans l'image acquise par une **passe de rendu** (couche laissée en cible seule) ou par une **copie** (couche réglée, même format), au choix d'un réglage mesuré (§3.20) |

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
| **choisi, bloqué** (DEC-142) | aucun adaptateur utilisable (aucun GPU, pilote sous le plancher) : le module le dit avec la raison (`module.blocked { capability: "gpu.adapter", reason }`) et écrit à son journal (canal `gpu`) le verdict de chaque carte listée (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 159), et s'allume de lui-même si un adaptateur apparaît |
| **hôte sans fenêtre** | deux cas, choisis par `gpu.headless` : `offscreen` (appareil ouvert, aucune surface : rendu hors écran, captures, essais de CI) ; `none` (aucun appareil : capacité d'hôte `gpu` absente, toute commande qui l'exige rend `unsupported_in_mode`, `commandes.md` §3.13) |

**Les réalisations ne sont pas des modules** : elles sont choisies par la cible de compilation
(`cfg(target_os)`), sans option Cargo propre à une plateforme (DEC-117) ; une plateforme qui
en a deux (Windows : Direct3D 12 et Vulkan ; Linux, Android : Vulkan seul ; macOS, iOS,
iPadOS, tvOS, visionOS : Metal seul, amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) choisit au démarrage par `gpu.backend`.
**La liaison d'OpenXR** (amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), DEC-251) n'est pas un module de cette couche : c'est
l'option Cargo `xr` des crates-frontière de Vulkan et de Direct3D 12 et de leurs réalisations,
qu'active la seule crate du module `xr` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; non choisi, ce module ne compile
ni `openxr` ni la liaison (§3.20, « la session d'un casque »). L'option compile sur les trois
systèmes de bureau (DEC-117 : les crates sont vides hors de leur cible). Le casque d'Apple, qui
n'a pas OpenXR, passe par la même option `xr` de `t3dd_metal_bridge` et de `t3dd_gpu_metal` : les
services de composition (F34, retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), DEC-251 appliquée par analogie), que
le module `xr` non choisi ne compile pas davantage. Le backend de référence est derrière
l'option `reference-backend` de `t3dd_gpu`, qui compile partout et que les essais et l'intégration sur une machine sans carte (`gpu.backend = reference`, par l'option `reference-backend` de `t3dd_gpu_module`, amendement 10 lignes 31 et 84)
activent. Un backend de console vient d'une crate du dépôt du constructeur, branchée par la
même interface (§3.23).

**Deux modules de plus, demandés par ce design** (une crate neuve chacun, qui porte
`[package.metadata.t3dd.module]`, `core.md` §3.6 point 1) :

| Module | Crate | Défaut | Coût éteint | Pourquoi à part |
|--------|-------|:------:|-------------|------------------|
| `offload` (le répartiteur processeur et carte graphique, DEC-173) | `t3dd_offload` | **actif par défaut**, décidé par le mainteneur (DEC-241, question 6 du §13.4) : la crate pose `active-by-default = true`, et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` reçoit la ligne de sa table des modules (§13.6, amendement demandé mot pour mot) ; tant que cet amendement n'est pas fait, la conformité refuse l'écart entre la crate et la table | nul (aucun nœud, aucune mesure) ; actif sans tâche à double version, il ne fait que lire deux compteurs par image ; essai `offload_off_costs_nothing` | il dépend du GPU, de la boucle et de l'ordonnanceur ; un jeu sans travail déplaçable n'en a pas besoin |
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

