# Design — Couche d'accès à la carte graphique (`gpu`)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-27 |
| **Specs d'entrée** | `docs/specs/rhi.md` (relue le 2026-11-27, commit `b6c5c42b`) ; pour ce qu'elles demandent à cette couche : `docs/specs/render-graph.md`, `docs/specs/shaders-et-pipelines.md`, `docs/specs/presentation-et-latence.md` |
| **Crates concernées** | `t3dd_gpu` (le modèle unique et le module `gpu`), `t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12` (les trois réalisations) ; six neuves, demandées par ce design, toutes en couche 2 : `t3dd_metal_bridge`, `t3dd_vulkan_bridge`, `t3dd_d3d12_bridge` (crates-frontière, §10), `t3dd_offload` (le répartiteur processeur et carte graphique, DEC-173, §3.22), `t3dd_gpu_work_graphs` (le module des graphes de travail, §3.3), `t3dd_gpu_kernels` (les noyaux de calcul communs, §3.15 ; son code attend `shaders-et-pipelines.md`) |
| **Designs dont celui-ci dépend** | `core.md`, `ordonnanceur.md`, `frame.md`, `reglages.md`, `commandes.md`, `ecs.md`, `workspace.md` (tous `VALIDÉ` ; pris tels quels, rien n'y est modifié ; ce qui leur est demandé est au §13.6 ; seule exception, par l'amendement 2 : la seconde partie de `metal-pont-L1` ajoute l'étape `bridge-alloc` à `tools/check.sh` et son profil au `Cargo.toml` racine, deux fichiers des lots de `workspace.md`, à qui la liste des étapes et `.github/workflows/ci.yml` sont demandés au §13.6 ; demande tenue par `workspace.md` amendement 18, et, par l'amendement 3 de ce design, chaque lot qui crée une crate-frontière ajoute son paquet à l'étape) |

Ce que ce design change pour le mainteneur, en une phrase : le moteur parle aux trois API
graphiques (Metal, Vulkan, Direct3D 12) par **un seul modèle**, écrit une fois en Rust sûr,
où rien n'attend la carte graphique pendant une image, où rien n'est envoyé quand rien ne
change, et où une panne de la carte graphique se lit jusqu'à la passe qui l'a causée.

## 1. Objectifs et non-objectifs

**Ce que ce système fait dans P2.**

1. Donner au reste du moteur (render graph, renderer, effets, physique d'effets, son,
   interface, éditeur) **un seul vocabulaire** pour la carte graphique : appareils, mémoire,
   ressources, tables de liaison, files à compteur, bandes de commandes, lectures, temps,
   diagnostic, capacités. Ce vocabulaire est le nôtre ; aucune API n'y transparaît.
2. **Trois réalisations écrites et à implémenter en P2** (DEC-148) : Metal (Metal 4 en voie
   principale, chemin Metal 3 écrit, DEC-158), Vulkan (1.3 avec chaîne de repli, tas de
   descripteurs en tête), Direct3D 12 (modèle de shader 6.6 et barrières renforcées). Metal
   sera mesuré sur la machine du moment (rien ne l'est encore : chaque chiffre attend son banc,
   §12) ; Vulkan et Direct3D 12 sont vérifiés en CI par des
   pilotes logiciels (lavapipe, WARP) et conçus sans être mesurés.
3. **L'interface que remplira un backend de console** (DEC-148 point 4) : le même contrat,
   plus un jeu d'essais de conformité que tout backend doit passer (§3.23).
4. **Plusieurs GPU et la mémoire séparée d'une carte graphique** prévus dans l'API dès P2
   (T-GPU-15, R8) : un appareil par GPU, des allocations exportables et des compteurs
   partagés, un usage écrit (calcul peu couplé, module éteint).
5. **Le modèle de liaison unique** (T-GPU-1, R1), **le modèle de threads** (aucun fil
   d'encodage natif, un fil de veille endormi par appareil), **la durée de vie** (un seul
   mécanisme : on rend après le compteur, la preuve dans la crate-frontière), **les files multiples** (T-GPU-3, R3), **les
   lectures asynchrones** (T-GPU-6), **le diagnostic en trois étages** (T-GPU-16, R9).
6. Ce que les études verrouillées imposent à la couche : capacités du pilotage par le GPU en
   trois niveaux (T-GPU-11, T-GPU-12), mémoire de tuile (T-GPU-8), rayons (T-GPU-17), temps
   GPU par étiquette (T-EFX-24), file de fond à basse priorité et répartiteur (DEC-173,
   T-AUD-9, T-PHY-9, T-ANI-11, T-EFX-29), vues au pluriel et images venues d'un runtime XR
   (T-XR-1, T-XR-2), surfaces partagées entre processus (T-EDI-1), capacités de matrices
   coopératives (T-RND-45), d'éparse, de retour d'échantillonnage, de file de copie et de
   lecture directe de fichiers vers la carte (T-IO-8, T-IO-9), contrat d'une réalisation
   WebGPU (T-WEB-12).

**Ce qu'il ne fait pas, et où c'est traité.**

| Hors de ce design | Où |
|-------------------|----|
| Déclarer les passes, déduire les coupures de synchronisation, choisir l'alias des transitoires, fusionner les passes sur un GPU à tuiles, choisir l'asynchrone | `render-graph.md` (P2) ; ce design fournit les primitives et les mesures |
| Compiler les shaders, l'inventaire des pipelines, la politique d'un pipeline imprévu, le préchauffage et ses commandes | `shaders-et-pipelines.md` (P2) ; ce design crée l'objet natif, compte et met en cache |
| La fenêtre, les entrées, le rythme, le nombre d'images en vol, le limiteur, le mode de présentation, la mesure de latence | `presentation.md` (P2) ; ce design fournit la surface native et ses horodatages |
| Le renderer, la scène GPU, le culling | `renderer.md` (P3) |
| La lecture des fichiers (io_uring, `pread`, et la lecture directe vers la carte côté fichier) | `io-et-streaming.md` (P4, `t3dd_io`) ; ce design fournit le côté carte graphique de la lecture directe (§3.17) |
| La réalisation WebGPU (chemin 2 de l'export) | `export-web-webgpu.md` (P8b, DEC-215) ; ce design en écrit le contrat et le profil simulé (§3.24) |
| Les panneaux de l'éditeur | P3b, P8 (« Dans l'éditeur », §9) |

**En quoi ce système fait mieux qu'Unreal.** Unreal est le minimum (DEC-069). Cette couche
ne dessine rien : elle apporte à C-10 (plus d'images par seconde) par le coût processeur de
la soumission, par le placement des barrières, par la mémoire de tuile et par l'asynchrone
quand un banc le montre gagnant ; à C-11 (image plus belle), elle n'enlève rien (mêmes formats, mêmes précisions,
HDR jusqu'à l'écran) et rend possibles les chemins qui l'améliorent (rayons, mesh, éparse).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une commande enregistrée est une petite donnée écrite dans un tampon réservé : aucune allocation, aucun appel virtuel, aucun destructeur par commande ; une bande inchangée n'est ni réécrite ni réencodée | RHI-F1, RHI-F7, RHI-F9 | C-2 (test `tape_records_without_allocation`) ; `bench/gpu-enregistrement` : ns par commande enregistrée et encodée ; le moteur étudié n'a ici qu'un constat de lecture, pas de chiffre : cible absolue proposée ≤ 10 ns d'enregistrement et ≤ 60 ns d'encodage natif par commande (estimation, à confirmer par le banc) |
| Rien n'attend la carte graphique sur un worker de frame ni chez le conducteur : lectures par anneau, attentes bornées réservées aux outils, acquisition de l'image à présenter hors de l'encodage natif | RHI-F4, RHI-F20, CL-4, CL-5, CL-9, CL-13 | test `no_gpu_wait_on_frame_threads` ; `bench/gpu-soumission` (temps processeur de la soumission d'une image) |
| Scène immobile : zéro soumission, zéro réveil, zéro travail GPU tant que la présentation ne redessine pas | RHI-F9, EX-9 | C-5 côté GPU, `bench/scene-immobile-gpu` (seuils fixés par le mainteneur, DEC-241, §12) |
| Un seul modèle de synchronisation sur les trois API, sans suivi du pilote sur Metal ; un vérificateur strict, rejoué sur chaque backend en CI, y compris Metal et le backend de référence : du code juste sur Metal est juste sur Direct3D 12 et Vulkan | RHI-F2, RHI-F11, RDG-F13, EX-4 | test `verifier_refuses_missing_cut_on_every_backend` ; B-GPU-2 (`bench/prep-gpu-barrieres`) |
| Le GPU à tuiles est lu comme tel : cibles sans mémoire, phases d'une même passe qui relisent la tuile, ensembles de résidence posés une fois par file ; Metal 4 en voie principale | RHI-F8, RHI-F21, RHI-F22 | B-GPU-4 (`bench/prep-gpu-tuiles`) → C-10 ; B-GPU-1 (`bench/prep-gpu-liaison`) |
| Pilotage par le GPU de niveau 1 partout, Metal compris : un lot de dessins dont le nombre est écrit par le GPU (tampon de commandes indirectes encodé par un noyau, exécuté sur une plage lue en mémoire GPU) | RHI-F6, EX-12 | B-GPU-6 (`bench/prep-gpu-indirect`) : 10³ à 10⁶ objets |
| Une panne GPU se rattache à la passe par un anneau de marqueurs écrit sur les trois API, Metal compris, sans outil extérieur ; le moteur rouvre l'appareil au lieu de s'arrêter. Ce que les essais prouvent, et rien de plus (§3.21) : la chaîne entière (panne, anneau relu, passe nommée) sur le backend de référence, et sous Direct3D 12 par le retrait d'appareil qu'il offre ; l'anneau écrit, relu et la passe nommée sur chaque API réelle, Metal compris, par une pause que l'API permet ; une vraie panne d'une vraie carte se rattache quand elle arrive, et son rapport dit si elle l'a été | RHI-F13, CL-7, EX-10, EX-17 | tests `provoked_fault_names_the_pass` (référence, Direct3D 12), `paused_pass_is_named_by_markers` (chaque API réelle) ; B-GPU-11 (`bench/prep-gpu-marqueurs`) pour le coût |
| Un seul mécanisme de durée de vie, commun aux trois API : une ressource n'est rendue qu'après le compteur de chaque file qui a pu la voir | RHI-F12, RHI-F16, CL-14 | test `retired_resource_outlives_every_queue` sur le backend de référence et les trois backends |
| La liaison sans copie de tas : une case de table n'est réécrite que libre ; aucune copie de tas, aucun rendez-vous | RHI-F17, CL-15, CL-3, Q-11 | test `table_update_needs_no_heap_copy` ; B-GPU-1 |


## 2. Exigences reprises des specs

### `rhi.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` aucun appel ne bloque le thread de rendu sans demande explicite au coût nommé | §3.11 : la soumission ne bloque pas ; les seules attentes (`wait_until`) sont bornées, refusées sur un worker de frame et chez le conducteur (`gpu.wait_in_frame`) ; §3.13 lectures par anneau ; §3.20 acquisition hors de l'encodage natif |
| `EX-2` enregistrement sans tas global ni destructeur par commande, vérifiable | §3.10 : bande de mots dans des morceaux réservés ; test `tape_records_without_allocation` (C-2) |
| `EX-3` destruction sûre sur tous les backends, un mécanisme unique et testable | §3.12 : retrait au compteur, le même pour tous ; `t3dd_gpu` en tient l'ordre, la crate-frontière en tient la preuve (§10, invariant 1) ; tests `retired_resource_outlives_every_queue`, `kept_tape_after_destroy_is_not_resubmitted` |
| `EX-4` état connu et vérifié ; divergence entre backends détectable sur Metal | §3.9 : coupures émises par le graphe ; vérificateur strict (modèle le plus exigeant) qui tourne sur tous les backends, Metal compris |
| `EX-5` Metal avec une seule file ; l'API exprime deux files sans les exiger | §3.9 : quatre files logiques, repliées quand le matériel n'en a pas ; un repli ne change aucun code appelant |
| `EX-6` bindless modèle principal, résidence dans le contrat | §3.7 : tables par indice, petites données poussées, résidence par tas |
| `EX-7` tout pipeline existe avant le premier dessin | §3.14 : création asynchrone au chargement, état `Pending`/`Ready`/`Failed` ; un enregistrement sur un pipeline non prêt est refusé, jamais attendu |
| `EX-8` lectures asynchrones par défaut, attente explicite et bornée | §3.13 |
| `EX-9` scène immobile : presque rien | §3.10 (bandes gardées), §3.11 (rien à soumettre, rien soumis ; fil de veille endormi sans délai) |
| `EX-10` panne GPU : dernière passe, ressources liées, type d'erreur | §3.21 : marqueurs de passe, rapport local |
| `EX-11` diagnostic et validation activables sans recompiler | §3.21 : réglages ; ce qui exige un redémarrage du processus ou la réouverture de l'appareil le déclare (`takes_effect`) |
| `EX-12` pilotage par le GPU comme chemin normal ; dire ce que Metal permet | §3.15, et §3.2 (P-1, P-2) : Metal permet l'encodage par le GPU et une plage lue en mémoire GPU |
| `EX-13` chaque action est une commande | §9 |
| `EX-14` aucune création de pipeline sur le fil qui encode les commandes natives, ni fatale | §3.14 : création sur des tâches de fond, échec rendu à l'appelant |
| `EX-15` dire quel mécanisme ordonne les accès entre encodeurs Metal et son coût | §3.9 : ressources non suivies (Metal 4 n'en a pas d'autres, §3.2 P-8) ; ordre donné par nos coupures (barrières de file de Metal 4, fences de Metal 3) ; coût à mesurer par B-GPU-2 |
| `EX-16` tampons temporaires sans verrou ni allocation par sous-allocation | §3.8 : anneau d'envoi par image, morceaux pris sans verrou |
| `EX-17` crash Metal rattaché à une passe, sans outil externe | §3.21 : sous Metal, marqueurs écrits, relus et passe nommée, prouvés par une pause permise (`paused_pass_is_named_by_markers`) ; la chaîne entière d'une panne est prouvée sur le backend de référence et sous Direct3D 12 ; une vraie panne de Metal se rattache quand elle arrive, et son rapport le dit (`pass_tied`) |
| `EX-18` aucune attente de fence au-delà d'un délai court ; au-delà, erreur diagnostiquée | §3.11 : `gpu.watch.hang_ms` ; au-delà, rapport et politique d'appareil perdu |

| Question | Réponse |
|----------|---------|
| `Q-1` fil dédié à l'encodage natif ? | **Non.** L'enregistrement et l'encodage natif sont des tâches de l'ordonnanceur ; un nœud exclusif soumet ; un seul fil dédié par appareil, endormi, pour la veille des compteurs (§3.10, §3.11) |
| `Q-2` format intermédiaire ou encodeurs directs ? | **Une bande de mots à nous**, sans destructeur, gardée tant qu'elle ne change pas, encodée en parallèle par blocs équilibrés sur les workers présents ; le choix se confirme par `bench/gpu-enregistrement` contre un encodage direct (§3.10, §11) |
| `Q-3` transitions sans appauvrir Metal ni le pénaliser | Coupures de synchronisation du modèle le plus exigeant ; chaque backend n'en garde que ce qui le concerne (Metal ignore les dispositions d'image) ; le vérificateur juge partout le modèle complet (§3.9) |
| `Q-4` périmètre du bindless sur Metal | **Tout** : textures, tampons, échantillonneurs, structures d'accélération, par une table d'arguments ou un tampon d'arguments de rang 2 (§3.7) |
| `Q-5` mémoire transitoire sur Metal | Tas de placement (Metal les offre dès Apple2, A1, §3.2 P-6) et coupures d'alias ; le choix des recouvrements est à `render-graph.md` (§3.8) |
| `Q-6` où vit l'acquisition de l'image à présenter | Hors de l'encodage natif et du rendu : l'image se rend dans une image du moteur, et la surface la recopie (ou la compose) dans l'image acquise, au dernier moment, sur le fil que `presentation.md` choisit (§3.20) |
| `Q-7` granularité du fil d'Ariane en livraison | Une marque par passe, au début et à la fin, toujours active ; plus fin en développement (§3.21) |
| `Q-8` validation hors développement | Les contrôles de poignée (génération) et de bornes faits au moment de l'enregistrement restent actifs ; les couches de validation des API et le vérificateur strict sont éteints dans un jeu livré (§3.21) |
| `Q-9` ce que D3D12 et Vulkan garantissent de plus que Metal | Rien n'est garanti à l'appelant : une file logique repliée a le même sens ; ce qui change est la vitesse, mesurée (§3.9, table des chemins) |
| `Q-10` actions de chargement et de stockage suffisent-elles pour la tuile ? | **Non** (§3.2 P-5 : la tuile ne survit pas d'une passe à l'autre) : il faut des **phases d'une même passe** qui relisent la tuile, et des cibles sans mémoire ; la machine de mesure est traitée comme un GPU à tuiles, par capacité lue (§3.16) |
| `Q-11` éviter la copie du tas à chaque mise à jour | Une case n'est réécrite que libre (rendue au compteur) ; on écrit directement dans la table visible du GPU, sans copie (§3.7) |
| `Q-12` références non retenues dans les command buffers Metal | Metal 4 ne retient jamais (§3.2) : la sûreté vient du retrait au compteur, dont la preuve est dans la crate-frontière (§3.12, §10). Metal 3 : command buffers **à références retenues** (amendement 6), parce que la valeur atteinte précède la fin du command buffer, jusqu'à laquelle Metal 3 exige que ses objets vivent ; le retrait au compteur reste la preuve pour tout le reste |

### Ce que les trois autres specs demandent à cette couche

| Exigence ou question | Prise en compte |
|----------------------|-----------------|
| `render-graph.md` `EX-4` alias sur Metal | §3.8 : tas de placement Metal, coupures d'alias |
| `render-graph.md` `EX-11` détection d'accès non déclaré en enregistrement parallèle | §3.9 : le vérificateur juge les bandes à la soumission, après l'enregistrement parallèle |
| `render-graph.md` `EX-12` modèle qui reflète Metal sans calcul d'états inutiles | §3.9 : en production, aucun état déduit ; la couche ne garde que la disposition des images là où l'API en a et l'enregistrement d'accès qui vérifie les coupures déclarées (DEC-241, écart partiel du §13.1) |
| `render-graph.md` `EX-13` rien ne dépend de l'asynchrone | §3.9 : les files repliées |
| `render-graph.md` `Q-4`, `Q-10` placement sur les tas Metal | §3.8, §3.2 (placement heap Apple2, placement sparse Apple8) |
| `render-graph.md` `Q-5` fusion et asynchrone exclusifs ? | La couche n'impose aucune exclusion : une passe fusionnée reste sur une file, l'asynchrone se décide par paire mesurée (B-GPU-3, B-GPU-4) ; la décision est à `render-graph.md` |
| `shaders-et-pipelines.md` `EX-6`, `EX-14` création hors des fils critiques, politique d'un pipeline non prêt | §3.14 |
| `shaders-et-pipelines.md` `EX-15` invalidation du cache détectée | §3.14 : identité du pilote, du système et du GPU fournie par la couche (`DriverIdentity`) |
| `shaders-et-pipelines.md` `EX-16`, `Q-9` table des capacités par classe de plateforme, un seul mode bindless | §3.5, §3.6, §3.7 (un mode, une réalisation par API ; le tier « liaison bornée » ne sert qu'au chemin WebGPU) |
| `shaders-et-pipelines.md` `Q-5`, `Q-6`, `Q-10` mise à jour du pilote, archive Metal, pipelines gardés | §3.14 et §3.2 (P-10) |
| `presentation-et-latence.md` `EX-5`, `Q-7` aucune attente de présentation sans délai | §3.20 : acquisition à délai borné, ou sans attente là où l'API l'offre |
| `presentation-et-latence.md` `EX-15` image perdue comptée | §3.20 : la surface compte les acquisitions manquées et les présentations jetées |
| `presentation-et-latence.md` `Q-4` horloge d'affichage | §3.20 : heure de présentation rapportée par chaque API, reliée à l'horloge monotone ; §3.21 : horloge GPU étalonnée |

### Ce que le brief et les études verrouillées imposent ici

Chaque ligne de la table « Études d'entrée obligatoires » du brief a sa réponse au §8
(« Techniques appliquées ») ; les décisions DEC-142, DEC-148, DEC-155 à DEC-158, DEC-173,
DEC-174, DEC-182, DEC-184, DEC-207 et DEC-215 sont reprises là où elles s'appliquent.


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
de la plateforme » de la table de `core.md` §3.2 : la crate `t3dd_gpu` pose
`active-by-default = true`). Hôtes : `game`, `editor`, `tool` ; jamais `server`. Pourquoi
actif par défaut : un jeu sans image est l'exception (un serveur dédié), et il retire le
module.

| Situation | Ce qui existe |
|-----------|---------------|
| **non choisi** | ni crate dans le binaire, ni commande `gpu.*` (« module absent »), ni réglage, ni fil ; les modules qui le requièrent (render graph, présentation, renderer) ne peuvent pas être pris (`requires`) |
| **choisi, éteint** | aucun appareil ouvert, aucun fil de veille, aucune mémoire GPU, aucune tâche ; les commandes répondent « module éteint » ; test `gpu_off_costs_nothing` (aucun fil, aucune allocation, aucun appel au backend) |
| **choisi, bloqué** (DEC-142) | aucun adaptateur utilisable (aucun GPU, pilote sous le plancher) : le module le dit avec la raison (`module.blocked { capability: "gpu.adapter", reason }`), et s'allume de lui-même si un adaptateur apparaît |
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
l'option `reference-backend` de `t3dd_gpu`, qui compile partout et que seuls les essais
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
  lue). Ce sont deux constantes nommées de `t3dd_metal_bridge`
  (`APPLE_FAMILY_FLOOR`, `APPLE_SYSTEM_FLOOR` : table des constantes, §9), vérifiées à
  l'ouverture : la famille par la question que l'appareil Metal pose sur ses familles, le
  système par sa version lue au démarrage (par `objc2::available!` depuis les retouches de
  l'amendement 7, ci-dessous ; `operatingSystemVersion`, qui existe sur les cinq systèmes, n'est
  plus la lecture du plancher ; que visionOS y rende sa propre numérotation, 2.x, et non celle d'iOS, n'est pas
  écrit dans la fiche lue : non vérifié, §13.3), et la cible de compilation des systèmes d'Apple
  est la même version minimale. **Le système lu, et son plancher** (retouches de l'amendement 7) :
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
  il tourne, et aucun Mac sous macOS 15, aucun casque sous visionOS 2 n'est refusé à tort. Les
  nombres de la macro et ceux d'`APPLE_SYSTEM_FLOOR` sont écrits une fois (une macro de la crate
  produit la constante et l'appel) ; la fonction qui décide, essayée sur toute machine avec le
  système et la version en entrée, reste celle de l'essai. La macro est constante, sans aucune
  lecture, quand la cible de compilation est déjà au plancher (sa documentation, lue), ce que
  sont les cibles du projet : le contrôle ne coûte rien, et reste une seconde barrière. Un appareil Metal au plancher porte donc toujours la liaison de rang
  2 et les ensembles de résidence (macOS 15 et iOS 18 les portent, A13) : la déclaration de nos
  tas par encodeur n'est pas écrite. **Un Mac à processeur Intel** (GPU de la famille Mac2, sans
  famille Apple) est **refusé par son nom** : `gpu.adapter_below_floor { missing:
  "gpu.family.apple7", reason: "Mac à processeur Intel (famille Mac2)" }`. Tout adaptateur sous le
  plancher est listé avec ce qui lui manque (`gpu.adapter.list`), jamais choisi en silence. **Le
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
| Metal 3 | tampon d'arguments de rang 2 de la même forme | idem | octets en ligne de l'encodeur (4 Ko au plus, A1) | ensemble de résidence, toujours : le plancher des systèmes d'Apple (macOS 15, iOS 18, DEC-241) le porte (A13) ; la déclaration de nos tas par encodeur n'est pas écrite |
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

### 3.8 Mémoire GPU : genres, tas, sous-allocation, alias, mémoire séparée

**Quatre genres de mémoire** (`MemoryKind`) : `Device` (lue par le GPU, la plus rapide),
`Upload` (écrite par le processeur, lue par le GPU), `Readback` (écrite par le GPU, lue par le
processeur, en cache), `DeviceVisible` (mémoire du GPU que le processeur écrit directement :
mémoire unifiée, ou fenêtre visible d'une carte séparée). Chaque réalisation dit quel type
natif sert chaque genre ; sur une mémoire unifiée, `Device` et `DeviceVisible` se confondent
et l'envoi devient une écriture directe ; sur une carte séparée, l'envoi passe par une copie,
sauf pour les petites données qu'un anneau d'envoi placé en `DeviceVisible` reçoit directement,
toujours par une tranche de cet anneau (F12) (fait `gpu.unified_memory`, taille de la fenêtre
lue).

**Tas et sous-allocation.** Toute ressource durable vit dans un **tas** de
`gpu.heap.block_bytes` (défaut dérivé d'une règle sur le budget ; `to_measure`, B-GPU-5),
sous-alloué par un allocateur à deux niveaux de listes libres (temps constant à l'allocation
et à la libération, fragmentation bornée), dont les métadonnées sont dans un `Pool` réservé
à la création du tas : **aucune allocation du tas du processeur pour allouer de la mémoire
GPU**. Au-delà de `gpu.heap.dedicated_min_bytes`, une ressource a son allocation propre. Les
classes de tas suivent ce que l'appareil permet (Direct3D 12 au palier 1 sépare tampons,
cibles et autres textures ; le palier 2 les mêle). Chaque allocation porte un
`MemoryAccount` déclaré par le module qui la demande (`core.md`) : la mémoire GPU se lit par
module.

**Placement et alias (pour `render-graph.md`, Q-5 de la spec).** Une ressource se **place** à
un décalage d'un tas (Direct3D 12 : ressource placée ; Vulkan : liaison de mémoire à un
décalage ; Metal : tas de placement, dès Apple2, A1, §3.2 P-6). Deux ressources dont les vies ne se
recouvrent pas partagent la même plage ; la coupure `Alias` les sépare (§3.9). Une ressource
placée est gardée par empreinte de sa description et de son décalage : un graphe qui
recompile la même chose ne recrée aucun objet natif. Le choix des recouvrements est au
render graph.

**Anneau d'envoi** (EX-16, RHI-F15). Par image en vol, une région linéaire de
`gpu.upload.bytes_per_image` octets en `Upload` (ou `DeviceVisible`). Un enregistreur y prend
des morceaux de `gpu.upload.chunk_bytes` par un ajout atomique, sans verrou ; il écrit dans son
morceau sans plus rien partager. La région revient quand le compteur de l'image est atteint.
**Dans la frontière** (amendement 5, ligne 4) : l'anneau est un `UploadRing`, un tampon marqué
« anneau d'envoi » (F6) coupé en régions, une par image en vol ; le pointeur de la mémoire est lu
une fois à la création par `contents()` et gardé dans un `AtomicPtr<u8>` de l'anneau (aucune marque
**neuve**, aucun message par tranche : l'anneau tient son tampon en vie, pour que le pointeur reste
valide même si l'appelant rend la case de la table, sous l'enveloppe des tampons de la frontière et
donc sous la marque P171, dont la liste le nomme depuis l'amendement 7 ; aucun message n'est envoyé à
ce tampon depuis les workers) ; `begin_region(&mut self, device: &BridgeDevice,
region, after: Option<NativeWait>)` ouvre une région seulement quand la valeur `after` est
atteinte, lue sur le compteur de sa file dans l'appareil, sinon rend `RegionOutcome::NotYet` sans
attendre et sans rien changer (P32 ; ouverte : `RegionOutcome::Opened` ; amendement 6) ;
`upload_slice(&self, region, bytes) -> Result<UploadSlice<'_>, UploadFull>` prend une tranche par
**une comparaison-échange** sur la position de la région, qui n'avance que si la tranche tient
(`gpu.upload_full` sinon, la position inchangée), et rend un `UploadSlice` (`bytes(&mut self) ->
&mut [MaybeUninit<u8>]`, `offset(&self) -> u64`, son décalage dans le tampon) d'octets **non
initialisés** (un tampon placé n'est pas remis à zéro, et la fiche de `contents()` ne dit rien du
contenu de départ, lue le 2026-11-28), alignée sur `UPLOAD_SLICE_ALIGNMENT` (amendement 8, ligne
7 : la plus stricte des contraintes d'une **source** de copie, pour qu'une tranche soit la source de
toute copie : `APPLE_BUFFER_COPY_ALIGNMENT`, 4 octets, d'un tampon vers un tampon, et, d'un tampon
vers une texture, un décalage multiple de la taille d'un pixel, ou d'un bloc pour un format
compressé, fiche `copy(from:sourceOffset:sourceBytesPerRow:sourceBytesPerImage:sourceSize:to:…)`,
déjà tenue par la frontière ; la plus grande de ces tailles est **calculée** sur la table des formats
que la frontière admet, jamais écrite : 16 octets aujourd'hui) ; un seul `unsafe`, P190. Coût : au
plus 12 octets de bourrage de plus par tranche, aucune opération de plus. Vulkan suit la même règle
(décalage multiple de la taille d'un bloc de texels ; règles non relues ici, lot `vulkan-pont-L1`) ;
Direct3D 12 demande un décalage multiple de 512 octets pour la source d'une copie vers une texture,
sauf quand l'appareil dit porter les copies sans cette contrainte (*Uploading texture data through
buffers*, Microsoft, lue le 2026-11-29) : une seule valeur pour toutes les tranches y perdrait
jusqu'à 511 octets par petite tranche, et sa frontière prendra l'alignement par sorte de tranche, à
son lot (`d3d12-pont-L1`). Pourquoi pas un ajout atomique (amendement 6) : un ajout refusé
avance la position quand même, et des refus répétés, de tailles données par l'appelant, la
feraient boucler jusqu'à recouvrir une tranche vivante ; la preuve de P190 serait alors bornée par
le nombre de fils, pas exacte. Coût par tranche : une lecture atomique du pointeur, une
comparaison-échange (plus, seulement sous concurrence), une comparaison ; aucun message, aucune
copie ; la forme « lecture, puis ajout » ne revient que si `bench/gpu-enregistrement` (tranches
prises par tous les workers) la montre plus rapide au-delà du bruit, avec sa preuve écrite.
**Règle de sûreté, posée sur la région et non sur le genre de mémoire** (amendement 2, ligne 8 ;
§10 invariant 2, P30) : aucune région qu'une tranche du processeur peut écrire n'est jamais
destination d'une écriture de la carte, où que vive l'anneau (`Upload` ou `DeviceVisible`). La
frontière la tient ainsi :
- **la marque** se pose à la création, par F6 : la description de tampon de la frontière porte
  un champ « anneau d'envoi », que seul l'anneau de `t3dd_gpu` remplit ; un tampon ainsi marqué,
  de genre `Upload` ou `DeviceVisible`, **est refusé à sa création s'il demande un usage
  d'écriture de la carte** (destination de copie, stockage, cible : `gpu.usage_mismatch`), une
  comparaison hors image ;
- F12 ne donne de tranche que dans un tampon marqué ;
- toute écriture de la carte vers lui est alors refusée par la comparaison d'usage que la
  frontière fait déjà à l'encodage et à la création de vue (P17, P56) : **aucune comparaison de
  plus sur le chemin d'une image**.

Un tampon `DeviceVisible` non marqué ne donne jamais de tranche : la carte peut y écrire. Essai
`device_visible_upload_ring_refuses_gpu_writes` (un anneau en `DeviceVisible` : création avec
un usage d'écriture refusée ; copie vers lui et vue modifiable refusées).
Région pleine : `gpu.upload_full`, avec la taille demandée et la place restante ; jamais de
croissance pendant une image ; la région s'agrandit au point de service suivant, comptée,
hors de la fenêtre de C-2.

**Tampons à plages** (T-ANI-11). `RangeBuffer` : un tampon `Device` durable, découpé en plages
par le même allocateur ; on y écrit des différences par l'anneau d'envoi. Une plage
inchangée n'envoie rien. C'est la forme des tampons persistants du skinning et des foules.

**Budget et pression.** Le budget se lit (Metal : taille de travail recommandée et taille
allouée ; Direct3D 12 : `QueryVideoMemoryInfo` et sa notification ; Vulkan :
`VK_EXT_memory_budget` si présent), par la fonction F25 de la frontière, au point de service
(et sur l'avis de Direct3D 12, qui réveille le point de service ; Vulkan et Metal n'ont pas
d'avis : une lecture par point de service, une requête au pilote), et se publie (`gpu.memory.budget_bytes`). La pression
(`normal`, `warning`, `critical`) se classe par deux seuils réglables ; elle émet
`gpu.memory.pressure_changed` ; à `critical`, le point de service rend les blocs de tas vides.
Direct3D 12 : l'éviction ne vise que des tas que leur propriétaire a marqués « évinçables »
(le chargement progressif, P4) ; un `MakeResident` qui échoue refuse l'envoi et le dit (§3.2
P-15). Éviction, retour en résidence et priorité de mémoire (Vulkan, quand l'extension est
lue) passent par la fonction F20, au point de service : un tas n'est évincé qu'une fois atteinte
la dernière valeur qui l'emploie, et rendu résident avant toute soumission qui le nomme (P151).

**Sous Metal, une ressource n'est nommée qu'une fois résidente** (amendement 2, ligne 11 ;
P180). Un command buffer de Metal 4 ne rend rien résident de lui-même (ses encodeurs n'ont plus
les méthodes de résidence : un ensemble posé sur la file ou le command buffer les remplace,
*Understanding the Metal 4 core API*, lu) ; sous Metal 3, la règle de l'accès par
indice n'est pas relue (non vérifiée, §13.3), et la même règle s'y applique, par prudence. Apple : les ajouts et retraits d'un ensemble de résidence « ne
prennent effet qu'à l'appel de `commit()` », et Metal attache les ensembles de la file à un
command buffer « quand vous le validez » (fiche `MTLResidencySet`, lue le 2026-11-27). D'où :
- une ressource **placée dans un tas déjà résident** est résidente dès sa création (« ajouter …
  une ressource qui vient d'un tas rend le tas entier résident », même fiche) : nommable tout
  de suite ;
- une ressource **de son allocation propre** entre dans l'ensemble au point de service suivant,
  qui valide l'ensemble **une fois** pour tout ce qu'il a ajouté, puis lève le **bit « prête »
  du mot d'état** de chaque case (un `fetch_or`). Elle est donc **nommable après ce point de
  service** (une image peut enjamber un point de service : c'est le point, pas l'image, qui
  compte). Avant, un lot qui la nomme saute la commande et le dit
  (`gpu.not_resident_yet`) ; le contrôle ne coûte **aucune lecture de plus** : la lecture de la
  table lit déjà ce mot d'état (statut, génération) et y teste un bit de plus. Un second mot
  « prête », lu à part, coûterait une lecture `Acquire` par objet lu : écarté. `bench/prep-gpu-liaison`
  (B-GPU-1) chiffre la lecture de la table avec ce bit. Essai
  `own_allocation_is_named_from_the_next_image`. **Ce qui entre, et quand le bit se lève**
  (amendement 8, ligne 8) : entre dans l'ensemble **tout objet publié depuis le point de service
  d'avant dont la case tient encore l'objet**, vivant **ou déjà en retrait** : une vue peut tenir
  une ressource retirée avant son premier point de service (P13, §3.12 point 5), et un rendu ne
  peut pas précéder ce point, puisqu'il attend `K ≥ r` ; le bit « prête » n'est levé que sur ce
  qui est entré, après la validation qui le contient ; un mot qui passe en retrait **garde** son bit
  « prête » (le rendu en deux temps ne le lit qu'à dépendants nuls, donc sans vue). Coût : rien de
  plus par image ; au point de service, un ajout à l'ensemble pour un objet retiré avant d'y être
  entré, cas rare, qui en sort au rendu en deux temps comme tout autre. Essai
  `retired_before_service_resource_held_by_a_view_becomes_resident` ;
- **une vue** (F7) n'écrit sa case que si sa ressource est prête. Sinon, la case est réservée :
  elle garde **la vue neutre** qu'elle tient depuis son dernier rendu (§3.12 point 6), ou depuis
  l'ouverture pour une case jamais servie (F2 remplit toute la table de la vue neutre, une fois,
  hors image ; amendement 2), si bien
  qu'un shader qui lit cet indice pendant l'image lit la texture neutre, jamais une ressource non
  résidente (une vue de tampon n'attend jamais : point suivant, amendement 8) ; elle est posée sur une pile sans verrou chaînée dans les métadonnées
  des cases elles-mêmes (rien ne s'alloue), que le point de service **prend entière en un seul
  échange** (aucune case ne peut revenir sous un ancien sommet : pas de problème ABA) ; il écrit
  chaque case juste après la validation qui rend sa ressource résidente (la vue retient sa
  ressource, P13 et §3.12 point 5). L'appelant n'a rien à refaire. Essai
  `view_case_waits_for_residency`.
- **la valeur neutre a la sorte de la vue** (amendement 8, ligne 9). Une case de texture vide
  tient l'identifiant de la **texture neutre** ; une case de tampon vide tient l'adresse du
  **tampon neutre** : un tampon de l'appareil, de son allocation propre, créé à l'ouverture avec la
  table, de `gpu.bind.neutral_buffer_bytes` octets (§9), **mis à zéro par sa création** (fiche
  `makeBuffer(length:options:)` : « crée un tampon que la méthode remplit de zéros », lue le
  2026-11-29), résident avec la table et gardé à F3 comme la texture neutre. La table de Metal 4
  ne range pas les sortes à part : une case jamais servie, dont aucun indice n'est encore donné,
  garde la valeur de l'ouverture (la texture neutre) ; une case que sa vue rend reçoit la valeur
  neutre **de la sorte de cette vue** (l'écriture du nul prend la sorte). **Une vue de tampon ne se crée que sur un tampon prêt** : sur un tampon de son allocation
  propre qui attend encore la résidence, F7 refuse par `gpu.not_resident_yet`, avant tout appel
  natif, au lieu de mettre la case en attente comme pour une texture. Raison : une vue de texture
  neutre se lit sans risque à toute coordonnée (une texture d'un texel), alors qu'un shader lit un
  tampon par son adresse jusqu'à la taille **du vrai tampon**, que le tampon neutre ne peut pas
  avoir pour tout tampon ; une case de tampon n'est donc jamais lue avant de tenir l'adresse de sa
  ressource. Le tampon neutre ne sert donc qu'après le rendu d'une vue de tampon (un indice
  périmé, §3.7) : il garde « jamais une mémoire rendue » pour toute lecture dans ses
  `gpu.bind.neutral_buffer_bytes` premiers octets ; au-delà, la lecture d'un indice périmé est de
  la classe « ce que fait la carte », non tenue, comme toute lecture d'un shader hors de son tampon.
  Ce que voit l'appelant : le délai d'un point de service avant de créer la vue d'un grand tampon
  créé à part, le même que pour le nommer (ci-dessous) ; `t3dd_gpu` rend `GpuError::NotResidentYet`
  et l'appelant refait la vue quand `buffer_state` dit `Ready`. Vulkan et Direct3D 12 n'ont pas ce
  délai ; leurs descripteurs nuls portent la taille (Direct3D 12 ; Vulkan quand la robustesse le
  dit), et le tampon neutre n'y sert que là où le nul n'est pas lu. Coût : rien par image ; à
  l'ouverture, une allocation de `gpu.bind.neutral_buffer_bytes`. Essais
  `buffer_view_case_holds_the_neutral_buffer` et `buffer_view_on_a_buffer_not_ready_is_refused`.

**Ce que voit l'appelant, et pourquoi le délai reste** (amendement 2, ligne 11). Sous Metal, une
ressource **de son allocation propre** (au-delà de `gpu.heap.dedicated_min_bytes`) n'est
nommable qu'après le point de service qui l'a rendue résidente ; avant, la commande qui la
nomme est sautée et comptée (`gpu.not_resident_yet`, publié par `gpu.status`), jamais un accès
invalide, et une vue sur elle lit la vue neutre. Les ressources placées dans un tas, dont toutes
les ressources transitoires du graphe de rendu, n'ont aucun délai. Vulkan et Direct3D 12 n'en
ont pas.

**La voie demandée, étudiée : un ensemble de résidence porté par le lot.** Apple permet
d'attacher un ensemble à un command buffer (`useResidencySet(_:)`, macOS 15, iOS 18 ; « chaque
command buffer peut tenir une liste d'au plus 32 ensembles », fiche lue le 2026-11-27 ; Metal 4
de même, *Simplifying GPU resource management with residency sets*, lu) ; Metal rend les
allocations de l'ensemble résidentes « avant que le GPU exécute les passes du command buffer »
(même article). Chaque lot aurait son ensemble, dans ses pièces ; en encodant, il y ajouterait
toute ressource qu'il nomme dont le bit « prête » est bas, et ne validerait l'ensemble, puis ne
l'attacherait, qu'à la soumission et seulement s'il en a ajouté une. Elle **ne tient pas**, pour
deux raisons écrites :
1. **elle ne couvre pas la lecture par indice**, qui est la voie ordinaire des shaders (§3.7) :
   une case de vue est lue par tout lot qui a l'indice, sans que ce lot la nomme. La case ne peut
   donc toujours être écrite qu'après que la ressource est dans l'ensemble de la file, et la vue
   neutre reste lue pendant cette image : le délai visible ne disparaît pas ;
2. **le rendu d'une ressource ajoutée à l'ensemble d'un lot** demanderait de savoir quels lots
   la tiennent : Apple ne dit pas si un ensemble retient ses allocations (fiche lue), donc
   l'ensemble du lot ne doit jamais nommer une ressource rendue ; il faudrait une liste par lot
   des ressources ajoutées, à capacité bornée, et un compte par ressource, pour un gain limité
   aux commandes qui nomment la ressource directement (copie vers elle, cible).

Le délai reste donc, et c'est une **limite dite**, posée au mainteneur par la **question 12 du
§13.4** (ses options : cette voie pour les seules commandes qui nomment, ou un ensemble par file
vidé sous le jeton de soumission, qui lève tout). D'ici sa réponse :
- **l'appelant lit l'état d'une ressource** au lieu de suivre une « image de création » qu'il ne
  connaît pas (une ressource se crée souvent sur une tâche de fond, §5) :
  `GpuDevice::buffer_state(id)` et `texture_state(id)` rendent `Ready` ou `AwaitingResidency` (une
  lecture du mot d'état, par F11 `is_ready`) ; sous Vulkan et le backend de référence, toujours
  `Ready` ; sous Direct3D 12, `AwaitingResidency` pour une ressource évincée, jusqu'au point de
  service qui la rend résidente (P151) ; méthode `DeviceBackend::is_ready` de chaque réalisation ;
- **le point de service est demandé, puis l'image suivante** (amendement 2, ligne 11) :
  - une création de son allocation propre sous Metal **demande le point de service** qui la
    rendra prête, comme une destruction le fait (§3.12 point 4) : `t3dd_gpu` réveille le
    conducteur par son `WakeHandle` (une écriture, sans verrou ni allocation), qui fait un point
    de service même au repos ; quand une image tourne, le point de service qui la suit suffit et
    le réveil n'ajoute rien ;
  - **le point de service qui rend prête au moins une ressource créée depuis le précédent demande
    l'image suivante**, que la ressource ait été nommée ou non, par la demande d'image du système
    que `frame.md` écrit à son amendement 13, point 91 : **`ImageRequestHandle::request_all()`**,
    appelée **au plus une fois par point de service** qui a rendu une ressource prête (amendement
    3, ligne 5). Le module `gpu` reçoit la poignée à son installation, hors image
    (`FrameConductor::image_requests`), et la garde dans son `GpuDevice` ; c'est `gpu-L3` qui
    l'appelle, au point de service, et le lot `frame-demande-image` qui l'écrit se fusionne avant
    lui. Une image qui a sauté une commande, montré la vue neutre, ou attendu l'état `Ready`, est
    suivie d'une image juste, même quand rien d'autre ne change (D16, l'éditeur au repos) : la
    boucle la dessine depuis le dernier état publié, sans pas neuf de la simulation, et au plus une
    par étage de sortie entre deux images, quelles que soient les demandes. **Sans poignée** (le
    module de la boucle ne l'a pas donnée : un outil sans boucle, un essai), rien n'est demandé :
    la ressource est nommable à l'image suivante, quand elle vient ;
  - coût : un réveil par création propre sous Metal, et au plus une demande d'image par point de
    service qui a rendu une ressource prête, rien sinon (sans demande, la boucle ne paie qu'une
    lecture atomique par cycle, `frame.md` point 91) ; non mesuré, `bench/scene-immobile-gpu`
    le compte (réveils et images). Essai `readiness_requests_the_next_image` : un éditeur au
    repos, une texture sans vue créée par une tâche de fond, son état lu `AwaitingResidency`,
    puis, sans autre événement, un point de service et une image où elle paraît ;
- un cas du jeu de conformité, `own_allocation_named_in_its_creation_image`, dit « exécutée » ou
  « sautée et comptée » selon le backend.

L'autre voie, un ensemble par fil créateur, est écartée aussi : les méthodes d'un ensemble ne
sont pas sûres entre fils (fiche lue), une file en porte au plus 32 (*Metal Feature Set Tables*,
page 8, lue) alors que le nombre de fils se lit au démarrage (DEC-148), et le retrait au rendu
toucherait l'ensemble d'un autre fil.

Vulkan et Direct3D 12 n'ont pas cette attente : une ressource y est résidente à sa création
(§3.7), sauf l'éviction de Direct3D 12 (P151).

### 3.9 Files, compteurs, coupures de synchronisation (T-GPU-3, T-GPU-9, R2, R3, EX-4, EX-5, EX-15)

**Quatre files logiques** (`QueueRole`) : `Main` (graphique, calcul, copie), `Compute`
(calcul asynchrone), `Copy` (transferts), `Background` (calcul de fond à basse priorité,
DEC-173). À l'ouverture, une table (`QueueMap`) dit pour chacune la file native qui la sert,
ou la file logique où elle est **repliée**. Chaque file logique a son **compteur** de 64 bits,
qui ne fait que croître.

- **Une soumission** porte des bandes et des attentes (`TimelinePoint { role, value }`) ; elle
  **reçoit** son signal : c'est la crate-frontière qui tient la valeur suivante de chaque file
  native et la rend à `submit`, jamais l'appelant qui la fournit (Vulkan exige qu'une valeur
  signalée sur un sémaphore à compteur soit plus grande que sa valeur courante et ne s'en
  écarte pas de plus que `maxTimelineSemaphoreValueDifference`, règles VUID-VkSubmitInfo2-semaphore-03882
  et -03883, chapitre des command buffers de la spécification, lu le 2026-11-27). Une attente
  n'est acceptée que vers une valeur **déjà soumise** de sa file, et à moins de la limite de
  l'appareil de la valeur atteinte (VUID-VkSubmitInfo2-semaphore-03884) : deux comparaisons par
  attente. Une file repliée garde son compteur à elle : la
  couche tient la correspondance entre ses valeurs et celles de la file qui la porte ; une
  attente entre deux files repliées sur la même file native disparaît, mais **l'ordre de la file
  ne suffit pas seul** à ordonner deux passes (amendement 5, ligne 1) : **la couche** change
  elle-même l'attente disparue en une coupure au début du lot qui attendait, posée par la frontière
  à l'encodage de sa première passe (Metal 3 : l'attente de la fence de la file ; Metal 4 : une
  barrière de file ; Vulkan : une barrière dont la première portée couvre les commandes plus tôt
  dans l'ordre de soumission, non relue mot à mot ici, lot `vulkan-L1` ; Direct3D 12 : une
  barrière, non relue, lot `d3d12-L1`), aux étages les plus larges ; l'appelant n'en pose aucune
  et ne voit aucune différence. Coût : un message par attente disparue. Essai
  `folded_queue_wait_becomes_a_cut`. Le contrôle des accès
  déclarés compte alors cette coupure comme celle de la frontière de la passe qui attend. **Aucun code appelant ne change** selon que les files sont réelles ou repliées
  (EX-5, Q-9).
- **Par API** : Direct3D 12, une fence à valeur par file native ; Vulkan, un sémaphore à
  compteur par file native ; Metal, un événement partagé par file native (lisible par le
  processeur). L'attente d'une autre file devient l'attente native de sa valeur.
- **Priorité de la file de fond** : Vulkan, priorité globale basse si l'extension est lue ;
  Direct3D 12, la priorité globale « au repos » d'une file créée avec la priorité dynamique,
  si le système l'accepte (M7 ; la spécification dit qu'elle vaut pour tout le groupe
  d'ordonnancement de la file : la file de fond en a un à elle) ; Direct3D 12 n'a **pas** de
  priorité basse à la création (normale, haute, temps réel seulement, M7) : sans la priorité
  dynamique, la file de fond y tourne à la même priorité que la file principale, et les
  **tranches bornées** (`offload.background.slice_us`) s'y appliquent comme sous Metal ;
  Metal : aucune priorité de file trouvée (§3.5) : la file de fond y est **repliée en tranches
  bornées** soumises après l'image, jamais avant (DEC-173). La règle est la même partout :
  priorité basse lue et acceptée, sinon tranches.
- **L'asynchrone n'est jamais présumé** (B-GPU-3) : `gpu.queue.compute` vaut `auto`, dont la
  règle est « réelle si l'appareil a une file de calcul distincte et que la table de
  politique mesurée de `render-graph.md` a au moins une paire gagnante ; repliée sinon » ;
  sur Metal, repliée tant que B-GPU-3 n'a pas montré de gain (§3.2 P-7).

**Les coupures de synchronisation** (`SyncCut`), émises par le render graph, groupées par
frontière de passe, une seule écriture par lot de coupures :

| Coupure | Sens | Direct3D 12 | Vulkan | Metal 4 | Metal 3 |
|---------|------|-------------|--------|---------|---------|
| `Stages { before, after, before_access, after_access }` | les écritures des étages `before` sont visibles des étages `after` | barrière globale renforcée | barrière mémoire de `synchronization2` | barrière de file consommatrice entre passes ; **dans une passe : barrière de file, puis barrière d'encodeur** (amendement 5, ligne 1) | fence de la file, mise à jour par chaque passe en se fermant, attendue par la passe qui suit la coupure (une coupure au milieu d'une passe de rendu ou de copie la ferme) ; **dans un encodeur de calcul : l'attente de cette fence posée à la coupure, puis la barrière mémoire** (amendement 5, ligne 1) |
| `Layout { texture, range, from, to }` | changement de disposition d'une image | barrière de texture renforcée | barrière d'image | ignorée (Metal n'a pas de disposition) | ignorée |
| `Alias { before, after }` | une plage passe d'une ressource placée à une autre | barrière d'alias | barrière d'image ou de mémoire à disposition indéfinie | barrière de file (ressources non suivies) | fence |
| `Handoff { resource, from, to }` | une ressource change de file | disposition commune, attente du compteur | transfert de propriété de famille (mode exclusif) ou rien (mode concurrent) | rien de plus que l'attente du compteur | idem |
| `Discard { texture }` | le contenu n'importe plus | rejet du contenu | disposition indéfinie | action de chargement « ne rien garder » | idem |

Nos étages et nos accès sont **les nôtres** (`StageMask`, `AccessMask`, `Layout`), du modèle
le plus fin des trois API ; chaque réalisation n'en garde que ce que son API connaît (Metal
ignore les dispositions et regroupe les lectures : Q-3). Contre la limite d'Apple sur les
barrières dont l'« après » est l'étage fragment (§3.2 P-8), Metal 3 passe par une fence entre
passes de rendu. Une fence attendue est toujours une fence mise à jour plus tôt dans l'ordre de
soumission, et la paire d'un transfert de propriété de Vulkan (libération, acquisition) est
émise des deux côtés à partir d'une même coupure : la frontière écrit les deux (P139, P140).

**Les coupures sous Metal, règles lues** (amendement 2, ligne 7 ; pages d'Apple lues le
2026-11-27 : *Resource synchronization*, *Synchronizing passes with a fence*, *Synchronizing
passes with consumer barriers*, fiches `MTLFence` et
`MTL4CommandEncoder.barrier(afterQueueStages:beforeStages:visibilityOptions:)`) :
- **Metal 4** : une coupure `Stages` entre passes devient **une** barrière de file consommatrice
  posée dans la passe qui consomme, avec les étages attendus et les étages qui attendent dans le
  même appel : Apple dit qu'une barrière « ordonne le travail, pas les autres barrières », et que
  deux barrières ne se composent pas par un étage commun sans travail entre elles ; la frontière
  n'enchaîne donc jamais deux barrières pour en faire une. Les étages peuvent nommer des étages
  sans rapport avec l'encodeur courant (fiche lue). **Dans une passe** (une coupure entre deux
  commandes d'une même passe ; amendement 5, ligne 1, après son contrôle) : **deux messages, la
  passe restant ouverte**. D'abord la barrière de file, `barrierAfterQueueStages:beforeStages:` :
  « Encode a barrier that guarantees that any subsequent work you encode in the current command
  encoder that corresponds to the `beforeStages` stages doesn't proceed until Metal completes all
  work prior to the current command encoder corresponding to the `afterQueueStages` stages » ; elle
  attend donc les passes d'avant (un effacement fait dans une passe de rendu d'avant, sans coupure
  entre elles). Puis la barrière d'encodeur, `barrierAfterEncoderStages:beforeEncoderStages:` :
  « Encode a barrier that guarantees that any subsequent work you encode in the *current command
  encoder*, corresponding to `beforeEncoderStages`, doesn't begin until all prior commands in this
  command encoder, corresponding to `afterEncoderStages`, completes » ; elle attend les commandes de
  la même passe. La barrière d'encodeur seule ne suffit pas : elle n'attend rien des passes d'avant.
  (Documentation des deux méthodes dans `objc2-metal` 0.3.2, `MTL4CommandEncoder.rs`, reprise des
  en-têtes d'Apple, lue le 2026-11-28.) La page *Synchronizing passes with consumer barriers* (lue le
  2026-11-28) pose dans son exemple la barrière de file « just before the dispatch command stage in
  the second pass », et dit qu'elle « temporarily blocks the GPU from running the specific stage types
  you pass to the `beforeStages` parameter in the current pass, and all subsequent passes in the same
  queue » : posée au milieu d'une passe, elle retient les étages nommés **de toute la passe**. La même
  documentation dit que « Metal can reorder the exact point where it applies the barrier » : **seul
  le sens de ce déplacement n'est pas écrit** ; d'après la page des barrières consommatrices, il est
  plus tôt (toute la passe), ce qui reste juste et ne coûte que du recouvrement : non vérifié sur ce
  seul point. Voie prudente si cette lecture tombe : fermer la passe, puis la barrière de file au
  début de la suivante (la voie que le code suit aujourd'hui). Coût : deux messages par coupure dans
  une passe, contre une fin, une création d'encodeur et une barrière pour la voie prudente ; non
  mesuré, `bench/gpu-enregistrement` ;
- **Metal 3** (amendement 5, ligne 1, qui remplace la règle d'une fence par lot) : **une fence par
  file native**, possédée par l'appareil, que **chaque passe met à jour en se fermant**, à l'étage
  le plus large de la passe (P139) ; une coupure fait attendre cette fence à la passe qui la suit,
  qu'elle soit dans le même lot ou au début du lot suivant de la file. Apple, mot à mot : « The
  GPU pauses before running the commands you encode in the consuming pass after the wait command
  until the GPU runs all update commands you encode for the same fence in the other **relevant**,
  producing passes » ; « A fence resolves access conflicts between commands in different passes
  that you submit to the same command queue, including the passes you commit in other command
  buffers » ; « the GPU can run multiple commands at the same time, including those from: Multiple
  passes » (*Synchronizing passes with a fence*, lue le 2026-11-28). **Lu, interprété** : une
  attente attend les mises à jour de la fence encodées dans les passes d'avant de la file, chaque
  passe étant « pertinente » parce qu'elle la met à jour ; la page ne décrit que le réemploi d'une
  fence « après une attente », rien d'une fence mise à jour N fois avant une attente : **non
  vérifié**. **Voie prudente si cette lecture tombe** : chaque passe attend aussi, à son ouverture,
  la fence qu'elle met à jour à sa fermeture ; les passes d'une file forment alors une chaîne, au
  prix du recouvrement des passes sur la carte (un message de plus par passe, et le parallélisme
  entre passes perdu). Sans coupure, deux passes, même d'un même command buffer, ne sont ordonnées
  par rien. Une passe qui produit est encodée, ou son command buffer validé, **avant** celle qui
  consomme (fiche `MTLFence` : « commit the command buffers with the producing passes before those
  with the consuming passes »), ce que l'ordre de `SubmitTask` donne ; une fence reprise dans une
  même passe s'attend d'abord, puis se met à jour. **Une coupure au milieu d'une passe de rendu ou
  de copie la ferme** : la passe fermée met à jour la fence, la suivante l'attend (un encodeur de
  copie de Metal 3 n'a pas de barrière dans la passe). **Dans un encodeur de calcul**, la frontière
  pose l'attente de la fence **à la coupure**, puis la barrière mémoire : « the commands you encode in
  the consuming pass after the wait command » attendent (même page), et les commandes d'avant la
  coupure gardent leur recouvrement ; lot `metal-pont-L2`, essai
  `compute_cut_orders_every_pass_before_it`. **Deux encodeurs de deux fils** mettent à jour
  la même fence de file en même temps (encodage parallèle, §3.10) : la fence est déclarée
  `Sendable` par Apple, la règle d'un encodage concurrent qui la nomme n'est pas écrite : non
  vérifié ; voie prudente : une fence par worker et par file, attendue toutes par une coupure (un
  message par worker de plus par coupure), prise si l'essai ou le vérificateur de Metal la
  contredit, lot `metal-pont-L1`. Coût : sur le processeur, un message par passe (la mise à jour)
  et un par coupure (l'attente) ; sur la carte, une attente attend toutes les passes d'avant de la
  file, aux étages nommés, ni plus ni moins qu'une barrière de file de Metal 4 ; aucune fence par
  lot. Essais `cut_orders_every_pass_before_it` et `cut_at_batch_start_orders_the_previous_batch`,
  sur les deux chemins ; un essai qui réussit ne prouve pas l'absence d'une course : le
  vérificateur de Metal (validation de l'API) les rejoue au lot ;
- **quelle commande prend une coupure en attente** (amendement 8, ligne 10 ; une coupure posée
  entre deux passes attend la passe qui consomme). « La passe qui consomme » est **la première
  commande dont la sorte (copie, calcul, rendu) a ses étages dans `after`** ; une commande d'une
  autre sorte passe sans la prendre, et la coupure reste en attente. Sous Metal 4, cette passe
  porte la barrière de file, qui nomme **tous** les étages de `after` : elle retient aussi les
  passes suivantes de la file à ces étages (page des barrières consommatrices, ci-dessus), et la
  coupure est alors servie. Sous Metal 3, une attente de fence ne retient que sa passe : la coupure
  garde la liste des sortes de `after` encore à servir (trois bits), chaque passe d'une sorte de la
  liste attend la fence à son ouverture et retire sa sorte, et la coupure est servie quand la liste
  est vide ; une coupure neuve s'ajoute à la liste en cours (une attente de la fence attend toutes
  les mises à jour d'avant, celles de la coupure d'avant comprises). Coût : sous Metal 4, rien de
  plus (une comparaison de bits par commande, sur un mot déjà lu) ; sous Metal 3, un message
  d'attente par sorte de `after` servie, au plus trois par coupure, contre un aujourd'hui, et
  seulement quand des passes de plusieurs sortes suivent la coupure. Une coupure dont aucune
  commande ne vient avant la fin du lot n'est pas écrite : la voie écrite est la coupure de tête du
  lot suivant, que la couche du dessus pose (amendement 5, ligne 18 (a)). Vulkan et Direct3D 12
  n'ont pas ce cas : leur barrière s'écrit à sa place dans la liste et vaut pour tout ce qui suit.
  Essais `pending_cut_waits_for_a_command_of_its_stages` (Metal 4 et Metal 3) ;
- **la coupure de tête qui remplace l'attente de sa propre file** (amendement 5, ligne 18 (a),
  précisé par l'amendement 8, ligne 10) : le lot « a commencé par une coupure » seulement si la
  coupure de tête a été **prise par sa première commande**, donc écrite avant elle ; un lot vide,
  ou dont la première commande n'est pas d'une sorte de `after`, ou dont le seul encodeur a été
  refusé, ne l'a pas : son attente vers sa propre file est gardée et comptée. Coût : aucun (un
  booléen posé à la prise). Essai `empty_batch_with_a_head_cut_keeps_its_wait` ;
- sous Metal 4, une fence ne vaut que dans une file ; entre files, l'événement de la file (§3.11).

Les ressources sont créées sans suivi (§3.2 P-8) : sans ces coupures, deux commandes d'un même
lot qui touchent la même ressource ne sont ordonnées par rien. **Lot** : l'écriture native des
coupures (F16j, P139) va à la **seconde partie de `metal-pont-L1`** ; le premier aperçu en a
besoin (effacer puis copier la même texture dans un lot). **Non vérifié** : l'étage auquel compte
l'écriture des attaches d'une passe de rendu pour une barrière ou une fence qui suit n'est écrit
dans aucune page lue (P139, §13.3) ; la frontière prend d'ici là l'étage le plus large de la
passe. L'essai `clear_then_copy_is_ordered_by_its_cut` le rejoue sur les deux chemins, mais un
essai qui réussit ne prouve pas l'absence d'une course : il ne remplace pas la règle.

**Pas d'état déduit par ressource en production** (T-GPU-9, EX-12 du graphe) : la couche ne
déduit aucune coupure ; elle exécute celles qu'elle reçoit. Elle ne garde que deux choses, pour
les vérifier : la disposition des images qui en changent, et le dernier accès déclaré de chaque
ressource (contrôle des accès déclarés, ci-dessous, DEC-241). **Aucune ressource n'est
suivie par le pilote** : toutes viennent de tas (non suivies sous Metal 3, et Metal 4 ne suit
jamais, §3.2 P-8). L'ordre d'un encodeur à l'autre sur Metal est donc donné par **nos**
coupures (EX-15) ; leur coût et celui du suivi du pilote se comparent par B-GPU-2.

**Une seule exception, pour la sûreté : la chaîne des dispositions d'image, vérifiée dans la
frontière.** Sous Vulkan et Direct3D 12, utiliser une image dans une disposition autre que
celle qu'elle a est un appel invalide de l'API, quelle que soit la façon dont une fonction sûre
y arrive. La frontière garde donc, **par image qui change de disposition** (cibles,
profondeurs, images de stockage, images de la chaîne d'échange ; pas les tampons, ni les
textures qui ne changent jamais), la disposition courante de chaque sous-ressource qu'une
coupure `Layout` nomme. La chaîne elle-même ne suit pas les accès : ni étage, ni dernier
écrivain, ni barrière déduite ; les accès sont l'affaire du contrôle des accès déclarés,
ci-dessous, qui vérifie sans rien déduire. **Où et quand** : chaque bloc encodé rend la liste de ses coupures `Layout` ;
`SubmitTask`, qui soumet dans l'ordre des files, vérifie que chaque `from` est la disposition
courante, puis la remplace par `to`, et refuse le lot sinon (`gpu.layout_mismatch`, avec la
passe et l'image). Une image employée sur une autre file **sans** coupure `Handoff` n'est pas un
appel invalide : la spécification de Vulkan dit qu'une ressource en partage exclusif « peut être
prise par une autre famille de files sans transfert de propriété », et que son contenu devient
alors « poison » (chapitre des ressources, « Resource Sharing Mode », et chapitre de la
synchronisation, « Queue Family Ownership Transfer », lus le 2026-11-27) ; « poison » désigne
des valeurs sans motif défini, produites par des opérations « qui n'entraînent pas
immédiatement un comportement indéfini » (chapitre « Fundamentals »). C'est une valeur fausse
dans la mémoire de la carte, de la classe « ce que fait la carte » du §10, pas une faute de
sûreté : ce cas n'est donc **pas refusé** en production, et le vérificateur strict le signale en
développement. **Coût** : par coupure `Layout` ou `Handoff`, une lecture d'entrée, une comparaison et
une écriture par sous-ressource nommée, en série dans `SubmitTask` ; rien par commande.
**Sous Vulkan avec la disposition unifiée** (`VK_KHR_unified_image_layouts` : la disposition
générale vaut partout sans perte, hors présentation, proposition de Khronos lue par son
résumé, https://docs.vulkan.org/features/latest/features/proposals/VK_KHR_unified_image_layouts.html),
toutes les images restent en disposition générale, sauf l'image présentée : la chaîne se
réduit aux images de la chaîne d'échange. Metal n'a pas de dispositions : rien à vérifier.
Essai `wrong_layout_is_refused_in_production`.

**Le vérificateur strict** (`gpu.validate.tracking`, allumé par défaut dans un hôte de
développement, éteint dans un jeu livré). Il tient, par sous-ressource, la disposition, le
dernier écrivain (étage, accès, file) et les lecteurs ; il rejoue chaque soumission dans
l'ordre des files, en respectant les attentes de compteur, et juge chaque accès **déclaré**
par la passe (le render graph écrit dans l'en-tête de chaque bande la liste des ressources
de la passe et leurs accès) contre les coupures reçues : une disposition fausse, une coupure
manquante, une ressource lue avant d'être produite, une alias encore vivante, une ressource
retirée encore nommée. Il tourne **sur toutes les réalisations**, Metal et le backend de
référence compris : un oubli invisible sur Metal (qui n'a pas de disposition) est refusé sur
Metal. Il juge les bandes **après** l'enregistrement parallèle, à la soumission : la détection
ne s'éteint jamais parce que l'enregistrement est parallèle (contre RDG-F13). **Ce qu'il ne
voit pas** : un shader qui lit par indice une ressource que la passe n'a pas déclarée ; cela,
seule la validation des shaders par le GPU le voit (étage 2 du diagnostic, §3.21).

**Le contrôle des accès déclarés, gardé en production** (DEC-241, question 8 (b)). Une coupure
`Stages` oubliée ou fausse entre deux accès **déclarés** de la même ressource ne mène plus l'API
hors de ses règles, dans le jeu livré compris : la soumission est refusée. **Ce n'est pas de la
logique du moteur** (`07-conventions-rust.md`) : comme la chaîne des dispositions, il ne déduit
aucune barrière et ne connaît pas le graphe ; il vérifie, sur ce qu'on lui donne, qu'un appel
natif respecte une règle de l'API.

- **Ce qu'il reçoit** : `submit` (F18) prend, pour chaque passe de chaque lot, la liste de ses
  **accès déclarés** (rang de la ressource, étages, accès, lecture ou écriture), les coupures
  posées à la frontière de cette passe et les attentes de l'envoi. `t3dd_gpu` remplit cette
  liste à partir de l'en-tête des bandes (`gpu-L3`).
- **Ce qu'il garde, par ressource : un enregistrement d'accès.**
  - **Le dernier écrivain** : sa file logique, la valeur soumise de son lot, ses étages et ses
    accès.
  - **Les lectrices depuis lui, file par file** : pour chaque file logique, les étages lus et la
    valeur soumise de la dernière lecture, plus un masque des files qui ont lu.
  - **La taille** : 32 octets pour l'écrivain, et 16 octets par file logique. Il y a quatre files
    logiques par construction (`QueueRole`, §3.9), donc 96 octets par enregistrement. Ce sont des
    nombres de forme (table des constantes, §9), pas des réglages.
  - **Où il vit** : dans une table de la crate-frontière réservée à l'ouverture, jamais
    agrandie. Sa capacité suit le réglage `gpu.validate.access_memory_permille` : le budget
    mémoire lu × ce millième ÷ la taille d'un enregistrement, sans dépasser le nombre de
    ressources que l'appareil peut tenir (`gpu.objects.*`).
  - **Ce qui reçoit un enregistrement** : seuls les tampons et les textures en ont un, pris à
    leur création. Une table pleine refuse la création par son nom (`gpu.access_records_full`,
    avec la capacité et le réglage qui la fixe). L'enregistrement est rendu avec la ressource,
    après le compteur (§3.12).
  - **Remise à zéro** : il repart à « aucun accès » à chaque acquisition d'une image de la
    chaîne d'échange, puisque l'attente du sémaphore d'acquisition fait alors l'ordre.
  - **Granularité** : il est tenu par ressource entière, pas par sous-ressource. C'est
    conservateur : il peut demander une coupure qu'un suivi par mip jugerait inutile, jamais
    l'inverse.
- **La règle exacte, par accès déclaré A de la passe p, sur la file q.**
  - **Lecture après écriture.**
    - Écrivain sur la même file q : la coupure à la frontière de p doit couvrir ses étages
      (écrivain ⊆ `before`, A ⊆ `after`) et ses accès (écriture ⊆ `before_access`,
      A ⊆ `after_access`).
    - Écrivain sur une autre file : l'envoi doit attendre cette file à une valeur au moins égale
      à celle de l'écrivain.
  - **Écriture après des lectures.** Pour chaque file r du masque des lectrices :
    - si r = q, la coupure doit couvrir les étages lus (étages lus ⊆ `before`, A ⊆ `after` :
      l'ordre suffit, sans masque d'accès) ;
    - sinon, l'envoi doit attendre r à une valeur au moins égale à sa dernière lecture.
  - **Écriture après écriture, sans lectrice depuis.** C'est la règle de la lecture après
    écriture, masques d'accès compris.
  - **Deux lectures** : rien n'est exigé, d'une même file ou de deux.
  - **Puis on écrit l'enregistrement.**
    - Après une lecture : la ligne de la file q prend les étages ajoutés et la valeur du lot, et
      le masque prend q.
    - Après une écriture : l'écrivain devient A, et les lectrices sont vidées.
- **Quelle coupure compte : celle de la passe qui accède.** Le design exige que la coupure soit
  posée **à la frontière de la passe qui lit ou écrit**, du côté de celle qui attend, et le
  §13.6 le demande à `render-graph.md`. C'est aussi la place qui laisse le plus de travail se
  recouvrir. Le contrôle ne compare donc qu'aux coupures de la frontière de p : rien à retenir
  entre deux passes, et rien de plus par image. **Écartée, par écrit** : se souvenir de toutes
  les coupures vues depuis le dernier accès de chaque ressource. Il faudrait, à chaque coupure,
  mettre à jour tous les enregistrements qu'elle couvre, ou garder un journal des coupures par
  file et le relire à chaque accès : un coût par coupure et par ressource vivante, pour rien de
  plus.
- **Les ressources qui partagent une même mémoire (les alias) ne sont pas tenues en
  production.** Deux ressources placées sur la même plage d'un tas ont chacune leur
  enregistrement. Une écriture de l'une après un accès de l'autre, **sans coupure `Alias`**,
  n'est pas vue (P168). Une coupure `Alias` donnée, elle, est vérifiée (P60), et le vérificateur
  strict voit l'oubli en développement. La fermer demanderait de chercher, à chaque accès d'une
  ressource placée, les autres ressources de sa plage. **Le coût de cette recherche se mesure,
  puis se décide** (le mainteneur, DEC-253 ; retouches de l'amendement 7) : le lot qui écrit le
  contrôle (`metal-pont-L2`, et ses pendants `vulkan-pont-L2`, `d3d12-pont-L2`) écrit aussi la
  recherche, derrière le réglage `gpu.validate.aliases` (§9, défaut `false` d'ici la décision),
  et la mesure par `bench/gpu-alias-controle` (§12), dans le jeu livré, avec contre sans. Si
  l'écart par image est dans le bruit de mesure (la règle des bancs du dépôt), un amendement
  ferme la limite : P168 passe à `contrôle`, le défaut à `true`. Sinon la limite reste, dite telle
  quelle avec les quatre autres de la classe « ce que fait la carte », et le chiffre est publié
  au rapport.
- **Ce que l'encodage vérifie en plus.** Chaque ressource que nomme directement une commande
  (cible, tampon de sommets, d'indices ou d'arguments, source ou destination d'une copie) doit
  être déclarée par sa passe, avec un accès compatible. C'est un test de bit dans l'ensemble des
  ressources déclarées de la passe, posé à son ouverture. Sinon la commande est sautée et dite
  (`gpu.access_undeclared`).
- **Son refus** : `gpu.cut_missing { pass, resource, last, declared }`. Le lot est refusé avant
  tout appel natif, comme pour `gpu.layout_mismatch`.
- **Ce qu'il ne voit pas**, limite connue du mainteneur à la validation :
  - un accès **non déclaré** (un shader qui lit ou écrit par indice une ressource que la passe
    n'a pas déclarée), qui reste dans la classe « ce que fait la carte » (§10), avec P16, P47,
    P50 et P144 ;
  - l'alias sans coupure, ci-dessus (P168).

  Le vérificateur strict et la validation des shaders les cherchent en développement.
- **Rien n'est alloué, aucun verrou** : `SubmitTask` est le seul écrivain de la table (nœud
  exclusif ; hors d'une image, le jeton de soumission, §3.11). Le contrôle tourne dans le même
  passage que la chaîne des dispositions sous Vulkan et Direct3D 12 ; sous Metal, qui n'a pas de
  dispositions, il tourne seul.
- **Coût par image.**
  - Par accès déclaré et par passe : une lecture d'enregistrement, au plus quatre comparaisons de
    masques, au plus une comparaison de valeur par file lectrice, et une écriture.
  - Par ressource nommée par une commande : un test de bit.
  - C'est un compte d'opérations, **non mesuré** : de l'ordre de quelques milliers d'opérations
    pour cinquante passes de dix ressources. `bench/gpu-soumission` le chiffre, contrôle allumé
    et éteint.
  - Mémoire : 96 octets par ressource, dans la borne du réglage.
- **Est-ce un réglage ?** Oui, `gpu.validate.declared_accesses` (§9), parce que rien n'est en dur
  (règle n°4). Mais son défaut est `true` partout, et l'éteindre n'est **pas un défaut** : c'est
  une exception à la règle « aucune fonction sûre ne mène à un comportement indéfini », que le
  projet choisit en connaissance de cause.
  - Seul l'auteur peut l'écrire, jamais le joueur.
  - Éteint, il est dit au démarrage (`gpu.validate.declared_accesses_off`) et par `gpu.status`.
    La barrière manquante redevient alors la limite d'avant DEC-241, et la table des
    enregistrements n'est pas réservée.
- **Les lots.**
  - **`metal-pont-L1` n'en écrit rien** : ni table, ni entrée de `submit`, ni essai. Son `submit`
    ne prend que les lots et les attentes.
  - **`metal-pont-L2`** (et `vulkan-pont-L2`, `d3d12-pont-L2`) écrit le contrôle entier dans la
    frontière : la table des enregistrements, l'entrée des accès déclarés ajoutée à `submit`, la
    règle, les refus, et les essais `missing_cut_is_refused_in_production`,
    `cross_queue_access_without_wait_is_refused`, `write_after_reads_on_two_queues_waits_both`,
    `declared_access_check_allocates_nothing` et `access_records_full_is_named`. Ces essais
    tournent sur des listes d'accès écrites à la main, sans bande.
  - **`gpu-L3`** remplit l'entrée depuis l'en-tête des bandes, et porte le test de bit de
    l'encodage (`undeclared_direct_access_is_skipped`).
  - **`gpu-L5`** : le vérificateur ne juge plus que ce que ce contrôle ne voit pas.

**Ce qui vient du moteur étudié, et ce qui est ajouté.** La forme du vérificateur (rejeu des
opérations dans l'ordre des files, état par sous-ressource, erreurs dédoublonnées par
empreinte) est celle de la couche de validation du moteur étudié (`rhi.md` §6, « Couche de
validation ») : la technique est connue et juste, elle est reprise en le disant. Ce design y
ajoute ce que cette couche n'a pas : elle tourne **sur chaque réalisation, Metal compris**, et
non en décorateur d'un backend ; elle juge le **modèle le plus exigeant** (dispositions
comprises) même là où l'API n'en a pas ; elle lit les accès **déclarés par l'en-tête de la
bande**, ce qui la garde allumée avec l'enregistrement parallèle ; elle ne rejoue rien par
appel de contexte, mais une fois par soumission, sur des bandes déjà écrites.

### 3.10 Bandes de commandes : enregistrer, encoder, garder (EX-2, Q-1, Q-2, RHI-F1, RHI-F3, RHI-F7)

**Le format.** Une bande est une suite de **morceaux** de `gpu.tape.chunk_bytes` octets (règle
sur le cache de second niveau lu, §9), pris dans un réservoir de l'appareil (`BoundedQueue` de
morceaux libres, sans verrou, rempli à l'ouverture). Une commande est un mot d'en-tête (code
d'opération et longueur), puis des mots : poignées (rang et génération), décalages, nombres,
coupures, données poussées. Aucun pointeur, aucun objet natif, aucun destructeur ; une bande
se jette en rendant ses morceaux. Le dernier mot d'un morceau enchaîne le suivant. La bande
compte ses mots en s'écrivant : à sa fermeture, son coût d'encodage est connu sans estimation.

**Réservoir vide.** Quand un enregistreur ne trouve plus de morceau
libre, la bande passe à l'état **refusé** : les commandes suivantes ne s'écrivent plus (les
méthodes d'enregistrement restent sans `Result`, pour que le chemin chaud ne paie pas un test
par appel côté appelant), elles sont comptées, et `finish` rend
`Err(GpuError::TapeFull { dropped, chunks })` au lieu d'une bande : **une passe n'est jamais
soumise à moitié**. L'erreur `gpu.tape_full` dit le nombre de commandes perdues et le réglage
qui fixe le réservoir (`gpu.tape.chunks`) ; le render graph saute la passe et le dit ; le
réservoir n'est jamais agrandi pendant une image (il l'est au point de service suivant, compté,
hors de la fenêtre de C-2, comme l'anneau d'envoi). Essai `tape_pool_exhausted_refuses_the_pass`.

**Enregistrer.** Un `PassRecorder` (de rendu, de calcul ou de copie) appartient à une tâche ;
il ne touche que sa bande et ses morceaux de l'anneau d'envoi. Aucune liste n'est « immédiate
», aucune n'est « non parallélisable » : rien de ce qu'on enregistre ne modifie un état
partagé (les descripteurs s'écrivent hors des bandes, §3.7 ; les ressources se créent hors
des bandes). Contrôles faits à l'enregistrement, toujours actifs : un nombre d'arguments dans
ses bornes, des données poussées qui tiennent dans le bloc ; ce sont quelques comparaisons
d'entiers par commande, dont le coût entre dans le chiffre de `bench/gpu-enregistrement`.

**Encoder en commandes natives, par blocs équilibrés.** À la soumission, le nœud parallèle
`NativeEncodeTask` (un `FrameTask` de l'ordonnanceur, sur les workers de frame) encode les
bandes de l'image. Le partage en blocs est fait pour nos bandes :

1. chaque bande fermée connaît son **nombre de mots**, coût réel de son encodage (coupures et
   données poussées comprises) ; une bande dont l'encodage est gardé (ci-dessous) compte pour
   zéro et n'entre dans aucun bloc ;
2. la **cible d'un bloc** est la somme des mots de l'image divisée par le nombre de workers de
   frame **réellement appliqué** à cet instant (`Scheduler::worker_counts()`, `ordonnanceur.md`
   §4 ; jamais le réglage `task.frame_workers`, qui peut valoir 0 et différer du nombre
   appliqué), compté au moins 1, sans descendre sous `gpu.encode.min_block_words` ;
3. les bandes sont prises **dans l'ordre de soumission** et ajoutées au bloc courant tant qu'il
   reste sous la cible ; une bande n'est jamais coupée (une passe longue est déjà découpée en
   plusieurs bandes par le render graph, et se recoud par la suspension et la reprise
   ci-dessous) ;
4. un bloc donne **un command buffer natif** : regrouper des bandes voisines retire aussi des
   ouvertures, fermetures et entrées de soumission.

Ce partage fait mieux qu'un regroupement à nombre fixe de commandes par tâche : il suit le
nombre de workers réellement appliqué (un seul worker : un seul bloc, en série, sans fil de
plus ; cent workers : cent blocs si le travail les remplit), il compte ce que coûte une bande
et non un nombre de commandes de tailles inégales, il garde l'ordre des files sans
réordonner, et il ne repaie rien pour une bande gardée. Le plancher
`gpu.encode.min_block_words` n'a **aucun nombre écrit** : son défaut est zéro (aucun plancher)
tant que `bench/gpu-enregistrement` n'a pas mesuré, par API, le coût fixe d'un command buffer
natif contre le coût d'un mot ; le banc en tire alors la valeur (le nombre de mots dont
l'encodage coûte autant qu'un command buffer), qui devient le défaut avec son origine.

Dans un bloc, l'encodage est une boucle sur les mots. Chaque poignée se **résout** par la table
des poignées de `t3dd_gpu` (`HandleTable`, un type concret : une lecture et une comparaison de
génération, en ligne, **sans appel virtuel**) ; une poignée périmée ou en retrait saute la
commande, la compte et le dit (`gpu.stale_handle`, `gpu.use_after_destroy`), jamais un accès
invalide. Le seul appel virtuel est celui de la réalisation, **un par bloc**. Chaque worker a
ses réservoirs natifs par image en vol (Vulkan : réserve de command buffers ; Direct3D 12 :
allocateur de listes ; Metal 4 : allocateur de commandes) dans un `WorkerLocal` de
l'ordonnanceur : aucun verrou.

**La règle des réserves natives, une seule pour tous les lots.** Une réserve (réserve de
command buffers, allocateur de listes, allocateur de commandes de Metal 4) **n'est remise à
zéro que si aucun lot pris chez elle n'est ouvert, gardé ou en vol**. La frontière tient, pour
chaque réserve, un **compte de lots vivants** (un ajout atomique à l'ouverture d'un lot, un
retrait quand le lot est jeté, ou quand sa soumission est finie sur le GPU) et, par file native,
la plus haute valeur soumise par ses lots. La remise à zéro, tentée par la frontière au moment
où l'on reprend la réserve, exige un compte nul et ces valeurs atteintes ; sinon la réserve
n'est pas touchée, et une réserve du **réservoir de secours** (`gpu.pools.spare`, comptée,
sans attente) la remplace pour l'image, prise au début de l'image (ci-dessous). Trois sortes de réserves, trois types de la frontière : `FramePool`
(celles des workers, par image en vol), `BackgroundPool` (un lot de chargement ou de fond,
soumis hors d'une image et souvent sur une autre file, prend toujours une réserve de fond, à
lui seul, prise au réservoir `gpu.pools.background` et rendue quand sa soumission est finie sur
le GPU) et `KeptPool` (§ « Garder » ci-dessous). Un lot gardé **ne naît que dans une
`KeptPool`** : `encode_kept(tape, pool: KeptPool) -> KeptBatch` est la seule façon d'en faire
un, et un lot ordinaire ne se convertit pas. **Tenu par** : les types (aucune fonction ne fait
d'un `NativeBatch` un `KeptBatch`) et le compte de chaque réserve. **Coût** : par lot, un ajout
et un retrait atomiques sur un compteur de sa réserve (celui du worker, sans contention), une
écriture de valeur à la soumission ; rien par commande. Essais
`background_batch_survives_frame_pool_reset`, `busy_pool_is_never_reset`,
`kept_batch_survives_worker_pool_resets`. Une passe de rendu découpée sur plusieurs bandes de blocs
différents se recoud par la **suspension et la reprise** d'une passe d'un command buffer au
suivant (Metal 4, A2 ; Vulkan, rendu dynamique suspendu et repris ; Direct3D 12, passes
suspendues et reprises dans un même envoi, M6) ; sous Metal 3, par l'encodeur parallèle natif.

Sous Metal 3, l'encodeur parallèle natif est ouvert et fermé par la frontière seule, chaque
sous-encodeur fini avant lui (P141 de l'annexe du §10).

**Un lot connaît sa réserve, et une réserve n'est jamais lâchée sous la carte** (amendement 2,
lignes 1, 2 et 10) :
- **un lot porte l'identité de sa réserve** (appareil, genre, rang) jusqu'à son retour : la
  frontière refuse de le rendre à une autre réserve (`gpu.pool_mismatch`), et la plus haute
  valeur soumise de la réserve se note **à la soumission** de chacun de ses lots, jamais à son
  retour. Une réserve ne se remet donc à zéro qu'une fois atteinte la dernière valeur de **ses**
  lots (P38). Essai `batch_returned_to_another_pool_is_refused` : deux réserves sur la même file,
  le lot de l'une rendu à l'autre, refusé ; la seconde ne se remet pas à zéro sous son lot ouvert ;
- **un lot ou une réserve lâchés pendant que la carte travaille** (code appelant fautif, ou arrêt) :
  rien n'attend, puisque cela peut arriver sur un worker de frame, et rien ne s'alloue. Leurs
  objets natifs reviennent à la place que leur origine leur réserve depuis leur prise (un lot à
  sa réserve, une réserve à son réservoir) ; la réserve ne se remet à zéro, et le réservoir ne la
  redonne, qu'une fois sa valeur atteinte (P38), et la destruction de l'appareil les rend avec
  le reste. Apple le demande pour Metal 4 : un command buffer se rend « pendant l'encodage ou
  après que le GPU a fini de l'exécuter » (*Understanding the Metal 4 core API*, lu le
  2026-11-27), et un allocateur ne se remet à zéro que si « tous les command buffers dont la
  mémoire vient de lui sont finis » (fiche `MTL4CommandAllocator.reset()`, lue). Ce chemin est
  celui d'une faute : il est compté, le compte publié par `gpu.status`, et dit
  (`gpu.pool_dropped_in_flight`). **Cette garde reste, même là où la machine de mesure ne la
  montre pas utile** (amendement 2, ligne 22) : sous Metal 4, Apple n'autorise le rendu d'un
  command buffer que pendant l'encodage ou une fois fini, et ne dit rien d'un allocateur rendu en
  vol ; sous Metal 3, la fiche `MTLCommandBuffer` (lue le 2026-11-27) ne dit pas que la file
  retient un command buffer validé. Qu'une machine retienne ces objets elle-même n'est pas un
  contrat (non vérifié, §13.3) ; la garde ne coûte rien sur le chemin d'une image (elle ne joue
  que sur un lot ou une réserve lâchés en vol) ;
- **un tas lâché par son créateur pendant que la carte lit une ressource placée dans ce tas**
  (P182) : le créateur (`HeapCreator`) ne rend jamais le tas à sa mort ; le tas revient au point
  de service, comme à son retrait, et n'est rendu qu'en deux temps, une fois ses dépendants nuls
  (chaque ressource placée le retient, §3.12 point 5) et l'époque notée atteinte, après sa sortie
  de l'ensemble de résidence (P82). Qu'une ressource placée retienne elle-même son tas sous
  Metal n'est écrit dans aucune page lue : rien n'en dépend. Coût : nul sur le chemin d'une
  image (le tas passe de main en main, P172). Essai `heap_creator_dropped_in_flight_keeps_its_heap` ;
- **le point de service lâché pendant que la carte travaille** (P183) : il possède l'ensemble de
  résidence, attaché aux files. À sa mort, l'ensemble et ses listes reviennent à l'appareil, qui
  en redonne la garde au prochain point de service demandé, et ne le rend qu'à la destruction de
  l'appareil (F3, après l'attente unique). Que les files retiennent un ensemble attaché n'est
  écrit dans aucune page lue (non vérifié) : rien n'en dépend. Coût : nul sur le chemin d'une
  image. Essai `service_point_dropped_in_flight_keeps_the_set`. **Amendement 5, ligne 3** : le
  point de service se prend par `take_service_point()` ; **une seule règle à sa mort** : tout ce
  qu'il tient revient à l'appareil par une `ArrayQueue` d'une place, l'ensemble, ses listes, la
  réception du retour des tas avec les tas encore dans le canal, et les tas en cours de rendu en
  deux temps ; le point de service suivant les reprend et finit leur rendu ; à F3, tout est vidé,
  puis rendu après l'attente unique, ou gardé et compté (amendement 5, ligne 2 ; P182, P183) ;
- **la destruction de l'appareil** (F3, P4), hors image (arrêt du module), dans cet ordre :
  (1) le veilleur cesse d'armer des notifications ; (2) **une seule** attente, au plus
  `gpu.device.close_wait_ms`, que chaque file atteigne sa dernière valeur soumise (elle couvre
  aussi les valeurs armées, qui n'en dépassent aucune) ; (3) atteinte : tout est rendu, lots et
  réserves revenus en vol compris, bloc et écouteur du veilleur en dernier. Délai dépassé (carte
  bloquée) : les objets natifs, bloc et écouteur compris, sont **gardés jusqu'à la fin du
  processus**, jamais rendus sous la carte ; leur nombre est dit par `gpu.device.closed`.
  **L'arrêt du module est donc retenu une fois, au plus `gpu.device.close_wait_ms`** (2 s par
  défaut). **Après une perte de l'appareil**, la frontière n'attend pas (les valeurs peuvent ne
  jamais venir, et ce que la carte fait encore n'est pas vérifié, P4) : les objets de l'appareil
  perdu sont gardés jusqu'à la fin du processus ; avec `gpu.lost.policy = reopen`, cela fait au
  plus les objets de `gpu.lost.max_reopens` + 1 appareils, dits par `gpu.device.closed`. Essai
  `device_dropped_with_work_in_flight_frees_nothing_early`. **Une surface encore vivante**
  (amendement 5, ligne 6 ; demandé par `presentation.md`, dont l'arrêt n'attend plus la fin de ses
  surfaces) : F3 **n'attend pas** la surface. Le cœur natif de l'appareil (l'appareil, ses files,
  et ce qu'une surface emploie à sa fin) est possédé ensemble par l'appareil et ses surfaces
  vivantes (une possession partagée, comptée) ; F3 fait son attente unique, refuse toute soumission
  ensuite, rend ce que rien ne tient, et la fin de la dernière surface rend le cœur **sans rien
  attendre** (la carte a fini, ou les objets sont gardés). **Comment finit une surface après F3**
  (il n'y a plus ni point de service ni file de retrait) : si l'attente unique de F3 a été
  atteinte, la fin de la surface retire et rend directement, sans attente, ce que la file de
  retrait aurait rendu (l'ensemble de résidence de la couche hors des files sous Metal 4, la chaîne
  et ses images, ses sémaphores sous Vulkan, sa chaîne d'échange sous Direct3D 12), puisque la
  carte a fini tout ce qui a été soumis ; si le délai de F3 a été dépassé, ou après une perte,
  tout est gardé jusqu'à la fin du processus et compté. Sous Vulkan, le cœur partagé comprend
  aussi **l'instance et le chargeur** : la surface native est une enfant de l'instance, et ne se
  détruit qu'avant elle (règle de `vkDestroyInstance` non relue mot à mot ici, lot
  `vulkan-pont-L1`). Rien ne bloque, rien n'est perdu ;
  coût : un incrément et un décrément atomiques par surface, rien par image ; après une perte,
  inchangé. Écartée : étendre l'attente de F3 à la dernière surface, qui retiendrait l'arrêt jusqu'à
  `gpu.device.close_wait_ms` à chaque fermeture, pendant que la surface attend le fil principal.
  P194 ; essai `surface_outlives_its_device_without_waiting` ;
- **les réservoirs restent dans la frontière.** `FramePool`, `BackgroundPool`, `KeptPool`, le
  réservoir de secours, l'emprunt au réservoir de fond et la croissance au point de service
  (P114 à P116, P152) sont écrits par la frontière, comme le dit F15. Les déplacer dans la
  réalisation obligerait la frontière à rendre public le compte et les valeurs de chaque
  réserve, une surface de plus, pour aucun gain : la prise d'une réserve coûte la même
  comparaison des deux côtés. Lots : `FramePool`, `BackgroundPool`, secours et emprunt dans la
  seconde partie de `metal-pont-L1` ; `KeptPool` et `encode_kept` avec `metal-pont-L2`.
  **Rendre un lot à sa réserve** (amendement 2, ligne 2) : deux fonctions de F15, un seul code de
  refus, `gpu.pool_mismatch` (le seul nom ; le code ne garde pas d'autre nom). `recycle` rend un
  lot soumis : ses pièces reviennent à sa réserve, qui ne les rouvre qu'une fois la valeur de ce
  lot atteinte. `discard` rend un lot encodé qu'on ne soumet pas (la passe annulée du §3.11) : il
  ferme l'encodeur ouvert et le command buffer, suit la chaîne de ses cases de lecture (lien lu
  avant `Writing → Free`, §3.13), ferme son jeton d'époque et rend ses pièces, sans attente ni
  allocation ; rien n'a été soumis, la carte n'en a rien. Essais
  `batch_returned_to_another_pool_is_refused` (les deux fonctions),
  `discarded_batch_frees_its_readback_slots`. `gpu.pool_busy` reste le refus de la frontière quand on lui tend une réserve encore occupée
  (une faute de l'appelant, que `reserve_frame_pools` n'a pas) ; `gpu.pool_exhausted` dit qu'il
  n'y a plus rien de libre.

**Les réserves d'une image se prennent au début de l'image, avant tout enregistrement et toute
acquisition d'une image de surface.** La règle ci-dessus s'applique une fois par image, par
`reserve_frame_pools` (F15), que le nœud qui ouvre la part GPU de l'image appelle en premier
(posé par le render graph au début de son graphe, §13.6). Pour chaque worker de frame appliqué
à cet instant (le nombre de blocs de l'image est ce nombre-là, point 2 ci-dessus), la frontière
lit le compte de lots vivants de sa réserve d'image et les valeurs soumises par ses lots, sans
la toucher : une lecture atomique et une comparaison par worker (compte d'opérations, non
mesuré ; `bench/gpu-enregistrement` le chiffre). Entre cette lecture et
l'ouverture du lot, rien ne peut occuper la réserve : seul ce worker y ouvre des lots, et une
valeur atteinte ne recule pas. Une réserve occupée est remplacée, pour cette image, dans cet
ordre, de l'issue la moins chère pour le joueur à la plus chère :

1. par une réserve du **réservoir de secours** (`gpu.pools.spare`) ;
2. à défaut, par une réserve libre du **réservoir de fond** (`gpu.pools.background`) créée pour
   la même famille de files que la file du lot. Vulkan : un command buffer « doit avoir été
   alloué d'une réserve créée pour la même famille de files » que la file qui le reçoit
   (VUID-vkQueueSubmit2-commandBuffer-03878, fiche lue le 2026-11-27) ; Direct3D 12 : un
   allocateur et sa liste ont le genre de la file (règle non relue aujourd'hui, lot
   `d3d12-L1`) ; Metal 4 : qu'un allocateur de commandes ne soit lié à aucune file n'est pas
   vérifié (lot `metal-L1`), et d'ici là la même règle de famille s'y applique. **Sous Metal, la
   famille d'une réserve est le rang de sa file native** (Metal 3 : un command buffer naît de sa
   file ; Metal 4 : la règle la plus stricte, tant que ce n'est pas vérifié ; amendement 5,
   ligne 3). Chaque réserve
   porte la famille et le genre pour lesquels elle a été créée : une comparaison (P152). La
   règle des réserves n'en change pas : la réserve empruntée compte ses lots comme les autres,
   n'est remise à zéro qu'à compte nul et valeurs atteintes, et revient à son réservoir
   d'origine au point de service où c'est le cas. L'emprunt se fait **sans attente ni
   allocation** (une prise atomique sur la file sans verrou du réservoir). **Cette file**
   (amendement 5, ligne 3) : une `ArrayQueue` de `crossbeam-queue` 0.3.14 (la clé du workspace que
   `t3dd_collections` prend déjà), réservée à sa création à **la borne de croissance du
   réservoir** (sa taille de départ fois `gpu.pools.max_growth_factor`, une allocation, hors image ;
   ce réglage prend donc effet au rechargement du module, §9), pour qu'une croissance au point de
   service n'ait jamais à changer de file, `Sync` pour des éléments `Send`
   seulement (son source, `src/array_queue.rs`, lu le 2026-11-28 : `unsafe impl<T: Send> Sync`),
   ce qu'est une réserve (P173, P174) : plusieurs fils prennent (le nœud qui réserve les réserves
   d'une image, les workers de fond), et une réserve n'est jamais partagée, elle passe de main en
   main. Une prise ou un rendu : une comparaison-échange sur la tête ou la queue (`SeqCst`), une
   lecture `Acquire` et une écriture `Release` du tampon de la case, d'après ce source ; sous
   concurrence, la boucle recommence tant qu'une autre prise est en cours, sans borne écrite, et
   cède le cœur par `std::thread::yield_now` (`Backoff::snooze`, `crossbeam-utils` 0.8.23,
   `src/backoff.rs`, lu) : court, sans verrou ni sommeil ; aucune allocation. Les voies sans dépendance de plus sont écartées : `std::sync::mpsc` n'a
   qu'un receveur ; `arc-swap` veut des éléments `Sync` ; une case de la table des objets qui
   tiendrait une réserve demanderait un verrou par case ou une `UnsafeCell` (écartée par
   l'amendement 1, ligne 25). **Un fil qui meurt avec des réserves en main** : elles sont lâchées
   en déroulant sa pile, donc reviennent à leur réservoir comme une réserve lâchée en vol
   (amendement 2, ligne 1), la file ayant toujours la place de toutes les siennes ; un arrêt du
   processus sans déroulement n'a plus rien à rendre. **La réservation des réserves d'une
   image** se fait par `reserve_frame_pools(&self, pools: &mut [FramePool]) -> Result<(),
   PoolExhausted>` : l'appelant tient un tableau réservé, une case par worker de frame appliqué,
   chaque case tenant la `FramePool` de son worker ; pour chaque réserve occupée, la frontière
   l'échange contre une réserve libre du secours, puis du fond, et la réserve occupée part dans la
   file d'attente de retour de l'appareil (une `ArrayQueue` dont la capacité est la somme des bornes
   des réservoirs de secours et de fond), d'où elle revient à
   son réservoir au point de service où son compte est nul et ses valeurs atteintes ; sans
   allocation. Une prise qui échoue en chemin défait les échanges déjà faits, dans l'ordre inverse,
   puis rend `gpu.pool_exhausted` : le tableau est rendu tel qu'il était. Le sens inverse est
   écarté, par écrit : un lot de fond ne prend **jamais** une réserve de secours, parce qu'il peut
   attendre un point de service sans que le joueur le voie, et l'image non. L'emprunt ne sert
   que là où des lots de fond tournent sur la famille de la file de l'image (file de fond
   repliée sur la file principale, calcul asynchrone sur la famille de la file de fond) ; ailleurs
   il ne trouve rien, et c'est dit par le compte du refus ;
3. **à défaut, l'image est sautée** : c'est le seul cas, quand tout ce qui pouvait la servir est
   vide. `reserve_frame_pools` rend le refus nommé `gpu.pool_exhausted { reservoir: spare, size }`,
   qui nomme les réglages qui fixent les deux réservoirs. L'unité sautée est **l'image**, pas la
   passe : une passe retirée d'un graphe fixé laisserait les suivantes sans leurs entrées et la
   chaîne des dispositions fausse (§3.9). La décision tombe **avant l'enregistrement et avant
   toute acquisition**, sur les trois chemins de présentation (`compose`, `copy` et `direct`,
   §3.20) : rien n'est enregistré ni soumis, et **aucune image de la chaîne n'est prise**. **Ce que
   voit le joueur** : l'image précédente reste à l'écran une période de plus, comme une image en
   retard, sur les trois chemins, puisque l'écran garde la dernière image présentée. Le travail
   du processeur de cette image (enregistrement, encodage) n'est pas fait du tout, donc pas
   perdu.

- **réservoir de fond vide**, pour un lot de chargement ou de fond (worker de service, hors de
  l'image) : même refus, `reservoir: background`. Le travail de fond n'est pas lancé : il reste
  dans sa file et repart au point de service suivant, après la croissance. **Ce que voit le
  joueur** : rien dans l'image ; le chargement ou le travail de fond finit un peu plus tard ;
- **dans les deux cas** (image sautée, lot de fond refusé) : le compte de refus du réservoir monte (publié par `gpu.status`), et
  l'événement de journal `gpu.pool_exhausted` part une fois par point de service où il y a eu
  des refus, avec leur nombre. Au **point de service suivant**, hors de l'image, la frontière
  agrandit le réservoir d'autant de réserves qu'il y a eu de refus depuis le dernier point (au
  moins une), sans dépasser `gpu.pools.max_growth_factor` fois sa taille de départ ; chaque
  croissance est comptée et dite (`gpu.pools.grown`). À la borne, le réservoir ne grandit plus
  et le refus reste dit : le manque ne vient plus d'un pic mais d'une carte qui n'avance plus,
  que le délai de garde voit (`gpu.watch.hang_ms`). Une réserve de secours revient au
  réservoir au point de service où son compte est nul et ses valeurs atteintes.

**Pourquoi cela n'arrive pas en régime établi.** La réserve d'un worker pour l'image i est
reprise à l'image i + `gpu.images_in_flight_capacity`, et la borne des images en vol (au plus
`gpu.images_in_flight_capacity` − 1 images en vol, plus celle qui s'enregistre, §9) ne laisse
commencer cette image qu'une fois les valeurs de l'image i atteintes : la réserve est alors
libre, et le secours ne sert pas. Il ne sert que dans un cas de bord : un lot jeté ou une
soumission finie dont la frontière n'a pas encore vu le décompte quand le worker reprend sa
réserve. Le réservoir de secours en tient une par worker de frame, soit une image entière de
cas de bord : il faut deux images de suite pour le vider, et un réservoir de fond sans réserve
libre de la même famille, pour sauter une image. Le réservoir de fond en tient une par
worker de service et par image en vol, soit autant de lots de fond en vol que la file de fond
peut en porter pendant que les images avancent. Les deux tailles sont des règles sur des faits
lus (nombre de workers appliqué, capacité d'images en vol), pas des nombres. **Essais**
`empty_spare_reservoir_skips_one_image_and_grows`, `empty_background_reservoir_defers_the_job_and_grows`,
`steady_state_never_takes_a_spare`, `spare_empty_borrows_a_background_pool_of_the_same_family`,
`background_lot_never_takes_a_spare`.

**Garder** (D16, EX-9). Une bande fermée peut être **gardée** : le render graph la reprend
telle quelle pour une passe inchangée. Une bande qui écrit une case de lecture ne se garde pas
(`gpu.kept_tape_writes_readback`, §3.13). Ses données poussées sont alors copiées une fois dans
une plage durable (`RangeBuffer`), pour ne plus dépendre de l'anneau d'envoi d'une image. La
réalisation garde aussi son **encodage natif** :

- **Vulkan et Direct3D 12** : le command buffer (ou la liste) déjà enregistré se soumet de
  nouveau (Vulkan : sans le drapeau d'usage unique ; Direct3D 12 : liste fermée réexécutée),
  un par image en vol. **Une forme gardée a sa propre réserve** : sa réserve de command buffers
  (Vulkan) ou son allocateur de liste (Direct3D 12), jamais celle du worker, que l'on remet à
  zéro à chaque image (remettre à zéro une réserve remet tous ses command buffers à l'état
  initial, `vkResetCommandPool` ; remettre à zéro un allocateur dont une liste est encore en
  vol est « un comportement indéfini », fiche `ID3D12CommandAllocator::Reset`, lues le
  2026-11-27). Ces réserves (`KeptPool`) viennent d'un **réservoir réservé à l'ouverture**
  (`gpu.kept.pools` réserves, prises par une opération atomique sur une file sans verrou quand
  une bande devient gardée, rendues au réservoir par le rendu en deux temps de la forme gardée,
  après la fin du GPU, et remises à zéro seulement là) ; la forme gardée nomme sa réserve, qui
  est donc retenue par le compteur de dépendants tant qu'elle vit. Réservoir vide : la bande
  n'a pas de forme native gardée et se réencode à chaque image, ce qui est compté
  (`gpu.kept.pools_empty`). Mémoire : une réserve et la mémoire de commandes de sa liste par
  copie gardée et par image en vol, prises au pilote à l'ouverture (taille non mesurée) ; rien
  sur le chemin d'une image, sinon la prise atomique. Essai
  `kept_batch_survives_worker_pool_resets` ;
- **Metal 4 et Metal 3** : un command buffer Metal est à usage unique, mais un **tampon de
  commandes indirectes se réexécute** d'une soumission à l'autre (A8). Une bande gardée dont
  les commandes tiennent dans un tel tampon (poser un pipeline et des tampons, dessiner ;
  l'état qu'il ne porte pas vient de l'encodeur, A8) est encodée **une fois** par le processeur
  dans un tampon indirect à elle, créé et encodé sur une tâche de fond (d'ici là, elle est
  réencodée à chaque image) ; chaque image n'encode plus que l'ouverture de la passe, ses
  coupures et **une** exécution de ce tampon, précédée de la vérification de ses objets dans
  le jeton du lot de l'image (ci-dessous). Une bande qui contient ce qu'un tampon indirect
  ne porte pas (copies, coupures au milieu, phases de tuile) est réencodée à chaque image
  (c'est une boucle sur des mots). La frontière crée le tampon indirect pour les genres de
  commandes et le nombre de liaisons de la bande qu'elle y encode (P142). Les pipelines de rendu sont créés avec la permission d'un
  tampon indirect, que le niveau 1 demande déjà (§3.15). Réglage `gpu.metal.kept_tape_icb`
  (`auto`, `off`) ; `auto` le prend pour toute bande qui s'y prête ; `to_measure` :
  `bench/gpu-enregistrement` (coût d'une image dont toutes les bandes sont gardées) et
  `bench/scene-immobile-gpu` ; si le réencodage gagne au-delà du bruit (DEC-130), le défaut
  devient `off`.

Une scène immobile soumet donc des encodages gardés, ou rien.

**Une forme native gardée n'est jamais réexécutée si elle nomme un objet en retrait ou rendu**
(EX-3, CL-14), sur chaque API où une bande gardée prend une forme native réexécutée : le
command buffer ou la liste resoumis (Vulkan, Direct3D 12), le tampon de commandes indirectes
exécuté à chaque image (Metal). L'en-tête d'une bande déclare ses ressources ; la réalisation
note en plus, à l'encodage de la forme gardée, la liste des **objets natifs nommés en direct**
(cibles, tampons de sommets et d'indices, tampons d'arguments, pipelines, tampon indirect ; les
ressources lues par indice passent par la table, §3.7), avec la génération de chacun et la
valeur du **compteur de retraits** de l'appareil, lue au début de cet encodage, dans son
jeton, avant les marques. Sous Metal, cet encodage se fait sur une tâche de fond et n'est jamais soumis :
son jeton est ouvert puis jeté autour de lui (§3.12 point 8). Avant **chaque** réexécution — dans `resubmit_kept` (Vulkan,
Direct3D 12), ou à l'encodage de l'exécution du tampon indirect gardé dans le lot de l'image
(Metal) — la frontière appelle `KeptObjects::verify`, qui demande le jeton ouvert du lot : si
le compteur n'a pas bougé, rien à faire (une lecture atomique) ; sinon, la génération **et** la
marque de retrait de chaque objet sont lues, et une forme qui en nomme un rendu ou en retrait
est **jetée et refaite** à partir de la bande, ce qui saute la commande fautive et la dit
(`gpu.use_after_destroy`). Le protocole, l'ordre des opérations et la preuve sont au §3.12
point 3 ; la vérification est faite **dans la crate-frontière** (§10, invariant 1) : aucune
fonction sûre ne réexécute un objet natif rendu. Essais
`kept_tape_after_destroy_is_not_resubmitted` (Vulkan, Direct3D 12, référence) et
`kept_indirect_buffer_after_destroy_is_not_executed` (Metal).

**Pourquoi une bande et pas l'encodage direct** (Q-2) : elle permet d'encoder en parallèle
sans objet natif dans les tâches de rendu, de garder le travail d'une image à l'autre, de
rejouer le modèle strict sur Metal (le vérificateur lit les bandes), de nommer la passe et
les ressources d'une panne (le rapport lit la bande fautive), et de donner à un backend de
console **une seule fonction à écrire** (encoder un bloc de bandes). Son coût est l'écriture
puis la lecture de quelques mots par commande ; avec un rendu piloté par le GPU, une image
**typique** compte des centaines de commandes processeur, pas des centaines de milliers. Le
réservoir, lui, est réservé pour le **pire cas** que l'on accepte sans refus
(`gpu.tape.commands_per_image`, 65 536 par défaut : la chaîne de repli du pilotage par le GPU,
qui peut finir en boucle de dessins indirects, l'interface et les dessins de débogage d'un
éditeur) ; les deux chiffres ne se contredisent pas, le premier est l'usage attendu, le second
la réserve. `bench/gpu-enregistrement` compare la bande à un encodage direct sur Metal ; si
l'encodage direct gagne au-delà du bruit (DEC-130), la bande devient optionnelle par passe
(passes « directes »), sans changer `PassRecorder` (§11).

### 3.11 Soumission, fil de veille, attentes bornées (EX-1, EX-18, RHI-F4, RHI-F9, RHI-F20)

**Soumettre.** Le nœud `SubmitTask` (exclusif, à la fin du graphe de l'image, posé par qui
construit ce graphe) prend les lots natifs encodés dans l'ordre et appelle la réalisation : un envoi
par file native, avec ses attentes et son signal ; un lot encodé qu'il ne soumet pas (passe
annulée) est jeté dans la même image, pour ne jamais retenir la clôture d'une époque (§3.12).
Il ne bloque jamais. Sans bande à
soumettre, il ne fait rien : **ni charge de fin d'image, ni réveil, ni horodatage** (contre
RHI-F9). Hors d'une image (chargement), une soumission passe par un **jeton de soumission** de
la file native (un drapeau atomique, tenu par la crate-frontière, §10 invariant 6) : si le nœud de l'image le tient, la soumission entre
dans une file sans verrou que le nœud suivant vide ; aucun verrou, deux soumissions ne se
croisent jamais sur une même file native (Vulkan l'exige).

**Un appel natif par envoi, pas un par lot** (amendement 8, ligne 5). Sous Metal 4, les lots d'un
envoi partent ensemble par **un seul** `commit(_:count:)` de la file ; Apple ne fixe aucun nombre
maximal de command buffers par appel (fiche `commit:count:`, lue le 2026-11-29), et l'exige même
pour une passe de rendu suspendue dans un command buffer et reprise dans le suivant : « Commit all
command encoders together in an array you provide to `commit:count:` » (fiche
`MTL4RenderEncoderOptions`, lue le 2026-11-29 ; c'est la voie du §3.10 pour recoudre une passe
enregistrée par plusieurs workers). Un lot qui présente une image coupe l'envoi : les lots
d'avant partent par un appel ; puis l'attente de l'image (`waitForDrawable`), un appel pour le lot
qui présente, le signal de l'image (`signalDrawable`) et sa présentation ; puis les lots d'après
par un appel ; le signal de la valeur de l'envoi vient après le dernier appel. Une suite de passes
recousues ne contient jamais le lot qui présente : sa copie dans l'image est une passe de copie,
qu'Apple interdit au milieu d'une telle suite (même fiche). Le cas ordinaire, la présentation
dans sa petite soumission à part (§3.20), fait un appel pour l'envoi de l'image et un pour celui
de la présentation. **Le tableau de l'appel** vit dans **la boîte du jeton de soumission** de la
file : le jeton (§10, invariant 6) devient une `ArrayQueue` d'une place, de `crossbeam-queue`,
qui tient le tableau ; prendre le jeton, c'est le sortir (`gpu.queue_busy` s'il est déjà sorti),
le rendre, c'est l'y remettre ; deux opérations atomiques, comme l'échange d'aujourd'hui. Le
tableau tient les **adresses** des command buffers (`usize`, par l'exposition de provenance de la
bibliothèque standard, sûre), vidé après chaque appel, que les lots tiennent en vie pendant
l'appel (P72) : il est `Send` et `Sync` par ses champs, sans marque. Sa capacité suit le nombre de
réserves de la famille de la file (un lot ouvert au plus par réserve, §3.10) : chaque création de
réserve, hors image (F15, et la croissance au point de service), prend la boîte de chaque file de
sa famille, l'agrandit d'une place et la rend ; si une soumission la tient, elle cède son tour
(`yield`) et reprend, le temps d'un appel à la file ; le tableau ne grandit jamais pendant une
image. Un envoi de plus de lots que la capacité ne peut pas venir de réserves de la frontière ;
il serait refusé avant tout appel natif (`gpu.invalid_description`), rien de changé. Coût par
envoi : par lot, une fin et une écriture du tableau ; un appel à la file par suite de lots sans
image, au lieu d'un par lot (**N − 1 appels de moins** pour N lots) ; aucune allocation. Sous Metal
3, aucune forme groupée n'existe (`commit` est un message du command buffer) : un appel par lot,
comme aujourd'hui ; la passe recousue y passe par l'encodeur parallèle. Vulkan (`vkQueueSubmit2`)
et Direct3D 12 (`ExecuteCommandLists`) prennent aussi un tableau par appel : **même règle**, un
appel par envoi, le tableau dans la boîte du jeton de la file, sa forme à leur lot.

**Les attentes d'un envoi se donnent à la soumission, jamais à l'ouverture d'un lot**
(amendement 2, ligne 3). Les lots d'une image s'encodent en parallèle, puis `SubmitTask` les
soumet file par file : un lot de la file B peut donc attendre le lot de la file A **de la même
image**, dont la valeur n'existe qu'à la soumission de A (la valeur signalée est rendue par la
frontière, P73). Prendre les attentes à l'ouverture l'interdirait, ou sérialiserait l'encodage.
La valeur attendue est comparée à la valeur soumise de sa file **au moment de `submit`** (P74,
refus `gpu.wait_not_submitted`). Par API :
- **Metal 4** : `waitForEvent(_:value:)` de la file, posé avant l'envoi de ses command buffers ;
  Apple : « attendre un événement … avant de poursuivre tout travail GPU futur » (fiche
  `MTL4CommandQueue`, lue le 2026-11-27) ;
- **Metal 3** : l'attente s'écrit dans un command buffer, avant les passes qu'elle retient. La
  frontière valide donc, sous le jeton de soumission et **juste avant** les command buffers de
  l'envoi, un petit command buffer qui ne contient que les attentes
  (`encodeWaitForEvent(_:value:)`, une par file attendue, la plus haute valeur seulement). Il est
  rangé dans le premier lot de l'envoi, qui le garde jusqu'à sa valeur comme son propre command
  buffer : rien ne s'alloue de notre côté, et il a une fin.
  Pourquoi cela retient les lots qui suivent : « les commandes qui sont après cet événement **sur
  la file** ne s'exécutent pas tant que la valeur de l'événement n'est pas au moins celle
  donnée » (*About synchronization events*, Apple, lu le 2026-11-27) ; la fiche de la méthode
  dit « les passes suivantes du buffer » (`encodeWaitForEvent(_:value:)`, lue) ; et « tous les
  command buffers envoyés à une même file s'exécutent dans l'ordre où ils ont été mis en file »
  (guide de programmation de Metal, archive, lu). **Coût** : seulement pour un envoi qui attend
  une autre file, un command buffer de plus (une création, une attente par file attendue, une
  validation), pas par lot ; zéro pour un envoi sans attente. Compte d'opérations, non mesuré :
  `bench/gpu-soumission` le chiffre. Essai `metal3_wait_buffer_holds_the_next_batch` : la file
  attend une valeur que le processeur signale après avoir écrit un tampon ; le lot qui suit le
  command buffer d'attente copie ce tampon et lit les octets écrits, et sa valeur n'est pas
  atteinte avant le signal ;
- Vulkan, Direct3D 12 : inchangés (attentes de l'envoi, fence attendue par la file).

**Sous Metal 3, la voie qui garde l'attente dans le lot, écartée** : réserver dès l'ouverture la
valeur que le lot de l'autre file signalera, pour encoder l'attente avant les commandes. Il
faudrait alors qu'un lot jeté signale quand même sa valeur réservée (sinon la file qui l'attend
ne repart jamais) : une soumission vide par lot jeté, et un ordre des valeurs fixé à l'ouverture
plutôt qu'à la soumission, contre P73 (la valeur vient de la soumission). Le command buffer
d'attente coûte moins, et seulement aux envois qui attendent.

Une file n'attend que des valeurs déjà soumises : aucune attente ne peut se boucler.

**L'événement qu'une attente ou un signal nomme vit jusqu'à la fin de l'attente** (amendement 3,
ligne 4 ; P184). Sous Metal 3, les command buffers de la frontière, lots et command buffer
d'attente, sont **à références retenues** depuis l'amendement 6 (`commandBuffer()`, au lieu de
`commandBufferWithUnretainedReferences`) : l'en-tête du kit dit qu'un tel command buffer « tient
des références fortes aux objets dont il a besoin pour s'exécuter » (commentaire de
`retainedReferences`, repris par `objc2-metal` 0.3.2, lu le 2026-11-29), la fiche, aux
« ressources qu'il emploie » ; que l'événement soit de ces objets est **interprété**, pas écrit.
Avant l'amendement 6, la fiche de la méthode sans références disait qu'un tel command buffer « ne
retient ni ne relâche aucune des ressources » qu'il emploie, et que c'est à l'application de
garder une référence forte « jusqu'à ce qu'il ait fini sur la carte » ; elle parle de ressources,
et la fiche d'`encodeWaitForEvent(_:value:)` ne dit rien de la garde de l'événement (fiches lues
le 2026-11-28). Sous Metal 4, un command buffer « ne crée pas de
référence forte aux ressources », comme le précédent (*Understanding the Metal 4 core API*,
lu), et la fiche de `waitForEvent(_:value:)` de la file ne dit rien de la garde de l'événement
(lue). Qu'un événement soit retenu par l'une ou l'autre voie est donc **non écrit** : la voie
prudente vaut sous les deux API. Elle ne coûte rien : **les seuls événements qu'une attente ou
un signal peut nommer sont ceux des files de l'appareil**. Une attente (`NativeWait`) ne porte
qu'un rang de file, comparé au nombre des files de cet appareil (§4) ; le signal de chaque lot
est celui de sa file (P73) ; un compteur importé n'est jamais attendu par la carte (P145) ; un
compteur exporté est celui d'une file (P147). Ces événements sont possédés par l'appareil, rendus
seulement après l'attente unique de F3 (chaque file a atteint sa dernière valeur soumise, donc
toute attente et tout signal soumis sont finis), sinon gardés jusqu'à la fin du processus (après
une perte, ou l'attente expirée) ; un lot lâché en vol ne lâche aucun événement. Coût : aucun.
Essai : `device_dropped_with_work_in_flight_frees_nothing_early`. **Sous Metal 3, la valeur
atteinte précède la fin du command buffer** (amendement 6) : l'attente de F3 voit la valeur, et
Metal tient encore le command buffer pour non fini un peu plus tard. Ce qui couvre l'écart pour
l'événement et la fence de la file, rendus par F3 : le command buffer à références retenues, qui
tient les objets dont il a besoin jusqu'à sa fin (en-tête lu, interprété pour l'événement et la
fence : non vérifié, §13.3) ; ce qui le garde : les essais lancés sous la validation de Metal
(§12 : `surface_outlives_its_device_without_waiting` pour la fence, et
`metal3_release_at_value_passes_validation`). Sous Metal 4, aucune fin de command buffer
n'existe hors du signal de la file, qui part « une fois fini tout le travail de la carte d'avant
ce point » (fiche `signalEvent(_:value:)` de `MTL4CommandQueue`, lue le 2026-11-29).

**Les objets que Metal rend « à libérer plus tard »** (objets *autoreleased* ; amendement 2,
ligne 4 ; P181). Selon la règle de mémoire d'Objective-C, l'appelant ne possède que les objets
rendus par une méthode dont le nom commence par `alloc`, `new`, `copy` ou `mutableCopy`
(*Basic Memory Management Rules*, Apple, lu le 2026-11-27) ; les autres peuvent être posés dans
la réserve de libération du fil. Le guide de Metal le dit des command buffers et des encodeurs :
« leurs méthodes de création rendent des objets à libérer plus tard » (archive, lu) ; la fiche
de `CAMetalLayer` demande la même réserve autour du rendu, pour rendre les images à présenter
tôt et « éviter des interblocages » (lue). Sur un fil qui n'est pas créé par Cocoa, sans réserve,
« les objets s'accumulent et l'empreinte mémoire grossit » (*Using Autorelease Pool Blocks*,
lu). La reprise rapide de la valeur de retour par `objc2` n'est pas garantie. **La frontière le
règle elle-même** : tout appel qui rend un objet et n'est pas de la famille
`alloc`, `new`, `copy`, `mutableCopy`, `init`, et tout appel qui rend une erreur par pointeur
(`NSError`), s'exécute dans `objc2::rc::autoreleasepool` (forme sûre), et l'objet gardé est
repris en `Retained` avant la sortie de la réserve. Sur le chemin d'une image, ce sont :
- la création de chaque encodeur (Metal 4 et Metal 3 : rendu, calcul, copie, parallèle) ;
- la création d'un command buffer de Metal 3 (lots et command buffer d'attente) ;
- `nextDrawable` et la texture de l'image à présenter (surface) ;
- les lectures d'objets d'un descripteur (attaches d'une passe).

Les command buffers de Metal 4 n'en ont pas besoin : ils naissent par `newCommandBuffer`, de la
famille `new`, et la frontière les possède. **Chaque création d'encodeur, celle de copie de
Metal 3 comprise, reste dans la réserve de l'appel de la frontière qui la fait**, même là où la machine de mesure montre que la
reprise rapide d'`objc2` a tenu : Apple dit que ces créations rendent des objets à libérer plus
tard (guide, lu), et la reprise rapide n'est pas un contrat (amendement 2, ligne 22).

**Où poser la réserve : deux formes étudiées** (amendement 2, ligne 4). Une réserve se vide sur
le fil qui l'a ouverte, dans l'ordre : elle ne peut pas couvrir un lot, qui change de fil entre
deux appels. Restent :
- **une réserve par appel natif** (une par encodeur ouvert, par command buffer de Metal 3, par
  image acquise) : juste, mais une ouverture et une fermeture par encodeur ;
- **une réserve par appel d'une fonction de la frontière** : un encodage de bloc (F16), une
  ouverture de lot (F15), une soumission (F18), une acquisition (F21) se font chacun sur un seul
  fil, du début à la fin ; une réserve autour de l'appel couvre tous les encodeurs d'un bloc.

**Retenue : la réserve par appel de la frontière**, la moins chère qui reste juste : chaque
objet gardé est repris en `Retained` avant la sortie de la fonction, et rien de ce qui est
« à libérer plus tard » ne vit au-delà de l'appel. **Coût** : une ouverture et une fermeture
de la réserve du fil par appel de F15, F16, F18 et F21 sur le chemin d'une image, soit une par
bloc encodé (au lieu d'une par encodeur), une par ouverture de lot, une par soumission, une par
image acquise ; rien par commande. Compte d'opérations, non mesuré : `bench/gpu-enregistrement`
compare les deux formes, `bench/gpu-soumission` chiffre la soumission (§12). Hors image (F1, F2,
F8, F27 et leurs erreurs par pointeur), même forme.

**Les allocations de la réserve** : la page de la réserve du fil. Le code source ouvert de
l'environnement d'exécution d'Objective-C d'Apple (`objc4`, `runtime/NSObject.mm`, lu le
2026-11-27) dit qu'à la fermeture d'une réserve « les pages restent allouées pour être
réemployées », et que seules les pages filles vides sont rendues (avec une marge) : la première
page d'un fil est donc faite une fois, à son premier objet, et gardée. C'est du code lu, pas un
contrat documenté (non vérifié comme règle). D'où : **amorçage** par la tâche d'amorçage de
chaque worker (§10 invariant 5 (a)), qui ouvre et ferme une réserve où passe un objet ; et, pour
voir ce que l'allocateur qui compte de C-2 ne voit pas, `bench/gpu-enregistrement` et
`bench/gpu-soumission` **relèvent les allocations du système** par l'outil d'Apple sur une
fenêtre d'images en régime, comme pour les notifications : une allocation par appel y serait
vue, et la réserve englobante d'un fil (ouverte par sa boucle, demandée alors à
`ordonnanceur.md`) deviendrait la forme retenue. Essai
`autoreleased_objects_end_with_their_call` : une référence faible (`objc2::rc::Weak`) vers
chaque encodeur et command buffer créé est morte dès que la fonction de la frontière a rendu,
sur un grand nombre de lots.

**Le fil de veille** (un par appareil : `t3dd-gpu-watch-<n>`, créé par
`Scheduler::spawn_dedicated`, rôle `Service`, occupation `Sleeping`, classe
`gpu.watch.thread_class`). Il attend, en dormant dans le système, que l'une des valeurs
**armées** soit atteinte, avec un délai égal à l'échéance de panne la plus proche :
Direct3D 12, un événement posé sur plusieurs fences (« l'une d'elles ») ; Vulkan, l'attente
de plusieurs sémaphores à compteur (« l'un d'eux ») ; Metal, voir ci-dessous. Au réveil : il publie les valeurs atteintes (un atomique par file), met en file
la lecture des horodatages, et réveille le conducteur de `frame.md` par son `WakeHandle` (sans
verrou ni allocation) **seulement** si quelqu'un l'a demandé (une place d'image en vol
libérée, une lecture prête). **Rien d'armé, il dort sans délai** : zéro réveil quand rien
n'est en vol (D16).

**Sous Metal, la première file qui finit réveille.** Metal n'a pas d'attente « l'une de
plusieurs valeurs ». Chaque file native a son événement partagé ; **armer** une valeur pose une
notification de cet événement à cette valeur (`notify(_:atValue:block:)`, macOS 10.14, iOS 12,
A13), avec un bloc **créé une fois par file, à l'ouverture**, et repris à chaque armement.
Seul le fil de veille arme une notification et possède les blocs : `SubmitTask` lui passe les
valeurs à armer par `arm_wake` (amendement 1, ligne 29). Le bloc s'exécute sur la file de
distribution d'un écouteur que la frontière crée (un fil du
système, pas le nôtre, listé au §5) ; il ne fait que poser un drapeau atomique et réveiller le
fil de veille, qui dort, lui, sur son propre réveil du système avec le délai de panne. La
copie qui finit sur la file de copie réveille donc tout de suite, même si la file principale
n'a pas fini. **Non établi** (A13 ne le dit pas) : si Metal alloue à chaque notification
posée ; l'essai C-2 ne voit que notre allocateur, donc `bench/gpu-soumission` relève aussi les
allocations du système par l'outil d'Apple, et si elles existent, une notification n'est posée
qu'une fois par file et par image en vol. **Repli écrit** (`gpu.watch.metal_mode = slices`) :
l'attente bornée de l'événement de la file armée la plus ancienne (`wait(untilSignaledValue:
timeoutMS:)`, macOS 12, iOS 15, A13), par tranches de `gpu.watch.metal_slice_us` dès que plus
d'une file est armée ; le retard d'une autre file est alors borné par une tranche, et rien
d'armé, le fil dort toujours sans délai. Versions minimales : celles de ces deux fiches, toutes
deux sous le plancher des systèmes d'Apple décidé (macOS 15, iOS 18, DEC-241, §3.6).

**Le bloc et l'écouteur vivent plus longtemps que la dernière notification armée** (amendement
2, ligne 6 ; P81). La fiche `notify(_:atValue:block:)` d'Apple (lue le 2026-11-27) ne dit ni que
Metal copie le bloc, ni qu'il retient l'écouteur : la frontière ne s'appuie sur aucune des deux
conventions. Le veilleur note la plus haute valeur armée par file ; à la destruction de
l'appareil (F3, §3.10), il n'arme plus rien, et c'est **l'attente unique de F3** qui couvre ses
notifications : les valeurs armées ne dépassent pas les valeurs soumises. Atteinte, il rend bloc
et écouteur ; sinon, ou après une perte, bloc et écouteur sont gardés jusqu'à la fin du processus (la fermeture qu'ils
portent ne tient que des valeurs `Send + Sync + 'static`). Essai
`watcher_outlives_its_armed_notifications`.

Pourquoi un fil et pas l'interrogation à chaque réveil du conducteur : le conducteur dort
parfois longtemps (scène immobile), une lecture prête attendrait ; une panne (délai dépassé)
ne se verrait pas. Pourquoi pas les rappels de fin de command buffer : sous Metal, c'est un
bloc neuf, créé et copié à chaque command buffer (une allocation par soumission, hors de notre
compte), et le travail se ferait sur un fil qui n'est pas à nous ; la notification ci-dessus
reprend un bloc fait une fois et ne fait rien d'autre que réveiller notre fil ; sous Vulkan, il
n'y a pas de rappel.

**Attentes bornées.** `GpuDevice::wait_until(point, timeout)` n'existe que pour les outils,
les essais et l'arrêt : elle est **refusée** sur un worker de frame et sur le fil du
conducteur (`gpu.wait_in_frame`, test `no_gpu_wait_on_frame_threads`), et son délai est
borné par `gpu.wait.max_ms`. Une valeur jamais atteinte au-delà de `gpu.watch.hang_ms` après
sa soumission est une **panne diagnostiquée** (§3.21), pas une attente de mille secondes
(RHI-F20, CL-9).

### 3.12 Durée de vie : rendre après le compteur (EX-3, Q-12, RHI-F12, RHI-F16, CL-14)

**Un seul mécanisme pour tout ce qui a une vie sur le GPU** : ressources, vues et leurs cases
de table, échantillonneurs, pipelines, structures d'accélération, tas, morceaux de bandes,
régions de l'anneau d'envoi, cases des anneaux de lecture, images de surface. Les poignées
sont générationnelles (`Pool` de `core.md`), jamais comptées. Le mécanisme a deux moitiés, qui
ne vérifient pas la même chose : **`t3dd_gpu` tient l'ordre** (qui demander, quand), **la
crate-frontière tient la preuve** (l'objet natif ne peut plus être vu par le GPU). Une
poignée en retrait est refusée deux fois, à deux fins différentes : par `t3dd_gpu` à
l'enregistrement et par la `HandleTable`, **pour le diagnostic** (la commande est sautée et
nommée avec sa passe, `gpu.use_after_destroy`) ; par la frontière à l'encodage, **pour la
preuve** (aucune fonction sûre ne nomme un objet natif en retrait, même si `t3dd_gpu` se
trompait). Le premier contrôle peut manquer sans danger ; le second, jamais.

1. `destroy(handle)`, depuis n'importe quel fil : la poignée est marquée « en retrait » (toute
   commande enregistrée ensuite qui la nomme est sautée et dite, `gpu.use_after_destroy`), la
   demande entre dans la file de retrait de l'appareil (sans verrou), et `t3dd_gpu` appelle
   `DeviceBackend::retire(slot)` : la frontière marque l'objet natif « en retrait » dans sa
   table et note l'**époque** courante (point 3).
2. Le point de service appelle `DeviceBackend::release(slot)` sur les demandes de tête, dans
   l'ordre, jusqu'au premier refus : le coût est celui des objets rendus, plus un refus. Rendu
   accepté (la frontière a déjà écrit le descripteur nul et attendu le GPU, point 5),
   `t3dd_gpu` avance la génération de sa poignée et rend la case à la file des cases libres.
3. **La preuve, dans la frontière : le protocole des époques.** Tout ce qui suit est tenu
   par la crate-frontière, avec les atomiques de la bibliothèque standard ; aucune autre crate
   n'y prend part. **Toutes les
   opérations atomiques nommées ici sont séquentiellement cohérentes** (`SeqCst`) : il y en a
   quelques-unes par lot et par retrait, jamais par commande, et ce choix évite toute preuve qui
   reposerait sur un ordre plus faible.
   - **L'état.** Un numéro d'époque `E` (entier de 64 bits qui ne fait que croître) ; deux
     compteurs de **lots ouverts**, `C[0]` et `C[1]` (les lots de l'époque `e` comptent dans
     `C[e mod 2]`) ; un **compteur de retraits** `R` de l'appareil (64 bits, ne fait que
     croître) ; dans la table des objets natifs, pour chaque case, sa **génération** (change au
     rendu) et sa **marque de retrait** avec l'époque notée `r` ; un **anneau de relevés**
     réservé à l'ouverture (`gpu.epoch.snapshots` entrées) : pour chaque époque close dont le GPU
     n'a pas encore atteint les valeurs, ces valeurs soumises, une par file native ; et `K`, la
     plus haute époque close dont le GPU a atteint les valeurs.
   - **Ouvrir un lot** (ce que font `encode`, pour le lot natif qu'il produit, et
     `resubmit_kept`, pour toute sa durée) : lire `E`, ajouter 1 à `C[E mod 2]`, relire `E` ;
     s'il a changé entre-temps, retirer le 1 et recommencer (un faux compte pendant ce court
     moment ne fait que retarder une avance). Le lot garde son époque `e`. Il est porté par un
     **jeton de lot** (`EpochGuard`), un type de la frontière que possède le lot natif, sans
     copie possible. **Fermer** le jeton (retirer 1 de `C[e mod 2]`) se fait quand le lot est
     **soumis** (après l'appel natif **et** après que la valeur soumise de sa file a été
     écrite) ou **jeté** (sa destruction le referme). **Tenu par** : le type.
   - **Qui avance l'époque, et quand.** Une seule fonction l'avance,
     `DeviceBackend::service(&self)`, que `t3dd_gpu` appelle **une fois par point de service**,
     avant les `release` ; un drapeau atomique de la frontière garantit un seul appelant à la
     fois (un second appel concurrent rend tout de suite). Elle fait, dans cet ordre : (1) lire
     `C[(E + 1) mod 2]` ; s'il vaut zéro, l'époque `E − 1` est close (c'est le compteur que
     l'époque `E + 1` va reprendre) ; (2) **lire alors** les valeurs soumises de chaque file et
     les écrire dans l'anneau de relevés pour l'époque `E − 1` ; (3) passer `E` à `E + 1`. Si
     l'anneau de relevés est plein (le GPU très en retard), elle n'avance pas : c'est sûr, ça ne
     fait que retarder les rendus, et c'est compté (`gpu.epoch.snapshots_full`). (4) Elle avance
     `K` jusqu'à la plus haute époque close dont le GPU a atteint les valeurs, et libère les
     relevés en deçà (le GPU avance dans l'ordre de chaque file : un relevé atteint vaut pour
     ceux d'avant). Comme la fermeture d'un jeton suit l'écriture de la valeur soumise de son
     lot, et que (1) précède (2) dans l'ordre total, un compteur lu à zéro garantit que le relevé
     contient la soumission de chaque lot de cette époque. Ainsi deux époques au plus sont
     ouvertes, et un compteur n'est jamais repris tant que ses lots vivent. **Tenu par** : les
     compteurs, le drapeau et l'anneau de relevés, dans la frontière.
   - **Retirer, dans cet ordre.** `retire(slot)` (1) pose la **marque de retrait** dans la case,
     (2) **augmente `R`**, (3) **lit `E`** et le note dans la case (`r`). À l'encodage,
     l'ouverture du lot précède la lecture de la marque et de la génération. Dans l'ordre total
     de ces opérations : un lot qui n'a pas vu la marque l'a lue avant (1), donc a été ouvert
     avant (3) ; il est donc de l'époque `r` ou `r − 1` (les époques plus anciennes étaient
     closes quand `E` est devenu `r`). **Tenu par** : l'ordre des opérations, dans la frontière.
   - **Rendre.** `release(slot)` accepte quand `K ≥ r` : l'époque `r` est close (donc `r − 1`
     aussi, l'avance à `r + 1` l'exigeait) et le GPU a atteint les valeurs soumises relevées à sa
     clôture. Tout lot qui a pu nommer l'objet est alors soumis et fini sur le GPU, ou jeté.
     Sinon `Err(NotYet)`, rien n'est libéré. Au rendu, la génération de la case change et la
     marque est effacée. **Tenu par** : `K`, tenu par la frontière à partir des compteurs natifs.
   - **Vérifier une forme native gardée, toujours dans un jeton.** Une bande gardée a une forme
     native réexécutée : un command buffer ou une liste resoumis (Vulkan, Direct3D 12), un
     tampon de commandes indirectes exécuté dans un lot neuf (Metal). Sa liste d'objets nommés
     en direct (case et génération de chacun) et la valeur de `R` lue à sa dernière
     vérification sont gardées avec elle. **Une seule fonction la vérifie**,
     `KeptObjects::verify(&self, guard: &EpochGuard)` : elle demande une référence au jeton
     ouvert, donc ne peut être appelée **que dans une époque ouverte** (le type le tient). Elle
     lit `R` ; s'il n'a pas changé depuis la dernière vérification, aucun retrait n'a eu lieu
     depuis, rien à faire ; sinon, pour chaque objet, elle lit la **génération** (l'objet a-t-il
     été rendu et la case reprise ?) **et la marque de retrait** (est-il en retrait ?) ; un seul
     objet rendu ou en retrait, et la forme gardée est **jetée** (elle passe elle-même par le
     retrait) et la bande réencodée dans ce lot. Puis elle note la valeur de `R` lue. Qui
     l'appelle : `resubmit_kept`, entre l'ouverture de son jeton et la soumission (Vulkan,
     Direct3D 12) ; **l'encodage de l'exécution d'un tampon indirect gardé**, dans le jeton du
     lot qui l'exécute (Metal) ; le tampon indirect lui-même est un objet nommé en direct par ce
     lot, contrôlé comme les autres.
   - **Pourquoi cette vérification suffit**, dans les deux ordres possibles avec un retrait
     concurrent dont l'époque notée est `r`, le jeton étant de l'époque `e` :
     - si le retrait a augmenté `R` **avant** que la vérification le lise, il avait posé sa
       marque avant (ordre (1) puis (2)) : la vérification voit `R` changé, lit la marque et
       jette la forme gardée ;
     - s'il augmente `R` **après**, il lit `E` (étape 3) après l'ouverture du jeton, donc
       `r ≥ e` ; comme `E` ne peut pas atteindre `e + 2` tant que le jeton vit, `r` vaut `e` ou
       `e + 1`, et le rendu exige la clôture de `r`, donc de `e` : il attend la fin GPU de cette
       soumission-là ;
     - un objet retiré bien avant le jeton (`r ≤ e − 1`) a augmenté `R` avant la dernière
       vérification ou après : s'il est après, la vérification voit `R` changé et lit marque et
       génération (la marque s'il n'est pas encore rendu, la génération s'il l'est) ; s'il est
       avant, la vérification précédente l'a déjà vu.
     Un retrait suspendu entre la lecture de `E` et la hausse de `R` n'existe plus : `R` monte
     avant la lecture de `E`.
   - **Ce qui borne le temps avant le rendu.** Un objet retiré dans l'époque `r` est rendu au
     plus tard au point de service qui suit **la fermeture de tous les lots ouverts dans les
     époques `r − 1` et `r`**, plus le temps que le GPU finisse ce qu'ils ont soumis. Ce que
     ferme un lot : `SubmitTask` soumet ou jette tous les lots de son image (§3.11) ;
     `resubmit_kept` referme son jeton avant de rendre ; un lot de chargement, soumis hors d'une
     image par le jeton de soumission (§3.11), se referme à sa soumission, qui suit son encodage
     sans attente. Le lot d'image et le lot de service étant lancés séparément (`frame.md`
     §3.1), une image peut enjamber un point de service : l'avance attend alors le point de
     service suivant, rien de plus. Sous une charge continue, chaque image finit et chaque
     époque se clôt ; rien ne s'accumule. Le seul blocage possible est un jeton gardé hors de
     son lot (un `mem::forget` est permis en Rust sûr) : il retient les rendus, ce qui est sûr,
     et il est **dit** : une époque ouverte depuis plus de `gpu.epoch.stall_ms` émet
     `gpu.epoch_stalled` avec l'époque et le nombre de lots ouverts.
   - **Les essais qui gardent ces invariants** : `release_refused_while_batch_open` (un objet
     n'est pas rendu tant qu'un lot de l'époque `r` ou `r − 1` est ouvert, puis tant que le GPU
     n'a pas atteint les valeurs relevées) ; `epoch_advances_every_service_point_under_load`
     (encodage continu sur de vrais fils, un retrait par image, images qui enjambent des points
     de service : chaque objet est rendu dans la borne ci-dessus) ;
     `resubmit_crossing_release_never_frees_early` (à fils réels, une resoumission gardée croise
     un retrait, une clôture et un rendu, avec des points d'arrêt forcés dans le build d'essai
     **entre chacune des trois étapes du retrait** et entre chaque étape de la vérification :
     l'objet n'est jamais libéré avant la fin GPU de la resoumission) ;
     `kept_indirect_buffer_after_destroy_is_not_executed` (le même croisement avec l'exécution
     d'un tampon indirect gardé, `metal-L2`) ; `leaked_guard_stalls_and_is_reported` ;
     `snapshot_ring_full_delays_but_never_frees_early`.

   Un lot encodé après le retrait ne peut pas nommer l'objet : l'encodage le refuse (point 1,
   contrôle de preuve), et une forme native gardée est vérifiée dans un jeton avant toute
   réexécution. Refusé, rien n'est libéré et la demande reste en tête ; une fonction sûre de la
   frontière ne peut donc pas rendre un objet que le GPU peut encore voir, quoi que fasse
   l'appelant. Les entrelacements essayés sont au §10, après les invariants.
4. **Hors des images.** Rien ne dépend d'une image : une destruction dans un éditeur au repos
   arme le fil de veille sur les valeurs déjà soumises (`arm_wake`) ; quand elles sont
   atteintes, il demande un point de service au conducteur par son `WakeHandle`, et le rendu se
   fait là. Une création de son allocation propre sous Metal demande de même le point de service
   qui la rend prête (§3.8, amendement 2). Tant que des demandes restent en file, chaque point de service en redemande un
   autre : sans image, aucun lot n'est ouvert, les deux avances d'époque se font sur deux points
   de service de suite, et le rendu suit.

5. **Un objet que le GPU voit à travers un autre objet.** Les époques protègent ce qu'une bande
   nomme ; un objet peut aussi être nommé **par un autre objet natif vivant**. La frontière tient
   ces liens elle-même : **un objet retient ceux qu'il nomme**. Chaque case de sa table porte un
   compteur de **dépendants** ; créer un objet qui en nomme d'autres (la liste ci-dessous)
   ajoute 1 au compteur de chacun, et le rendu de cet objet, une fois accepté, retire ces 1.
   `release` refuse un objet dont le compteur n'est pas nul, en plus des époques. Pourquoi cette
   voie et pas « retirer une ressource retire tout ce qui la nomme » : elle ne coûte **rien sur
   le chemin d'une image** (les compteurs ne bougent qu'aux créations et aux rendus, hors image,
   une addition atomique par lien), elle ne casse pas un indice qu'un appelant croit valide, et
   elle ne demande à la frontière aucune liste inverse. **Aucun cycle** n'est possible : un
   objet ne peut nommer, à sa création, que des objets qui existent déjà, et un lien ne se
   pose jamais après coup sur un objet plus ancien (une correspondance éparse posée plus tard
   lie la ressource éparse, plus jeune ou non, au tas, qui ne nomme jamais rien). `t3dd_gpu`, de son côté, retire les vues
   d'une ressource qu'on détruit, pour que la mémoire revienne vite : c'est la politique, pas la
   preuve. Un objet retenu reste « en retrait » et se lit tel (`gpu.resource.list` : « retenu
   par N objets »).

   **Les liens « un objet en nomme un autre », sur les trois API.**

   | Objet qui nomme | Objet nommé | Direct3D 12 | Vulkan | Metal | Comment la frontière le tient |
   |-----------------|-------------|-------------|--------|-------|-------------------------------|
   | vue (lecture, stockage, cible, profondeur) | ressource | descripteur écrit dans un tas | vue d'image ou de tampon ; descripteur écrit dans un tas ou un tampon de descripteurs | vue de texture, pool de vues de textures (Metal 4) | compteur de la ressource, pris à la création de la vue |
   | case de table | vue, échantillonneur, structure d'accélération | tas visible des shaders | tas ou tampon de descripteurs, jeu unique | tampon d'identifiants (identifiant GPU, adresse GPU) | la case appartient à sa vue ; nul écrit par la frontière avant la destruction (rendu en deux temps, point 6) |
   | ressource placée | tas | ressource placée | mémoire liée à un décalage | ressource d'un tas, tas de placement | compteur du tas |
   | ressource à allocation propre | sa mémoire | ressource « engagée » : un seul objet | objet mémoire lié | un seul objet | rendus ensemble, dans l'ordre (la ressource d'abord) |
   | ressource éparse ou réservée | tas de ses pages | correspondances de tuiles | liaison éparse | éparse à placement (Metal 4) | compteur du tas, pris à chaque correspondance posée, rendu à chaque correspondance retirée (hors image) |
   | structure d'accélération | tampon qui la porte | tampon | tampon | objet propre (pas de tampon) | compteur du tampon |
   | structure de haut niveau | structures de bas niveau de ses instances | adresse GPU dans les instances | adresse GPU dans les instances | liste d'objets (Metal 3), identifiant GPU dans les instances (Metal 4) | §3.18 : les instances ne portent qu'un indice ; la frontière tient la **table des structures de bas niveau** et la règle de reconstruction |
   | forme native gardée (command buffer ou liste réexécutés) | sa réserve de command buffers ou son allocateur | allocateur de liste | réserve de command buffers | — (le tampon indirect n'a pas de réserve) | la forme gardée prend une réserve à elle, retenue par le compteur de dépendants, jamais remise à zéro tant qu'elle vit (§3.10) |
   | tampon de commandes indirectes (gardé ou encodé par le GPU) | pipelines, tampons qu'il contient | — | — | tampon indirect | encodé par le processeur : compteur de chaque objet écrit ; encodé par le GPU : il ne peut nommer que ce qu'offre une **liste de pipelines** ou une case de table (ci-dessous) |
   | liste de pipelines du niveau 2 | pipelines | signature de commandes → signature racine | ensemble d'exécution indirecte → pipelines ; disposition de commandes → disposition de pipeline | tampon d'arguments de pipelines lu par le noyau d'encodage | la liste est un objet de la frontière ; compteur de chaque pipeline |
   | pipeline | ce qu'il exige vivant après sa création | signature racine (non vérifié : si elle doit survivre au pipeline) ; bibliothèque de pipelines (non vérifié) | disposition de pipeline (non vérifié) | aucun lien trouvé | compteur pris **par prudence** sur chaque objet de création, rendu avec le pipeline ; à confirmer par le lot de chaque réalisation |
   | ensemble de résidence | tas et allocations | liste de résidence | — | ensemble de résidence (A13) | le tas, ou la ressource propre, sort de l'ensemble au point de service : tous les retraits, une seule validation, puis le rendu en deux temps (P82, amendement 2 ; essai `released_object_leaves_the_committed_set_first`) ; une ressource éparse n'y entre jamais (« les ensembles de résidence ne portent ni tas ni textures éparses », A13) |
   | table d'arguments (Metal 4) | tampon d'identifiants, échantillonneurs | — | — | table d'arguments | objets de l'appareil, vivent autant que lui |
   | chaîne d'images | surface, fenêtre | chaîne d'échange → fenêtre | chaîne d'images → surface → fenêtre | couche → vue | la surface possède sa fenêtre (§3.20) et ses images ; une image acquise porte la génération de sa surface |
   | tas de requêtes, tas de compteurs | tampon de résolution | tas de requêtes | réserve de requêtes | tas de compteurs (Metal 4) | compteur du tampon |
   | allocation exportée | sa mémoire, vue d'un autre appareil ou processus | ressource partagée | mémoire externe | surface partagée | l'autre côté tient sa propre référence du système (non vérifié pour chaque API) ; de notre côté, l'export retient l'allocation jusqu'à sa fermeture |

   Une ligne dite « non vérifié » est tenue par la règle la plus prudente (le compteur est
   pris) : un lien de trop retarde un rendu, il ne casse rien.
6. **Le rendu en deux temps des objets qui ont une case.** Quand les époques et les dépendants
   le permettent, `release` d'une vue (ou d'un échantillonneur, d'une structure d'accélération
   en table) : (a) **la frontière écrit le descripteur nul** (ou la vue neutre) dans sa case,
   puis note l'époque `n` qu'elle lit juste après ; rend `NotYet` ; (b) à un appel suivant, si
   `K ≥ n` (la carte a atteint le relevé fait à la clôture de `n`), elle détruit l'objet natif
   et rend `Ok`. Un lot soumis avant l'écriture du nul, et qui lirait encore la case (un indice
   périmé), a ouvert son jeton dans une époque `e ≤ n` : il est dans le relevé, et l'objet ne
   disparaît qu'après lui (preuve au §10, « les `unsafe` de structure »). Coût : une écriture de
   descripteur et un mot par vue rendue, hors image ; aucune valeur par file gardée dans la
   case ; le rendu peut attendre jusqu'à deux points de service de plus. **Ce qui permet d'écrire la
   case pendant que du travail est en vol** : sous Vulkan, la table est créée avec la
   permission de mettre à jour une case « pendant qu'un command buffer qui l'emploie est en
   attente, tant que les descripteurs mis à jour ne sont pas employés » (dynamiquement, avec la
   liaison partielle), `VK_DESCRIPTOR_BINDING_UPDATE_UNUSED_WHILE_PENDING_BIT` et
   `VK_DESCRIPTOR_BINDING_PARTIALLY_BOUND_BIT`, que la frontière demande à la création de la
   table (chapitre des jeux de descripteurs, lu le 2026-11-27 ; la règle équivalente du tas de
   descripteurs EXT : non vérifiée, lue par `vulkan-L3`) ; sous Direct3D 12, « les descripteurs
   ne peuvent pas être changés pendant qu'une liste soumise pourrait référencer cet
   emplacement » (*Descriptor Heaps Overview*, lu le 2026-11-27) ; sous Metal, écrire le tampon
   d'identifiants pendant que le GPU le lit : règle non vérifiée, lue par `metal-L1`. Aucun
   travail **correct** ne lit la case d'une vue retirée ; un shader qui la lit encore (un
   indice périmé) sort des règles de l'API, et c'est la classe « ce que fait la carte » du §10,
   dite non fermée.
7. **Deux retraits du même objet.** `retire` reçoit un `NativeSlot` qui porte rang, génération
   et appareil : un rang d'un autre appareil, une génération périmée (l'objet est rendu, la case
   reprise) ou un objet déjà en retrait sont **refusés** (`gpu.stale_handle`,
   `gpu.already_retiring`), rien n'est marqué. Un `destroy` doublé côté `t3dd_gpu` est sauté et
   dit de même. Essai `double_retire_is_refused`.
8. **Un lot ouvert hors d'une image.** Deux cas, nommés : l'encodage d'une forme gardée sur une
   tâche de fond (le tampon indirect de Metal) **ouvre un jeton et le jette** à la fin de
   l'encodage, puisque ce lot n'est jamais soumis : seule la valeur du compteur de retraits lue
   dans ce jeton est gardée (§3.10) ; un lot de chargement encodé hors d'une image se referme à sa
   soumission. Un lot de fond (chargement, travail de fond de `commandes.md`) est marqué comme
   tel à son ouverture : `gpu.epoch.stall_ms` ne compte que les lots d'image, et les lots de
   fond ont leur propre délai, `gpu.epoch.background_stall_ms` ; aucun des deux n'est une
   alerte de sûreté, seulement un signal.

**Sous Metal 3, la valeur atteinte n'est pas la fin du command buffer** (amendement 6). Le
signal d'un lot de Metal 3 est une commande du command buffer : Metal met l'événement à jour
« après que la carte a fini les commandes d'avant du command buffer » (fiche
`encodeSignalEvent(_:value:)`, lue le 2026-11-29) ; le command buffer, lui, ne passe à l'état
`completed` qu'ensuite (fiche `status`, lue), et c'est jusqu'à cet état que Metal 3 exige que
vive ce qu'il emploie : « relâcher une ressource avant que les commandes d'un command buffer
soient finies peut provoquer une erreur ou un comportement erratique » (fiches
`makeCommandBufferWithUnretainedReferences()` et `retainedReferences`, lues le 2026-11-29). Rendre
à `K ≥ r` un objet qu'un command buffer **sans** références retenues a nommé atteint donc un appel
que Metal dit invalide (constaté par sa validation, `MTL_DEBUG_LAYER=1` : 11 fois sur 80 sur le
chemin Metal 3, 0 sur 52 sur le chemin Metal 4, rapport de `metal-pont-L1`). **La règle** : sous
Metal 3, les command buffers de la frontière (lots et command buffer d'attente) sont **à références
retenues** (`commandBuffer()`, sûre) ; Metal tient lui-même chaque objet qu'il emploie jusqu'à
`completed`, et le protocole des époques reste la preuve pour ce que Metal ne voit pas (un objet
atteint par la table seulement, résident par l'ensemble de la file ; le tas d'une ressource
placée) : la carte en a fini avant le signal, d'après la fiche de `encodeSignalEvent`, et Metal ne
le tient pas pour employé par le command buffer (lecture interprétée, non vérifiée, §13.3). Le
point 3 ne change pas : `K` se lit toujours sur les valeurs atteintes. **Coût** : par objet nommé
directement par une commande (attaches, sources et destinations de copie, tampons et textures
posés, la fence de la file à chaque passe, l'événement signalé, l'image présentée), une retenue et
un relâchement atomiques payés par Metal ; rien par objet atteint par la table ; rien sous
Metal 4 ; un objet rendu par nous vit au plus jusqu'à `completed` (l'écart entre le signal et la
fin). Non mesuré : `bench/gpu-soumission` le chiffre (§12). **Voies écartées** : suivre la fin de
chaque command buffer de Metal 3 en gardant les références non retenues (lecture de `status()`,
sûre dans `objc2-metal` 0.3.2, par le point de service ou par la soumission) demande de porter
chaque command buffer validé jusqu'à son lecteur, donc une marque `Send` neuve hors de P173 (il
serait tenu à la fois par ses pièces et par la file de suivi), une file bornée de plus, et un point
de service qui la lit même au repos : un `unsafe` pour un gain non mesuré, refusé (DEC-086) ; le
rappel de fin (`addCompletedHandler`) est `unsafe` dans `objc2-metal` 0.3.2 et alloue un bloc par
command buffer ; retarder le rendu d'une époque de plus ne prouve rien (aucune fiche ne lie le
signal d'un command buffer suivant à la fin du précédent) ; écrire P27 « non tenue sous Metal 3 »
laisserait du code sûr atteindre un appel invalide. La voie du suivi ne revient que si
`bench/gpu-soumission` montre que les retenues coûtent plus que le bruit, par un amendement, la
mesure à l'appui.

Les command buffers de Metal 4 ne retiennent rien (par nature) ; ceux de Metal 3 retiennent ce
qu'ils nomment directement (amendement 6). Pour ce que Metal ne tient pas, la
sûreté vient de ce mécanisme, testé sur les quatre réalisations
(`retired_resource_outlives_every_queue`, `kept_tape_after_destroy_is_not_resubmitted`,
`release_refused_while_batch_open`, `epoch_advances_every_service_point_under_load`,
`resubmit_crossing_release_never_frees_early`, `view_keeps_its_resource`,
`heap_kept_while_resource_placed`, `null_descriptor_before_destroy`, `double_retire_is_refused`,
`wrong_device_is_refused`, `kept_batch_after_reopen_is_refused`).

**Pour déboguer.** `gpu.debug.retire_delay_images` retarde le rendu de N images,
`gpu.debug.poison_retired` remplit la mémoire rendue d'un motif reconnaissable avant sa
réutilisation (marque `development`). Cette paire est celle des réglages de débogage de la
suppression différée du moteur étudié (`rhi.md` §6) : la technique est banale et reprise en le
disant. Ce qui s'y ajoute ici : un usage après destruction n'attend pas d'être vu par le motif,
il est **refusé à l'enregistrement et à l'encodage** et nommé (`gpu.use_after_destroy`, avec la
passe et la ressource), et un indice périmé lit une case nulle (§3.7).

### 3.13 Lectures GPU vers processeur (EX-8, T-GPU-6, RHI-F4, CL-13)

`ReadbackRing` : N cases de mémoire `Readback` (en cache du processeur), réservées à la
création, par usage (horodatages, identifiant d'objet au pixel de l'éditeur, taille compactée
d'une structure d'accélération, statistiques, captures). `request` enregistre une copie dans
une bande et rend un ticket ; `try_take(ticket)` rend `Ready(&[u8])`, `NotYet` ou `Lost`,
**sans jamais attendre**. Une case n'est reprise qu'une fois lue ou abandonnée. Toutes les
cases prises : `request` rend `gpu.readback_full`, compté. **Les cases qu'un lot écrit**
(amendement 2, ligne 16) : la frontière doit, à la soumission, noter sur chacune la file et la
valeur de son écrivain. Elle ne les range pas dans une liste du lot, dont la capacité refuserait
un jour un lot légitime (un lot peut écrire dans plusieurs anneaux, et un anneau peut être plus
grand que `gpu.readback.slots` ; un anneau est un objet de la table, créé hors image par
`create_readback_ring(slots, slot_bytes)`, compté dans la limite des tampons
(`gpu.objects.max_buffers` : un anneau est un tampon), l'anneau de l'ouverture étant le premier, et
rendu par `release_readback_ring` seulement quand aucune de ses cases n'est `Writing`, `Written`
ni `Borrowed` (sinon `gpu.readback_in_use`), son rendu suivant l'époque ; amendement 5, ligne 5) : chaque case passée à `Writing` porte un champ « suivante »
qui nomme **l'anneau et la case** suivants (un rang d'anneau de l'appareil et un indice, ou la
marque de fin), et le lot ne garde que la tête de cette chaîne, de même forme. Une case jamais
servie, ou rendue libre, a ce champ à la marque de fin. Tant qu'elle est `Writing`, la case
appartient à ce seul écrivain : écrire ou lire ce champ ne partage rien, sur la ligne de mémoire
que la prise de la case vient de toucher. **L'ordre** : pour chaque case de la chaîne, la
frontière lit d'abord son champ « suivante », **puis** fait passer la case à son état de sortie
(`Written` ou `Dropped` à la soumission ; `Free` quand le lot est jeté ou lâché sans être
soumis, depuis `Writing` ou `WritingDropped`). Lire le champ après ce passage serait faux : dès
qu'elle n'est plus `Writing`, la case peut être empruntée, rendue, puis reprise par un autre lot
qui récrit son champ. **Aucune capacité, aucun refus, aucune mémoire par lot** ; une lecture de
plus par case à la soumission et au jet, non mesurée (`bench/gpu-soumission`). Essai
`readback_chain_across_two_rings_and_a_discarded_batch` : une chaîne sur deux anneaux soumise,
une autre jetée, et une case abandonnée pendant que son lot l'écrit ; chaque case finit dans
l'état attendu, aucune ne reste `Writing`.

**Les anneaux, leur rang, et ce que le point de service en lit** (amendement 8, ligne 6).
- **Le rang d'un anneau est à lui**, pas celui de son tampon dans la table des objets : une table
  des anneaux de `gpu.readback.max_rings` places (§9), réservée à l'ouverture (16 octets par
  place), l'anneau de l'ouverture au rang 0 ; un rang rendu revient avec une génération de plus.
  Table pleine : `create_readback_ring` refuse par `gpu.table_full`, qui nomme la taille et ce
  réglage, avant toute allocation native. Avant, une place par case de la table des objets
  (plus de 130 000 places, plus d'un million sur une grande table, 16 octets chacune) ; le lien
  d'une chaîne ne demandait qu'« un rang d'anneau de l'appareil ».
- **Le point de service ne parcourt rien quand rien n'est abandonné** : un compte atomique des
  cases `Dropped` de l'appareil (monté au passage à `Dropped`, descendu à leur sortie) ; nul, le
  point de service n'en lit qu'un mot ; sinon il ne visite que les anneaux vivants, et dans chacun
  que s'il a un compte non nul de cases `Dropped`. Coût par point de service, donc par image : une
  lecture atomique au repos des abandons (avant : une lecture d'`arc-swap` par place, soit une à
  plusieurs millisecondes du fil de service par image sur une grande table) ; avec des abandons,
  une lecture par anneau vivant et une par case abandonnée.
- **Rendre un anneau dont une case est abandonnée et sa copie finie** : `release_readback_ring`
  fait d'abord passer chaque case `Dropped` dont l'écrivain a fini à `Free` (la même transition
  que le point de service et qu'un nouvel écrivain : la valeur notée lue sur le compteur de sa
  file, puis `Dropped → Free`), puis juge l'anneau ; seules une case `Writing`, `Written`,
  `Borrowed`, ou `Dropped` dont l'écrivain n'a pas fini, le font refuser (`gpu.readback_in_use`).
  Coût, hors image : une lecture de compteur par case abandonnée. Le retrait est pris par une
  comparaison-échange sur le drapeau « fermeture » de l'anneau : deux rendus du même anneau en même
  temps, l'un est refusé (`gpu.stale_handle`), jamais les deux acceptés.
- **Lire une case : les noms de F13.** `readback_slot(index)` donne la case `index` de l'anneau de
  l'ouverture ; `readback_slot_in(ring, index)` celle de l'anneau `ring` ; chacune refuse, dans cet
  ordre, un anneau d'un autre appareil (`gpu.wrong_device`, §10 invariant 7), un anneau rendu ou
  remplacé (`gpu.stale_handle`, la génération comparée sur **la même** lecture de la place, une
  seule lecture d'`arc-swap`), un indice hors de l'anneau (`gpu.out_of_bounds`). L'emprunt s'appelle
  `try_take(slot)` dans la frontière comme dans `t3dd_gpu` (§4) : un seul nom pour la même
  chose ; `try_borrow` n'est plus employé. Aucun appel natif : aucune ligne d'audit de plus (P33 à
  P35 tiennent l'emprunt). Essais `ring_ranks_do_not_follow_the_object_table`,
  `service_point_reads_one_word_without_dropped_slots`,
  `ring_with_a_finished_dropped_slot_is_released`, `readback_slot_of_another_device_is_refused`.

**Lire une mémoire que le GPU écrit, sans faute de mémoire du processeur.** C'est
l'invariant 2 du §10 ; tout ce qui suit est tenu **dans la crate-frontière**.

- **Aucun shader n'écrit la mémoire d'envoi ni de lecture.** La frontière **refuse de créer**
  une vue modifiable (vue d'accès non ordonné de Direct3D 12, descripteur de stockage de
  Vulkan, texture ou tampon à écriture par shader de Metal) sur une allocation de genre
  `Upload` ou `Readback`, **ou sur un tampon marqué « anneau d'envoi », quel que soit son
  genre** (amendement 2, ligne 8), et ne place jamais leur adresse GPU dans la table des ressources
  (`gpu.view_not_allowed`). Une adresse GPU d'envoi n'est donnée qu'aux données poussées et aux
  constantes, et un pipeline dont la réflexion déclare une **écriture** par ces liaisons est
  refusé à sa création (`gpu.pipeline_writes_upload`). Une case de lecture n'est jamais que la
  **destination d'une copie** (ou d'une écriture de marqueur, ci-dessous), jamais une liaison de
  shader. Reste hors de toute garantie un shader qui fabrique une adresse et y écrit : c'est une
  écriture sauvage du GPU, de la même nature qu'un accès hors bornes (§10, « ce qu'aucune
  frontière ne peut garantir ») ; la validation des shaders la cherche en essai (étage 2).
- **Une case de lecture a un état, changé par comparaison et échange** (un mot atomique par
  case) : `Free`, `Writing` (un lot encodé l'écrit), `Written` (ce lot est soumis ; sa file et sa
  valeur sont écrites **avant** le passage à cet état, en écriture « release », et relues
  **après** l'avoir lu, en lecture « acquire »), `Borrowed` (un emprunt de lecture vit),
  `WritingDropped` et `Dropped` (abandonnée par son demandeur alors qu'un lot l'écrit encore,
  avant ou après la soumission de ce lot).
  1. **Encoder une commande qui écrit la case** demande `Free → Writing` ; si la case est dans
     un autre état (empruntée, ou déjà écrite par un lot en cours), la commande est **refusée à
     l'encodage**, sautée et dite (`gpu.readback_in_use`) : la marque « écrivain en attente »
     existe dès l'encodage, avant toute soumission.
  2. **Soumettre** ce lot fait `Writing → Written` (après l'appel natif) ; le **jeter**, ou le
     lâcher sans le soumettre, fait `Writing → Free` (et `WritingDropped → Free`). Dans les deux
     cas, la frontière suit la chaîne des cases du lot et lit le champ « suivante » de chaque case
     **avant** de changer son état (ci-dessus).
  3. **Emprunter** (`try_take` qui rend `Ready`) demande `Written → Borrowed`, et seulement si
     le compteur natif de la file a atteint la valeur notée ; sinon `NotYet`. L'emprunt est un
     `MappedRead<'_>` : sa destruction fait `Borrowed → Free`. Pour que le processeur lise les
     octets écrits et non d'anciens : sous Vulkan, l'encodage fait suivre toute copie vers une
     case de lecture d'une **dépendance mémoire vers l'hôte** (étage hôte, accès « lecture de
     l'hôte », `VK_ACCESS_HOST_READ_BIT`, chapitre de la synchronisation, lu le 2026-11-27), une
     par lot qui contient de telles copies ; puis, avant de rendre l'emprunt, la frontière
     invalide la plage d'une mémoire non cohérente. Cette plage doit commencer à un multiple de
     `nonCoherentAtomSize` et avoir une taille multiple de cette valeur, ou aller jusqu'à la fin
     de la mémoire (VUID-VkMappedMemoryRange-offset-00687 et -size-01390, fiche lue le
     2026-11-27). Ce décalage se compte depuis le début de **l'objet mémoire**, pas du tampon :
     la frontière lit cette valeur à l'ouverture, place l'anneau de lecture dans son tas à un
     décalage lui-même multiple de cette valeur, et chaque case de lecture à un décalage et à une
     taille arrondis au pas `READBACK_SLOT_ALIGNMENT` (le plus grand de cette valeur, de
     l'alignement d'une copie de texture vers un tampon et de la plus grande taille de pixel des
     formats admis, P53) dans l'anneau, si bien que la plage invalidée est la case
     elle-même (au plus un atome de plus par case, en mémoire). Sous Direct3D 12, la visibilité au
     processeur après la fin du GPU sur une mémoire de lecture partagée : **non vérifiée**, lue
     par le lot `d3d12-L1` ; sous Metal, lue (P33 : il suffit que l'écriture soit finie,
     fiche `MTLStorageMode.shared`, amendement 2). Sans elle, ce serait une lecture d'anciens octets,
     pas une faute de sûreté.
  4. **Abandonner** une case (son ticket est jeté sans lecture) : `Writing → WritingDropped`
     (le lot n'est pas encore soumis) ou `Written → Dropped` (il l'est). Soumettre un lot dont
     la case est `WritingDropped` la fait passer à `Dropped` avec sa file et sa valeur ; le
     jeter la fait passer à `Free`. Une case `Borrowed` ne s'abandonne pas : c'est la mort de
     l'emprunt qui la libère.
  5. **Une case abandonnée ne redevient libre qu'une fois son écriture finie sur le GPU** :
     `Dropped → Free` seulement quand le compteur natif de **la file notée** a atteint **la
     valeur notée**, quelle que soit la file du lot suivant. La transition est tentée par
     `service()` à chaque point de service, et par l'encodage d'un nouvel écrivain qui trouve la
     case `Dropped` (il lit le compteur, puis tente `Dropped → Free → Writing`). Tant que
     l'ancienne copie n'est pas finie, la case reste `Dropped` : aucun nouvel écrivain, donc
     aucun emprunt d'une nouvelle valeur pendant que l'ancienne copie écrit encore.

  Les trois transitions passent par le même mot : un emprunt et un écrivain ne peuvent pas
  réussir tous les deux, et aucun ordre entre lectures et écritures atomiques de deux mots
  différents n'est à supposer. Aucune fonction sûre ne rend donc un `&[u8]` d'une case en cours
  de récriture. `t3dd_gpu` ne réutilise d'ailleurs jamais une case avant qu'elle soit lue ou
  abandonnée : les refus sont le filet qui rend les fonctions sûres, pas le chemin ordinaire.
  Essais `readback_borrow_blocks_writer`, `readback_writer_blocks_borrow` et
  `dropped_slot_waits_for_its_writer_on_another_queue` (à fils réels ; la copie abandonnée est
  sur une file, le nouvel écrivain sur une autre qui finit avant).
- **Les lots gardés n'écrivent aucune case de lecture.** Une bande qui contient une commande de
  lecture vers une case ne se garde pas : `keep` la refuse (`gpu.kept_tape_writes_readback`),
  puisque chaque resoumission récrirait la case sans repasser par l'étape 1. Les **marqueurs**
  d'une passe gardée sont écrits par un petit lot propre à l'image, soumis juste avant et juste
  après le lot gardé sur la même file (§3.21), qui suit les règles ordinaires.
- **L'anneau de marqueurs** est une allocation à part : le GPU l'écrit à chaque passe, et le
  processeur n'en fait **jamais** un `&[u8]`. Après une perte de l'appareil, la frontière le
  **recopie par des lectures volatiles, mot par mot**, dans un tampon à nous, et c'est ce tampon
  que lit le rapport de panne. Aucune hypothèse sur l'arrêt du GPU : qu'une écriture tardive
  arrive encore ou non (aucune des trois API ne dit, dans ce qui a été lu, que plus rien ne
  s'exécute après la perte : **non vérifié**), le processeur ne fait que lire des mots, et un
  marqueur incohérent (une fin sans début, un numéro d'image qui recule) se voit et se dit dans
  le rapport. En marche, `gpu.marker.read` passe par une lecture ordinaire : une copie de
  l'anneau vers une case de lecture.
- Sur une mémoire unifiée, la copie vers une case se fait par le GPU et coûte peu ; une
  ressource ordinaire n'est **jamais** lue en direct par le processeur, même visible de lui.

Les usages lents (une capture d'image) passent par un travail de fond de `commandes.md` : la
copie part dans une image, la lecture se fait quand le compteur est atteint, l'écriture du
fichier se fait sur un fil qui peut bloquer, jamais sur un fil de l'image. **Aucune lecture
synchrone n'existe** (contre la lecture directe de pixels qui vide tout, RHI-F4).

### 3.14 Pipelines natifs (EX-7, EX-14, D6, C-3, RHI-F10)

La couche ne compile pas de shader ; elle **crée l'objet natif** à partir des artefacts que
`shaders-et-pipelines.md` lui donne (forme de l'API cible et réflexion), et le garde.

- `create_pipeline(desc)` rend tout de suite un `PipelineId` à l'état `Pending` ; la création
  se fait sur une tâche de fond (bande `Deferred`), ou par le compilateur de Metal 4 sur une
  file de qualité de service que l'on choisit (A4) ; jamais sur un fil de l'image ni pendant
  l'encodage natif. Elle finit `Ready` ou `Failed { error }`, rendu à l'appelant, **jamais
  fatal** ; les pipelines de calcul se créent de même, au chargement (contre le pipeline de
  calcul paresseux, RHI-F10, CL-12).
- **Un enregistrement sur un pipeline non prêt est refusé** à l'enregistrement
  (`gpu.pipeline_not_ready`) ; ce que fait l'appelant (sauter, prendre un pipeline générique)
  est la politique de `shaders-et-pipelines.md`. Rien n'attend.
- **Compteurs** (C-3) : pipelines créés au total, en attente, en échec, et **créés après la
  fin du chargement** ; la fin du chargement est un signal que l'hôte pose
  (`GpuDevice::mark_loading_done`, appelé par la façade quand la scène est prête) ; tout
  pipeline créé ensuite incrémente le compteur et émet `gpu.pipeline.created_after_load`
  (le test bloquant de C-3 le lit).
- **Seuls des artefacts scellés entrent dans le pilote.** Donner au pilote des octets de shader
  invalides est un appel invalide **côté processeur** : sous Vulkan, le code d'un module de
  shader « doit être du SPIR-V valide » et « respecter les règles de validation d'un module »
  (VUID-VkShaderModuleCreateInfo-pCode-08736 et -08737, chapitre des shaders, lu le
  2026-11-27). Sous Direct3D 12, l'empreinte du validateur qu'exige le système n'est pas une
  protection : Microsoft dit qu'elle « n'est pas cryptographiquement forte et n'a jamais été
  une fonction de sécurité », et une valeur de contournement est admise (billets de
  Microsoft sur l'empreinte du validateur et sur le kit Agility 1.615, résultats de recherche,
  pages non ouvertes). Sous Metal, ce qu'une bibliothèque faite à partir d'octets vérifie : non
  vérifié (lot `metal-L2`). La règle de la frontière est donc la même sur les trois API, et sa
  forme est **la moins chère qui la tienne** :
  - **une signature par paquet, une empreinte par artefact.** La chaîne de compilation des
    shaders valide chaque artefact avec le validateur de son API, puis écrit pour chaque paquet
    (un ensemble d'artefacts livrés ensemble) une **table des empreintes** BLAKE3 de ses
    artefacts, et **signe cette table** (Ed25519) avec une clé privée qui ne quitte jamais la
    machine de préparation. La frontière vérifie la signature **une fois par paquet** :
    `verify_package(table, signature)` rend un `VerifiedPackage`, une valeur que seule la
    frontière construit, qui garde la table dont elle vient de vérifier la signature et
    l'empreinte BLAKE3 de ses octets. L'état « paquet vérifié » **est cette valeur**, rangée sous
    l'empreinte des octets de la table signée, jamais sous un nom ou un numéro de paquet que
    l'appelant donnerait : une table forgée sous le nom d'un paquet déjà vérifié a d'autres
    octets, donc une autre empreinte ; sa signature est vérifiée, et refusée. Puis elle
    calcule l'empreinte de chaque artefact **en lisant les octets qu'elle lit de toute façon**
    pour les donner au pilote, et la compare à la table ; tout le reste est refusé à la
    création (`gpu.artifact_unsealed`). Les octets peuvent venir de n'importe où (de `t3dd_io`,
    d'un paquet téléchargé) : sans la clé privée, du code sûr ne fabrique pas un artefact accepté.
  - **ce que chaque artefact exige de l'appareil, dans la table signée.** Le sceau prouve
    qu'un artefact a passé le validateur de son API ; il ne prouve pas que l'appareil ouvert
    porte ce que l'artefact emploie (un shader de mesh, des atomiques de 64 bits, une fonction
    que l'appareil n'a pas, ou qu'il a sans qu'elle ait été activée à l'ouverture). Sous Vulkan,
    c'est un appel invalide : le code d'un module « ne doit déclarer aucune capacité » ni
    « aucune extension SPIR-V » que l'API ne porte pas, et pour chaque capacité ou extension
    déclarée « l'une des exigences correspondantes doit être satisfaite »
    (VUID-VkShaderModuleCreateInfo-pCode-08739, -08740, -08741, -08742, chapitre des shaders, lus
    le 2026-11-27) ; ces exigences, que donne l'annexe « SPIR-V Environment », sont des fonctions
    ou des extensions **activées** à la création de l'appareil. Sous Direct3D 12 (modèle de
    shader, fonctions optionnelles) et sous Metal (famille, version du langage), ce que rend la
    création dans ce cas n'est établi par aucune page lue aujourd'hui (des fils de forum
    rapportent un refus « paramètre incorrect » sous Direct3D 12 : résultats de recherche, non
    retenus comme source) ; les lots `d3d12-L2` et `metal-L2` le relisent. La frontière n'en
    dépend pas : **pour chaque artefact, la table signée porte l'ensemble des capacités qu'il
    exige**, sous les noms de la table des chemins (§3.5). À la vérification du paquet, la
    frontière traduit chaque nom en un bit (un nom qu'elle ne connaît pas est refusé : il exige
    ce qu'elle ne sait pas offrir) ; à la création d'un pipeline, elle compare l'ensemble de
    chaque artefact à l'ensemble **activé à l'ouverture** de cet appareil (inclus dans
    l'ensemble porté, lu au §3.6) : une comparaison d'ensembles de bits par artefact, à la
    création, sur un worker de service, hors de l'image. Ce qui manque est refusé avant tout
    appel natif par `gpu.artifact_needs_unsupported`, qui nomme l'artefact et chaque capacité
    manquante, et dit si elle est absente de l'appareil ou seulement non activée (forçable alors
    par `gpu.path.force`, à la réouverture). La confiance est celle du sceau : la chaîne qui
    valide l'artefact écrit aussi ce qu'il exige (demande à `shaders-et-pipelines.md`, §13.6).
  - **la clé publique n'est pas une valeur que l'on donne à l'exécution** : c'est un réglage de
    **build** (`gpu.shader.trust_key`, prise d'effet « build »), lu par la crate-frontière à la
    compilation du jeu (`option_env!`, sans script de build, DEC-094). Du code sûr du jeu ne
    peut donc ni changer la clé ni signer.
  - **pourquoi une signature et pas une simple empreinte** : une empreinte que l'appelant donne
    avec les octets, du code sûr la recalcule ; seule une signature dont la clé privée est hors
    du processus et dont la clé publique est fixée à la compilation tient la règle « aucune
    fonction sûre ne mène à un comportement indéfini » pour des octets venus de l'appelant.
    L'empreinte suffit, elle, là où il n'existe aucune clé possible : les caches du pilote
    ci-dessous.
  - **coût, en opérations** (non mesuré) : pour un jeu de N artefacts en P paquets, P
    vérifications de signature, P empreintes de tables, N empreintes d'artefacts calculées
    sur des octets déjà lus, et N comparaisons d'ensembles de bits (capacités exigées), réparties sur les workers de service, hors de l'image, au
    chargement et à l'arrivée d'un paquet. Banc annoncé `bench/gpu-sceau-shaders` : temps de
    chargement de N artefacts en P paquets avec et sans le sceau, à 1 et à tous les workers.
  - **la boucle d'un auteur de shaders** (règle n°2, l'éditeur compris) : le rechargement à
    chaud passe par le service de compilation, un processus à part qui détient la clé de
    développement et signe un paquet d'un artefact ; la frontière vérifie une signature et une
    empreinte. La latence ajoutée (signature, écriture, lecture) est **à mesurer** par le même
    banc, cas « rechargement d'un artefact » ; la clé publique de développement est le réglage
    de build des builds de développement, et la clé privée de développement est sur la machine
    de l'auteur : dans un build de développement, du code qui la lirait sur le disque pourrait
    signer (limite déclarée, jamais dans un jeu livré, dont la clé privée n'est pas sur la
    machine du joueur).

  Dépendances (§10) : `ed25519-compact` pour la vérification ; `blake3`, déjà dans la pile du
  dépôt (`[workspace.dependencies]`, `core.md` §10), pour les empreintes. Ce qui est demandé à
  `shaders-et-pipelines.md` (§13.6) : valider, écrire la table (empreintes et capacités exigées), signer hors du jeu, le service de
  compilation de développement ; le mécanisme (format des paquets, rotation des clés) est à lui,
  la règle et le type `SealedArtifact` sont ici.
- **Cache natif** : la couche ouvre le cache de l'API (Vulkan : cache de pipelines, et binaires
  de pipelines KHR quand ils sont lus ; Direct3D 12 : bibliothèque de pipelines ; Metal :
  archives binaires, archive Metal 4 et sérialiseur) et fournit `DriverIdentity` ; la clé,
  l'inventaire et le préchauffage sont à `shaders-et-pipelines.md`. Deux sortes de caches :
  - **les archives préparées hors du jeu**, scellées comme les artefacts (signature par paquet,
    empreinte par archive) ;
  - **le cache que le pilote produit sur la machine du joueur**, **relu au lancement
    suivant** : c'est lui qui évite de recompiler tous les pipelines à chaque lancement, et
    aucune archive préparée ne le remplace, puisqu'il dépend de la carte et du pilote du joueur.
    Il est sûr ainsi : **la frontière est seule à l'écrire et à le relire**. Aucune fonction ne
    lui donne des octets de cache : elle lit et écrit elle-même un fichier qu'elle nomme, sous
    le dossier de cache de l'utilisateur (fait `os.user_cache_dir`, `reglages.md` §3.6), un
    fichier par identité de carte et de pilote. Elle n'y écrit que ce que l'API vient de lui
    rendre (Vulkan : la lecture des données du cache ; Direct3D 12 : la sérialisation de la
    bibliothèque ; Metal : l'écriture de l'archive), précédé d'un en-tête à elle : la
    `DriverIdentity`, la taille et l'empreinte BLAKE3 du contenu ; l'écriture passe par un
    fichier temporaire remplacé d'un coup. À la relecture, un fichier tronqué, une taille ou une
    empreinte fausse, une identité qui ne correspond pas donnent **un cache vide**, jamais un
    appel avec ces octets.
  - **Ce que chaque API exige de ces octets.** Vulkan : les données relues « doivent avoir été
    obtenues d'un appel précédent » de lecture du cache (VUID-VkPipelineCacheCreateInfo-initialDataSize-00769)
    et de la même taille (-00768) ; elles commencent par un en-tête (fabricant, appareil,
    identifiant du cache), et des données « incompatibles avec l'appareil » donnent un cache
    vide ; des données d'en-tête invalides sont « ignorées » (chapitre des pipelines, lu le
    2026-11-27). Ce que l'implémentation vérifie du reste : rien de promis. Direct3D 12 :
    bibliothèque recréée à partir d'une sérialisation du même pilote et du même adaptateur ;
    les erreurs rendues en cas de pilote ou d'adaptateur différents : page non relue
    aujourd'hui, lot `d3d12-L2`. Metal : archive relue d'un fichier ; ce que Metal vérifie :
    non vérifié, lot `metal-L2`.
  - **La limite, dite honnêtement.** L'empreinte protège contre un fichier abîmé, tronqué ou
    venu d'une autre carte ; elle ne protège pas contre un fichier **modifié exprès**, avec son
    empreinte refaite, par un programme qui écrit dans le dossier de cache de l'utilisateur, y
    compris du code du jeu qui le ferait par le système de fichiers au lieu de l'API de la
    frontière. Aucune clé ne peut la fermer (le cache naît sur la machine du joueur). C'est la
    même confiance que celle faite au binaire du jeu et à ses bibliothèques sur le disque, et
    aux caches que les pilotes et le système gardent eux-mêmes sur ce disque. Elle ne passe par
    aucune fonction de la frontière, mais elle sort de la lettre de la règle « aucune fonction
    sûre ne mène à un comportement indéfini ». **Décidé** (DEC-241, question 9 du §13.4) : le
    cache est relu, et cette limite est **déclarée**, comme la confiance faite aux fichiers du jeu
    installé et au dossier de cache de l'utilisateur.
  - **Ce que voit le joueur.** Premier lancement : pas de cache du pilote ; les pipelines
    viennent des archives préparées quand elles correspondent à sa carte, sinon ils se
    compilent **au chargement** (jamais après, C-3), avec la barre de chargement ; le cache est
    écrit à la fin du chargement et à la sortie, sur une tâche de fond. Mise à jour du pilote :
    l'identité change, le cache est vide une fois, les pipelines se recompilent au chargement
    suivant, puis le cache est récrit. Changement de carte (un portable qui passe de la carte
    intégrée à la séparée) : un fichier par identité, les `gpu.pipeline_cache.keep_identities`
    plus récentes sont gardées. Le gain du cache relu (temps de chargement à froid contre à
    chaud) n'est pas mesuré : `bench/pipelines-chargement` le chiffrera.
  Un binaire que l'API refuse retombe sur une compilation, au chargement, comptée (§3.2 P-10).
  La lecture et l'écriture d'un cache natif passent par la fonction F27 de la frontière ; le
  cache est possédé par une seule tâche de fond, qui ne crée aucun pipeline pendant qu'elle
  l'écrit (possession exclusive, `&mut`).
- **Pipelines en morceaux** (T-GPU-13) : la couche expose la capacité et l'objet (Vulkan :
  bibliothèques de pipelines ; Metal 4 : pipeline non spécialisé puis spécialisé, table des
  sorties des attachements ; Direct3D 12 : programmes partiels annoncés, non établis) ;
  l'usage est à `shaders-et-pipelines.md`. Un pipeline fait de morceaux ne se crée qu'à partir de
  morceaux vivants, de cet appareil et compatibles entre eux (P137).
- Pipelines gardés : tous, tant que leur propriétaire ne les rend pas (aucune éviction par
  minuterie, contre SHD-F9) ; leur mémoire se lit par `gpu.pipeline.list`.

### 3.15 Pilotage par le GPU, mesh, noyaux communs (D7, T-GPU-11, T-GPU-12, EX-12, T-EFX-1)

**Une seule opération du moteur, le lot de dessins indirect** (`IndirectBatch`) : un tampon
d'arguments, un tampon de compte écrit par le GPU, un maximum. Trois niveaux, sous le même
nom (R5) ; le moteur ne **dépend** que du premier.

| Niveau | Ce que le GPU décide | Direct3D 12 | Vulkan | Metal |
|--------|----------------------|-------------|--------|-------|
| 1 (partout) | combien de dessins, avec quels arguments | exécution indirecte à compte | dessin indirect à compte ; sans `drawIndirectCount` : dessin indirect multiple jusqu'au maximum, le GPU mettant à zéro les arguments inutiles ; sans dessin multiple : boucle de dessins indirects | tampon de commandes indirectes **encodé par un noyau**, exécuté sur une **plage écrite par le GPU** (A8) ; le noyau d'encodage est un noyau commun (ci-dessous) ; avant chaque encodage, la frontière remet à zéro la plage du tampon que le noyau va écrire et lie le tampon au noyau (F16q de l'annexe du §10) |
| 2 (où le matériel le porte) | en plus : changer de constantes, de tampons, de shader | exécution indirecte avec constantes de racine et tampons (pas de changement de pipeline) | commandes générées EXT (changement de shader permis) | tampon indirect dont chaque commande a son pipeline |
| 3 (module éteint) | lancer des nœuds de travail sans retour au processeur | graphes de travail (`gpu_work_graphs`) | `VK_AMDX_shader_enqueue` en expérience | absent |

**Exécuter le niveau 2** (F16u de l'annexe du §10). Direct3D 12 : exécution indirecte avec une
signature de commandes, sans changement de pipeline, donc **aucun indice de pipeline** : sans
objet. Vulkan : commandes générées, dont la mémoire de prétraitement est demandée à l'appareil et
réservée par la frontière. Metal : tampon indirect dont chaque commande pose son pipeline. Une
liste de pipelines vide est refusée à l'encodage (`gpu.pipeline_list_empty`) : la liste d'une
exécution a donc n ≥ 1 pipelines, et les indices valides vont de 0 à n − 1 (entiers non signés :
aucun indice négatif).

**La borne se fait dans le noyau qui écrit déjà ces indices, sans passe de plus.** La forme des
séquences est propre à chaque API ; elle reste dans la couche, et le renderer ne l'écrit pas
lui-même : il donne au noyau commun des enregistrements neutres, indice de pipeline compris
(demande faite à `renderer.md` pour P3). Sous Vulkan, c'est le noyau commun de compaction d'arguments (`noyaux-L1`), que le
pilotage par le GPU fait déjà tourner entre le tri des visibles et l'exécution, qui écrit les
séquences dans la forme des commandes générées. Sous Metal, c'est le noyau commun d'encodage
du tampon indirect (le même qu'au niveau 1). Chacun lit l'indice choisi par le producteur de la
visibilité et l'écrit **borné** :
- **Vulkan** : un indice i < n passe tel quel ; un indice i ≥ n devient une séquence vide
  (indice 0, valide puisque n ≥ 1, et nombre de sommets et d'instances à zéro). Rien ne se
  dessine avec un autre pipeline ;
- **Metal** : un indice i ≥ n ne produit aucune commande, et la case reste celle que la
  frontière a remise à zéro avant l'encodage (P96).

**Coût** : une comparaison et une sélection par séquence, dans un noyau qui tourne déjà ; aucun
lancement ni aucune barrière de plus par image. Non mesuré ; B-GPU-6, partie niveau 2, le
chiffre. **Voie écartée, par écrit** : un noyau de borne séparé, lancé juste avant l'exécution.
Il ajoutait à chaque image un lancement de calcul et une barrière qui arrête la file avant
l'exécution indirecte, pour ne rien tenir de plus : la même borne se fait gratuitement là où
l'indice est écrit.

**Ce qui tient alors la précondition, et ce qui ne la tient pas** (P144) :
- l'indice écrit est borné par notre noyau, scellé comme tout artefact (§3.14) : un indice faux
  venu des données du jeu (le producteur de la visibilité) n'atteint plus l'API ;
- entre ce noyau et l'exécution, l'ordre est la coupure que le render graph émet déjà, comme pour
  tout argument indirect : une coupure `Stages` oubliée est refusée par le contrôle des accès
  déclarés (P58, DEC-241) ;
- **personne d'autre n'écrit le tampon des séquences** : le render graph le déclare écrit par ce
  seul noyau (en-tête de la bande), et le vérificateur strict refuse en développement toute
  autre écriture déclarée. Mais sur la carte, rien n'empêche un autre shader de l'écrire par une
  vue modifiable ou une adresse qu'il fabrique : c'est la classe « ce que fait la carte ».

P144 est donc **non tenue en production**, comme P50 : limite connue du mainteneur (DEC-241) ;
la borne et le contrôle des accès déclarés réduisent le risque à l'écriture d'un autre shader. Règles de chaque API :
non relues mot à mot aujourd'hui, lots `d3d12-L3`, `vulkan-L3`, `metal-L3`.

Le lancement indirect de calcul existe partout (arguments écrits par le GPU, T-EFX-1).

**Mesh.** Dessin de mesh direct, indirect, indirect à compte ; les **limites se lisent**
(groupes par grille, charge, fils par groupe : §3.2 P-3), jamais supposées. Sur la machine de
mesure (Apple8), le mesh direct existe et le mesh indirect est **écrit et bloqué** avec sa
raison (Apple9 manque, DEC-142) ; il s'allume seul sur un M3. Le choix entre mesh et calcul
plus dessin indirect est à `renderer.md` (P3, B1 de l'étude du rendu).

**Les noyaux communs** (`t3dd_gpu_kernels`, demandée) : des noyaux de calcul écrits une fois
en Slang, que plusieurs systèmes partagent : encodage d'un tampon de commandes indirectes
(Metal, niveau 1), mise à zéro et compaction d'arguments indirects, somme préfixe, **tri par
base stable** dont la clé départage par indice de naissance (le déterminisme des effets,
T-EFX-1), remplissage. Leur forme (entrées, sorties, garanties) est fixée ici ; leur source
et leur compilation attendent `shaders-et-pipelines.md`.

### 3.16 Mémoire de tuile (T-GPU-8, Q-10, P-4, P-5, RHI-F21)

**La capacité `tile_based` se lit**, sur les trois API : Metal, tout GPU Apple (§3.2 P-4) ;
Vulkan, la présence d'un type de mémoire « allouée paresseusement » ; Direct3D 12, le drapeau
« GPU à tuiles » de l'architecture de l'adaptateur (M9 ; des GPU à tuiles tournent sous
Windows, sur les puces ARM), avec le palier des passes de rendu publié à côté
(`gpu.render_pass_tier`, M6). Elle se force par `gpu.tile.mode` (`auto`, `on`, `off`). La documentation d'Apple établit qu'une passe ne laisse
rien en tuile à la suivante (§3.2 P-5) : garder en tuile, c'est **une passe à plusieurs
phases**. La couche offre donc :

- des **cibles transitoires** : sans mémoire sous Metal (dès Apple2, Mac compris), mémoire
  allouée paresseusement et usage « attachement transitoire » sous Vulkan, ressource ordinaire
  rejetée en fin de passe sous Direct3D 12 ;
- une **passe de rendu à phases** (`RenderPassDesc` avec des phases qui partagent les
  attachements, chacune avec ses sorties et ses **lectures locales** de la tuile) : Metal, par
  le mélange programmable, les shaders de tuile et les blocs d'image ; Vulkan, par la relecture
  locale du rendu dynamique (feuille de route 2024, K2) ; Direct3D 12, en phases séparées
  (pas de relecture locale), sans changer l'appelant. Le passage d'une phase à la suivante
  (`next_phase`) est une commande de la bande, encodée par la frontière (F16p de l'annexe du
  §10) : sous Metal, dans la même passe ; sous Vulkan, par les emplacements des attachements
  du rendu dynamique ; sous Direct3D 12, par la fin d'une passe (contenu gardé) et le début de
  la suivante ;
- des actions de chargement et de stockage explicites, dont « rien » et « rejeter » (Metal :
  actions de la passe ; Vulkan : actions du rendu dynamique ; Direct3D 12 : actions de début et
  de fin des passes de rendu, toujours employées, M6).

La décision de fusionner est au render graph ; le gain se mesure (B-GPU-4) ; c'est l'un des
leviers de C-10 sur la machine de mesure, où le moteur étudié ne s'en sert pas (RHI-F21).

### 3.17 Éparse, retour d'échantillonnage, lecture directe vers la carte (T-IO-8, T-IO-9)

P2 lit et publie les **capacités** ; les chemins sont à P4 (`io-et-streaming.md`) et P10.

- **Éparse** : paliers des ressources réservées (Direct3D 12), liaison éparse (Vulkan),
  textures éparses (Apple6) et éparse à placement (Apple8, Metal 4) ; la couche offre la
  ressource réservée et la mise à jour de ses pages (file native : Metal 4 a des mises à jour
  de correspondances de tas sur la file, A2).
- **Retour d'échantillonnage** : Direct3D 12 seul (paliers lus) ; ailleurs, capacité absente,
  dite, et le chemin logiciel de P4 prend le relais.
- **Lecture directe d'un fichier vers une ressource** : la couche définit le côté carte
  (`FileToGpu`, une file de copies dont la source est un fichier : file d'entrée-sortie de
  Metal ; DirectStorage sous Windows, bibliothèque chargée au lancement, jamais liée) ;
  l'interface de lecture unique et son repli (`pread`, io_uring) sont à `t3dd_io` (P4).

### 3.18 Rayons (T-GPU-17, P-11)

Les **structures d'accélération** sont des ressources de la couche (création, construction,
mise à jour, compaction, copie), placées dans les tas comme les autres, avec leurs coupures.
La compaction lit sa taille par l'anneau de lecture, **sans jamais attendre** : le cycle
s'étale sur des images (la structure non compactée sert jusque-là).

**Ce que chaque étape demande à la carte, et ce qui le tient** (lignes P124 à P131 de l'annexe
du §10) :

1. **construire** (F16m) avec, dans la description, « compaction permise » ou « mise à jour
   permise » ; la frontière note sur la structure ses drapeaux de construction, l'empreinte de
   sa géométrie (nombre et genre des géométries, nombre de primitives) et son numéro de
   construction. Une **mise à jour** n'est encodée que sur une structure construite avec
   « mise à jour permise » et de même empreinte de géométrie : une comparaison ;
2. **demander la taille compactée** (F16s) : la frontière encode la requête juste après la
   construction, dans le même lot, avec la barrière entre les deux qu'elle pose elle-même (la
   construction doit être finie quand la requête s'exécute) ; la requête écrit dans un tas de
   requêtes ou un petit tampon **à la frontière** (indice choisi et remis à zéro par elle, comme
   les portées de temps), copié vers une région de l'anneau de lecture qui est à elle. Refusée
   sur une structure construite sans « compaction permise » ;
3. **relever la taille** : au point de service où la valeur du lot est atteinte, la frontière
   lit sa région et note la taille compactée avec le numéro de construction ; jamais
   d'attente ;
4. **créer la destination** : `create_compacted_accel(source)` (F9) prend la taille **notée
   par la frontière** pour la construction courante de la source, jamais une taille donnée par
   l'appelant ; refus `gpu.accel_size_not_ready` si elle n'est pas encore relevée ou si la
   source a été reconstruite depuis ;
5. **copier en compactant ou en clonant** (F16r) : la frontière vérifie que la destination a
   été créée pour cette source et ce numéro de construction (clonage : à la taille de la
   source, connue à sa création, P24), que les deux objets sont vivants, de cet appareil et
   distincts (placés dans un même tas : intervalles disjoints) ; la construction de la source
   est finie, puisque sa taille n'a été relevée qu'une fois son lot atteint ;
6. **remplacer** : la case de la table des structures de bas niveau reçoit l'adresse de la
   structure compactée, écrite par la frontière seule, et la structure d'origine est retirée par
   le rendu en deux temps ci-dessous.

Sous Vulkan, ce sont les règles de la spécification : la source d'une copie compacte « doit
avoir été construite avec » la compaction permise, la destination « doit être au moins aussi
grande que la taille compactée » rapportée par la requête (clonage : que la taille de la
source), les deux mémoires ne se recouvrent pas et sont adossées à de la mémoire
(VUID-VkCopyAccelerationStructureInfoKHR-src-03411, -mode-12419, -mode-12418, -dst-07791,
-buffer-03718, -buffer-03719) ; la requête vise un tas du bon genre, des requêtes non
disponibles et dans le tas, une structure construite avec la compaction permise et construite
avant l'exécution de la requête (fiche `vkCmdWriteAccelerationStructuresPropertiesKHR`, règles
02493, 02494, 04880, 03431, 11684, 03736) : fiches lues le 2026-11-27. Direct3D 12
(informations après construction, copie en mode compaction) et Metal (écriture de la taille
compactée, copie compactante) : règles non relues aujourd'hui, lots `d3d12-L4` et `metal-L4` ;
la même forme les tient, puisque la frontière ne prend aucune taille de l'appelant. Capacités séparées, lues
et forçables : requête de rayons dans un shader, pipeline de rayons (Direct3D 12, Vulkan),
réordonnancement, micro-cartes d'opacité, fonctions d'intersection, profondeur d'instances
(§3.2 P-11), unité dédiée. Le fait « rayons et mesh dans un même pipeline de rendu » est faux
sous Metal (A1, note 6) : le render graph le lit et sépare les passes. Usage : P3c et P10.

**Ce qu'une structure de haut niveau nomme, et ce qui le tient.** Sur les trois API, une
instance d'une structure de haut niveau désigne une structure de bas niveau par une adresse GPU
(Direct3D 12, Vulkan) ou un identifiant GPU (Metal 4), écrits dans un tampon que le processeur
ou un noyau remplit ; la frontière ne peut pas lire ce tampon à chaque image. Le moteur ne
donne donc **jamais** ces adresses aux appelants : une instance porte un **indice** dans la
**table des structures de bas niveau**, tenue par la frontière comme les autres tables, et un
noyau commun (`t3dd_gpu_kernels`) remplace chaque indice par l'adresse juste avant la
construction (par instance : une lecture de 4 octets, une lecture de 8 octets dans la table,
une écriture de 8 octets, sur le GPU). Retirer une structure de bas niveau écrit dans sa case
l'adresse d'une **structure vide** de l'appareil (rendu en deux temps, §3.12 point 6) ; elle
n'est détruite qu'une fois (a) le GPU a atteint le relevé fait après cette écriture, et (b)
**chaque structure de haut niveau vivante a été reconstruite depuis**, ou rendue : la frontière
tient un numéro de construction croissant, la structure de bas niveau note celui de l'écriture
de la case vide, et `release` compare avec la dernière construction de chaque structure de haut
niveau vivante (quelques-unes par appareil : une lecture chacune, hors image). Sous Metal 3, où
la structure de haut niveau reçoit la liste de ses structures de bas niveau à la construction,
le lien est connu : compteur de dépendants de chacune. Essai `blas_kept_until_tlas_rebuilt`.

### 3.19 Plusieurs GPU, allocations exportables, surfaces partagées entre processus (T-GPU-15, T-EDI-1, R8)

- Un `GpuDevice` par GPU ouvert ; plusieurs peuvent vivre ensemble.
- **Allocation exportable** (`ExportableAllocation`) et **compteur partagé** : une mémoire et
  un compteur qu'un autre appareil, ou un autre processus, ouvre de son côté. Direct3D 12 :
  tas partagé (entre adaptateurs si les deux le permettent) et fence partagée par poignée ;
  Vulkan : mémoire et sémaphore externes (descripteur de fichier, poignée) ; Metal : surface
  partagée du système et événement partagé (A3 : un événement partagé synchronise d'autres
  appareils et d'autres processus).
- **Le même mécanisme sert l'éditeur** : l'image du jeu, rendue dans le processus enfant,
  revient à l'éditeur par une surface partagée et un compteur partagé (DEC-207, T-EDI-1).
- **Chaque côté n'avance que son propre compteur**, celui d'une de ses files, qu'il exporte
  (`export_event`, F23) et qu'il signale par ses soumissions (P73). Il **ouvre** le compteur de
  l'autre côté (`import_event`, F23) et ne fait que le lire et l'attendre : un compteur importé
  (`SharedCounter`) n'a aucune fonction de signal, et aucune attente du GPU ne peut le nommer
  (`NativeWait` ne se fait que d'une file de l'appareil). **L'attente d'une valeur étrangère se
  fait par le processeur, jamais par le GPU** : le fil de veille l'arme comme une valeur de ses
  files (`arm_shared`, F19 ; Vulkan : attente de sémaphores à compteur par l'hôte ; Direct3D 12 :
  événement posé sur la fence ouverte ; Metal : notification de l'événement partagé), et la
  passe qui lit la surface partagée n'est soumise qu'une fois la valeur atteinte. Pourquoi : la
  frontière ne connaît pas les valeurs que l'autre processus a signalées ou signalera ; une
  attente du GPU vers une valeur qui ne viendra pas (l'autre processus arrêté) bloquerait la file
  de l'éditeur, et sous Vulkan la valeur attendue par une soumission doit rester dans l'écart
  permis des valeurs du sémaphore (VUID-VkSubmitInfo2-semaphore-03884, lu), que l'autre côté fait
  bouger sans nous. Les règles de l'attente par l'hôte d'un sémaphore importé : non relues mot à
  mot aujourd'hui, lot `gpu-L9`. **Coût** : au plus un réveil du fil de veille entre la fin de
  l'image du jeu et la soumission de la passe de l'éditeur qui la lit, non mesuré ; la ligne
  « surfaces partagées » de la table des chemins le mesure en P3b.
- **Un anneau de surfaces partagées, pas une seule.** Le côté qui crée et exporte les surfaces
  (le jeu) fixe la taille de l'anneau par son réglage `gpu.shared.images`, et l'envoie à l'autre
  côté avec les poignées : l'éditeur prend cette taille, jamais la sienne, après l'avoir
  comparée aux bornes du réglage (hors bornes : refus `gpu.shared.bad_message`), et le réglage
  n'a d'effet que du côté qui exporte. Le jeu rend dans l'une des surfaces de l'anneau ; sa soumission rend une valeur de son compteur
  (jamais choisie par l'appelant, P73), et il envoie à l'éditeur, par le canal de l'éditeur
  (DEC-207), le numéro de la surface et cette valeur. L'éditeur montre la surface une fois la
  valeur atteinte ; quand il n'en a plus besoin, il renvoie au jeu la valeur que **sa** dernière
  soumission qui la lit a rendue, ce qui la rend au jeu. Le jeu ne récrit une surface qu'après
  avoir vu, par son fil de veille, le compteur de l'éditeur atteindre cette valeur ; sinon il
  prend une autre surface libre de l'anneau. **La décision se prend au début de l'image**, avec
  la prise des réserves (§3.10) : une lecture des valeurs publiées par le fil de veille par
  surface de l'anneau (compte d'opérations, non mesuré ; `bench/gpu-enregistrement` le chiffre). Si aucune n'est libre, le jeu **ne rend pas** l'image pour l'éditeur (rien
  n'est enregistré ni soumis, aucun travail perdu, aucune image de plus en mémoire), garde sa
  dernière surface envoyée telle qu'elle est, et le compte (`gpu.shared.skipped`) : il n'attend
  jamais l'éditeur, et ne récrit jamais une surface que l'éditeur montre.
  **Ce que chaque côté vérifie de l'autre**, à chaque message reçu par le canal : un numéro de
  surface dans l'anneau ; une valeur qui ne recule pas par rapport à la dernière reçue de ce
  côté ; une surface rendue qui était bien prêtée (le jeu tient l'état de chaque surface :
  libre, écrite, prêtée). Un message faux est refusé par son nom (`gpu.shared.bad_message`),
  compté, et ignoré : la surface reste prêtée, donc jamais récrite. Ce qu'aucun côté ne peut
  vérifier : que la valeur reçue soit bien celle de la dernière soumission de l'autre côté qui
  lit la surface. Une valeur trop haute ne fait que garder la surface prêtée ; une valeur trop
  basse ferait récrire une surface encore montrée. Cela repose sur la confiance entre deux
  processus du même moteur, dont l'un a lancé l'autre (DEC-207), et c'est dit dans P148.
  **Fin de l'anneau** : quand le canal de l'éditeur se ferme, les surfaces prêtées ne sont plus
  récrites ; l'anneau entier passe à la file de retrait du jeu, et un nouvel éditeur reçoit un
  anneau neuf. Un compteur importé abandonné (`SharedCounter` détruit) est retiré par le fil de
  veille lui-même, à son réveil suivant, par sa génération, et c'est ce fil qui ferme sa poignée,
  une fois le compteur sorti de son attente : aucune attente en cours ne vise une poignée fermée.
  Ainsi **la surface que l'éditeur montre n'est jamais récrite pendant qu'il la montre**, sans
  copie. L'autre processus arrêté : la valeur n'arrive pas, l'éditeur continue de montrer la
  dernière surface reçue, que le jeu ne peut plus récrire puisque l'éditeur ne l'a pas rendue,
  et le dit (`gpu.shared.stalled`, après `gpu.watch.hang_ms`). Mémoire : une image par surface
  de l'anneau.
- **Le passage de la surface partagée d'un processus à l'autre** est posé par la frontière à
  chaque passage, à partir du protocole des deux compteurs : sous Vulkan, transfert de propriété
  vers et depuis la famille de files « externe » ; sous Direct3D 12, l'état commun ; sous Metal,
  rien de plus que l'attente (règles non relues aujourd'hui, lots `gpu-L9` et `vulkan-L4` ;
  P148).
- **Un seul usage écrit pour un second GPU** (DEC-158) : un module éteint par défaut décharge
  une tâche de calcul peu couplée (par le répartiteur, §3.22) sur le second appareil, résultat
  copié par une allocation exportable. **Jamais d'images alternées** (T-NON-8).
- Bloqué et visible sans second GPU (B-GPU-10).

### 3.20 Surfaces de présentation : la part de la carte graphique (Q-6, CL-5, EX-5, EX-15)

`GpuSurface` est l'objet natif d'affichage (couche Metal, chaîne d'images Vulkan, chaîne
d'échange DXGI), créé à partir d'une **fenêtre que la surface garde en vie** (ci-dessous), ou à
partir des images d'un runtime XR ou du compositeur de visionOS (vues au pluriel, T-XR-1,
T-XR-2). La **politique** (mode, rythme, images en vol, limiteur, HDR choisi) est à
`presentation.md`.

**La surface ne peut pas survivre à sa fenêtre, par construction.** `create_surface` ne prend
pas des poignées empruntées : il prend un objet `SurfaceWindow` (un trait objet qui donne les
poignées de fenêtre et d'écran de `raw-window-handle` 0.6), **possédé par la surface** tant
qu'elle vit. `presentation.md` y met sa fenêtre, ou un objet de sa fenêtre qui la garde en
vie (demande au §13.6). La fenêtre native ne peut donc être détruite qu'après la surface : ce
n'est plus un contrat écrit, c'est la possession, que le compilateur vérifie. Les poignées
natives ne sont lues par la frontière que pendant les appels où l'objet est prêté. **Ce que la
possession ne couvre pas** : un système qui retire lui-même la fenêtre native (Android, quand
l'application passe en arrière-plan ; `raw-window-handle` rend alors une poignée
« indisponible »). Dans ce cas la surface est **détruite** par `presentation.md` dès l'avis du
système, avant de rendre la main, et **recréée** quand la fenêtre revient ; un appel sur une
surface dont la poignée est indisponible est refusé (`gpu.surface.window_unavailable`), jamais
exécuté.

La couche offre :

- les formats, espaces de couleur (SDR, scRGB ou EDR, PQ, HLG) et modes que l'API annonce ;
  **les métadonnées HDR suivent l'espace** (amendement 8, ligne 11) : `configure` qui change
  l'espace de couleur ou la plage étendue **retire** les métadonnées posées avant (sous Metal,
  `setEDRMetadata(None)`, sûre ; le défaut d'Apple est nul, « le système n'applique aucune
  adaptation de tonalité », fiche `edrMetadata` de `CAMetalLayer`, lue le 2026-11-29), avant de
  poser l'espace neuf : des métadonnées HDR10 ne restent jamais sur un espace qu'elles ne décrivent
  pas, l'état que P112 refuse déjà à `set_hdr_metadata`. L'appelant les redonne pour l'espace neuf.
  Coût : un message par changement d'espace, hors image ; et, sur un espace sans métadonnées, la
  passe d'adaptation de tonalité du système en moins (« elle demande beaucoup de mémoire et de
  travail de la carte », même fiche). Vulkan et Direct3D 12 : même règle (les métadonnées de la
  chaîne sont reposées ou retirées à chaque changement d'espace), à leurs lots `*-L4`. Essai
  `color_space_change_clears_hdr_metadata` ;
- `acquire(timeout)` : sans attente là où l'API le permet (Vulkan : délai nul ; DXGI : objet
  d'attente déjà signalé), à délai borné sous Metal, où l'acquisition attend (§3.2 P-12) ;
  **jamais pendant l'encodage natif ni le rendu** : l'image se rend dans une **image de sortie du
  moteur**, et `present(output)` la fait entrer dans l'image acquise, en une petite soumission
  à part, au dernier moment, sur le fil que `presentation.md` choisit. Trois chemins, choisis
  par `gpu.surface.final_copy` :
  - `compose` : une **passe de rendu** dont l'image acquise est la cible, qui lit l'image de
    sortie et applique la passe finale que `presentation.md` décrit (tonalité, espace,
    transfert, interface) ; demande un shader ; sous Metal, la couche reste en **cible de rendu
    seule** (`framebufferOnly` vrai, son réglage le plus rapide, A12) ;
  - `copy` : une **copie** de l'image de sortie dans l'image acquise, sans shader. Sous Metal,
    elle exige la couche réglée avec `framebufferOnly` faux, ce qu'Apple dit coûter (A12), et
    une image de sortie au **même format de pixels** et au même nombre d'échantillons que la
    couche (A12) : `create_surface` règle la couche ainsi et crée l'image de sortie au format de
    la couche quand ce chemin est choisi. Sous Vulkan, l'usage « destination de transfert »
    doit figurer dans les usages permis de la surface, lus et demandés à la création ; sous
    Direct3D 12, la copie dans une image de la chaîne d'échange : à vérifier par le lot
    Direct3D 12 (non relu aujourd'hui) ; un chemin refusé par la surface le dit
    (`gpu.surface.copy_unsupported`) et `auto` prend `compose` ;
  - `direct` : rendre dans l'image acquise elle-même, là où l'acquisition n'attend pas
    (Vulkan, DXGI) ;
  `auto` prend `compose` quand `present` reçoit une passe finale, `copy` sinon (le premier
  aperçu, la mire), et `direct` là où l'acquisition ne peut pas attendre et où la présentation
  le demande. Le coût de chacun se mesure (`bench/gpu-presentation-copie` : `compose` contre
  `copy` avec `framebufferOnly` faux, à la résolution native).
  **Une image acquise qui n'est pas présentée est tenue, jamais rendue par un appel non lu ni
  présentée avec un contenu faux.** Cela n'arrive pas pour une image sautée faute de réserve,
  qui n'acquiert rien (§3.10) ; cela arrive en chemin `direct`, où l'image est acquise avant le
  rendu, si une soumission de l'image est refusée (`gpu.layout_mismatch`, appareil perdu), et sur
  tout chemin si `present` est refusé **par la frontière, avant l'appel natif** (génération de
  la surface, disposition, perte déjà lue) : l'image est alors encore à nous. L'image est alors **tenue** par sa surface, et l'image
  suivante la reprend au lieu d'en acquérir une autre ; l'abandon d'un `SurfaceImage` sans
  `present` (sa destruction, en Rust sûr) la remet dans cette case. Par API :
  - Vulkan : l'image reste acquise, avec son sémaphore d'acquisition, dont le signal reste en
    attente ; ce sémaphore n'est pas réemployé pour une acquisition tant que la première
    soumission qui rend dans l'image ne l'a pas attendu (une acquisition exige un sémaphore « non
    signalé » et « sans opération de signal ou d'attente en attente »,
    VUID-vkAcquireNextImageKHR-semaphore-01286 et -01779, fiche lue le 2026-11-27). La frontière
    note sur l'image tenue si l'attente de ce sémaphore a déjà été **soumise** (une partie de
    l'image envoyée avant le refus) : l'image suivante ne la pose que si elle ne l'a pas été,
    jamais deux fois ; sinon l'ordre est celui de la file qui l'a attendu, et, si l'image suivante
    rend sur une autre file, une attente du compteur de cette file. Les refus de la frontière se
    font **avant** la soumission qui signale le sémaphore de fin de rendu : une image tenue n'a
    jamais ce sémaphore signalé sans attente, et il peut servir à l'image suivante ; seule une
    perte de l'appareil sépare cette soumission de l'appel, et toute soumission est alors refusée.
    Aucune extension de libération
    d'image sans présentation n'est employée ;
  - Direct3D 12 : le tampon arrière courant reste le courant tant que rien n'est présenté, et
    l'attente de l'objet de latence n'est pas refaite pour l'image tenue (règles non relues
    aujourd'hui, lot `d3d12-L1`) ;
  - Metal : même règle, le drawable est gardé et repris ; ce que Metal ferait d'un drawable
    relâché sans présentation n'est pas vérifié, et le design ne s'en sert pas (lot `metal-L1`).

  **Une image que l'API a reçue n'est jamais tenue, ni présentée de nouveau.** Une fois l'appel
  natif de présentation fait, l'image n'est plus à nous, quel que soit son résultat :
  - Vulkan : une présentation rejetée par le moteur de présentation (chaîne périmée, surface
    perdue, perte du plein écran exclusif, file de temps pleine) « est quand même considérée
    comme mise en file » : ses attentes s'exécutent et l'image est relâchée ; une image présentée
    « ne doit pas être employée de nouveau avant d'avoir été réacquise » (fiche
    `vkQueuePresentKHR`, lue le 2026-11-27), et présenter une image non acquise est un appel
    invalide (VUID-VkPresentInfoKHR-pImageIndices-01430, lue). Sur un manque de mémoire, la
    fiche dit seulement que l'état des ressources n'est pas changé, sans dire que l'image reste
    acquise : la voie prudente est prise. L'image passe à l'état **perdue** : elle sort du compte
    des images prises à l'appel, n'est plus jamais présentée, et aucune acquisition neuve ne se
    fait sur cette chaîne, qui est recréée ; le sémaphore de fin de rendu que cette présentation
    devait attendre est **vidé** puis rendu, comme le dit le cycle de vie ci-dessous ;
  - Direct3D 12 : ce que devient le tampon arrière quand la présentation échoue : non vérifié,
    lot `d3d12-L1` ; voie prudente : il n'est pas présenté de nouveau, et la chaîne est recréée
    (ou l'appareil rouvert sur une perte) ;
  - Metal : une fois le command buffer qui présente le drawable engagé, le drawable est au
    système ; ce qui se passe sur une erreur : non vérifié, lot `metal-L1` ; même voie prudente.

  Dans les trois cas, la chaîne est marquée à recréer (hors de l'image), ou l'appareil perdu suit
  sa politique (§3.21). **Ce que voit le joueur** : l'image rejetée peut s'afficher ou non, selon
  le moteur de présentation ; l'image suivante vient d'une acquisition neuve, sur la chaîne
  recréée ; l'écran garde la dernière image présentée entre les deux. Tenu par la possession :
  `present` consomme le `SurfaceImage`, et après l'appel natif la frontière ne le remet jamais
  dans la case « tenue » (P153). Essai `rejected_present_image_is_never_presented_again`.

  Le compte des images acquises (P86) compte l'image tenue : il ne grandit pas d'une image
  manquée à l'autre. **Ce que voit le joueur** : l'image précédente une période de plus, jamais
  l'ancien contenu de l'image tenue, qui n'est présentée qu'après avoir été rendue en entier par
  l'image suivante. À la recréation de la chaîne, l'image tenue sort du compte et part avec
  l'ancienne chaîne, comme le dit le cycle de vie ci-dessous. Ligne P150 de l'annexe du §10 ;
  essai `unpresented_image_is_held_and_reused`.

  **Ce qui vient du moteur étudié, et ce qui est ajouté.** Rendre dans une image intermédiaire
  puis la copier dans l'image de la chaîne au dernier moment est ce que fait le backend Vulkan
  du moteur étudié par défaut (`rhi.md` §6, « Vulkan : présentation ») : la technique est
  reprise en le disant. Ce design la **généralise à Metal**, où l'acquisition attend et où ce
  moteur acquiert l'image sur le fil qui encode (CL-5), y ajoute la passe finale composée au
  lieu d'une simple copie, et choisit le chemin par mesure ;
- les **horodatages** de présentation que l'API rapporte (Metal : heure de présentation d'une
  image ; DXGI : statistiques d'images et objet d'attente ; Vulkan : identifiants et attente de
  présentation, horloge de présentation quand les extensions sont lues), ramenés à l'horloge
  monotone du moteur : `presentation.md` en fait son `PresentationClock` (`frame.md`) ;
- les **comptes** : acquisitions manquées ou expirées, présentations rejetées, surface perdue
  (EX-15 de la spec de présentation) ;
- la recréation sur changement de taille ou d'écran, sur chaîne périmée ou après une image
  perdue, **toujours permise**, et le cycle de vie complet d'une image de la chaîne, qui suit.

  **Le cycle de vie d'une image de la chaîne.** Chaque surface tient, par image, un état, et un
  seul compte : celui des images **prises** (P86). Chaque état a sa sortie et ce qui la fait :

  | État | On y entre par | Compte des prises | On en sort par, et ce qui la fait |
  |------|----------------|:-----------------:|-----------------------------------|
  | au système | le départ ; un appel natif de présentation réussi, ou rejeté « mis en file » (Vulkan) : la valeur de la dernière soumission qui a employé l'image est notée sur la chaîne | non compté | `acquire` réussi → prise (+1) ; recréation → retirée |
  | prise | `acquire` | compté | appel natif de présentation réussi ou rejeté « mis en file » → au système (−1) ; appel natif en manque de mémoire (Vulkan) ou échec de présentation (Direct3D 12, Metal) → perdue (−1) ; refus de la frontière avant l'appel, ou abandon du `SurfaceImage` → tenue ; recréation → retirée (−1) |
  | tenue | refus avant l'appel ; abandon sans `present` | compté | reprise par l'image suivante → prise ; recréation → retirée (−1) |
  | perdue | appel natif en manque de mémoire (Vulkan) ; échec de présentation (Direct3D 12, Metal, voie prudente) | sort du compte à l'appel (−1) | recréation demandée tout de suite → retirée |
  | retirée | recréation | non compté | rendue avec l'ancienne chaîne, par le point de service, quand ses conditions sont remplies (ci-dessous) |

  Aucun état ne garde donc une image comptée sans sortie : une image tenue ou perdue n'empêche
  jamais une recréation, et une recréation ne compte plus les images de l'ancienne chaîne. Un
  `SurfaceImage` d'une chaîne retirée, présenté ou abandonné ensuite, est refusé par sa
  génération et reste **retiré** : il n'est jamais tenu ni présenté.

  **Recréer, sur quel fil, sans attente.** La recréation se fait sur le **fil de présentation**
  que `presentation.md` déclare à l'ordonnanceur (§13.6), entre deux présentations, jamais sur
  un worker de frame ni dans l'encodage : une `GpuSurface` n'est pas `Sync` et ses méthodes
  prennent `&mut self`. Sous Vulkan, la chaîne neuve est créée avec l'ancienne en « ancienne
  chaîne » : l'ancienne est alors **retirée**, ses images non prises peuvent être libérées par
  l'implémentation, et ses images prises pourraient encore être présentées (fiche
  `VkSwapchainCreateInfoKHR`, lue le 2026-11-27) ; ce design ne présente plus aucune image d'une
  chaîne retirée. L'ancienne chaîne, ses images et ses sémaphores passent à la **file de
  retrait** (§3.12) ; la création de la chaîne neuve n'attend rien d'elle. La file de retrait
  applique la règle des époques du §3.12 : une image de l'ancienne chaîne encore nommée par un lot
  ouvert (chemin `direct`) n'est pas rendue avant que ce lot soit soumis ou jeté. Direct3D 12
  (redimensionner ou recréer la chaîne d'échange une fois les références aux tampons arrière
  rendues) et Metal (taille de la couche, drawables relâchés) : règles non relues aujourd'hui,
  lots `d3d12-L1` et `metal-L1` ; voie prudente : la même file de retrait, la même règle de
  rendu. **Ce que voit le joueur** pendant la recréation : la dernière image affichée. Aucune
  attente sur le chemin de l'image : en chemins `compose` et `copy`, l'image se rend dans
  l'image de sortie du moteur et sa présentation est sautée et comptée (compte des présentations
  sautées de la surface) tant que la chaîne neuve
  n'est pas prête ; en chemin `direct`, l'image dont l'acquisition tombe pendant la recréation
  est sautée au début de l'image, comme une image sans réserve (§3.10), sans rien prendre.

  **Rendre l'ancienne chaîne, toujours.** Le point de service la rend (F11) quand deux
  conditions sont remplies, et aucune ne dépend du compte des prises :
  1. **tous les usages soumis de ses images sont finis** : la valeur notée de la dernière
     soumission qui a employé chacune est atteinte. Vulkan : « tous les usages des images
     présentables prises de la chaîne doivent avoir fini de s'exécuter » avant sa destruction
     (VUID-vkDestroySwapchainKHR-swapchain-01282, lue le 2026-11-27) ;
  2. **ses sémaphores sont vidés, choisis au rendu de la chaîne, pas à sa recréation.** Chaque
     sémaphore de la chaîne porte deux notes que la frontière pose : « signal en attente »
     (acquisition faite, ou soumission qui le signale envoyée) et « attente soumise ». Ce sont
     des mots atomiques séquentiellement cohérents. Une note de soumission est écrite par
     `SubmitTask` après l'appel natif et **avant la fermeture du jeton d'époque** de son lot,
     comme la valeur soumise (§3.12 point 3, entrelacement « clôture d'une époque contre
     fermeture d'un jeton ») ; une note d'acquisition ou de présentation est écrite sur le fil de
     présentation **avant** qu'il remette l'ancienne chaîne à la file de retrait (marque, compteur
     de retraits, époque, dans cet ordre), et aucune acquisition ni présentation ne vise plus
     ensuite une chaîne retirée. Le point de service ne lit les notes qu'après avoir vu closes
     les époques de ce retrait : il voit donc toutes les notes écrites. Le choix se
     fait quand la règle des époques est résolue, donc quand **chaque lot qui nommait une image de
     la chaîne est soumis ou jeté** : sont à vider tous les sémaphores dont le signal est en attente
     et dont l'attente n'a pas été soumise, chacun une fois. Cela prend celui d'une image tenue
     jamais attendue, celui d'une image **prise par un lot jeté après la recréation** (chemin
     `direct`), et celui de fin de rendu d'une image perdue ; un sémaphore déjà attendu n'y est
     jamais, il n'est donc jamais attendu deux fois. La fiche de destruction d'un sémaphore n'exige
     que la fin des soumissions qui le nomment (VUID-vkDestroySemaphore-semaphore-05149, lue le
     2026-11-27), et ne dit rien d'un signal venu d'une acquisition, encore en attente : non
     vérifié, et la voie prudente est prise. La frontière soumet **un envoi vide qui n'attend que
     ces sémaphores** (aucun command buffer), sur la file qui présente, par le jeton de soumission
     (§3.11) ; quand sa valeur est atteinte, chaque sémaphore n'a plus aucune opération en
     attente, et il est détruit avec la chaîne. Rien à vider : pas d'envoi. Ces sémaphores ne sont
     jamais réemployés. Direct3D 12 et Metal n'ont pas de sémaphores de chaîne : seule la première
     condition s'y applique.

  **Après une perte de l'appareil**, la première condition n'arrive jamais et l'envoi vide est
  refusé, comme toute soumission : l'ancienne chaîne et ses sémaphores suivent alors la règle
  générale, gardés et rendus à la destruction de l'appareil (§10, entrelacement « perte de
  l'appareil contre rendu », et ce qui n'est pas fermé, point 1).

  **Coût** : au plus un envoi vide par chaîne rendue, et une comparaison de valeur par image au point de
  service ; sur le chemin de l'image, une écriture de note par sémaphore soumis, dans `SubmitTask`
  (compte d'opérations, non mesuré ; `bench/gpu-soumission` le chiffre), et rien d'autre. Essai
  `swapchain_always_recreates_and_old_chain_is_released` (backend de référence et Vulkan sous
  lavapipe : une image tenue jamais attendue, une image perdue, une image prise en chemin
  `direct` par un lot jeté après la recréation ; la chaîne
  neuve présente, aucune attente sur un worker de frame, l'ancienne chaîne et ses sémaphores
  sont rendus, aucune image comptée ne reste) ;
- **ce que `presentation.md` demande, et ce que la couche offre** (amendement 1 : ses dix
  demandes, §13.6 de ce design-là). La politique (quand acquérir, quel mode, quelle heure
  viser) reste à `presentation.md` ; la couche offre le moyen et en tient la sûreté :
  1. **acceptée : la surface passe d'un fil à l'autre.** `GpuSurface` est `Send`, et reste non
     `Sync`. Sous Apple, ce qui touche la couche d'affichage (sa création attachée à la vue, sa
     taille, son échelle, et le lien d'affichage) demande **le fil principal**, et la frontière
     prend un `MainThreadMarker` d'`objc2` (une valeur qui n'existe que sur le fil principal : « rend
     `None` si le fil courant n'est pas le fil principal », fiche docs.rs d'`objc2` 0.6.5, lue le
     2026-11-27 ; P154). Quels appels de la couche Apple l'exigent vraiment : non vérifié, lot
     `metal-L1`, et la voie prudente met sur le fil principal tous ceux-là. **Recréation en deux
     temps** : `resize_layer(extent, main)` sur le fil principal, puis `recreate` de la chaîne
     sur le fil de présentation (cycle de vie ci-dessus). Hors d'Apple : aucun marqueur.
     **Le marqueur dans l'API de `t3dd_gpu`** : `t3dd_gpu` ne nomme aucun type d'Apple. Il offre
     `MainThreadToken`, un type à lui, ni `Send` ni `Sync`, présent sur toutes les plateformes
     (DEC-117 : aucune option propre à une plateforme). `MainThreadToken::new()` rend `Some` sur
     le fil principal sous Apple (la réalisation Metal le demande à la frontière, qui pose la
     question à `objc2`), et toujours `Some` ailleurs. La frontière ne se fie pas à ce jeton :
     elle refait elle-même `MainThreadMarker::new()` à chaque appel concerné, et refuse par son
     nom (`gpu.not_main_thread`) s'il rend `None` ;

     **La poignée de fenêtre que reçoit la frontière Metal.** La frontière ne prend jamais une
     poignée brute : elle prend une `WindowHandle<'_>` empruntée de `raw-window-handle` 0.6.2,
     pour la seule durée de l'appel. Construire une telle poignée depuis une valeur brute est
     **marqué `unsafe` par la crate elle-même** (`pub unsafe fn borrow_raw(raw: RawWindowHandle)
     -> Self`), et la crate garantit que « tous les pointeurs de ce type sont valides, et non
     pendants, pour la durée de vie de la poignée » (fiche `WindowHandle` de docs.rs, lue le
     2026-11-27). Du code sûr ne peut donc pas lui donner un pointeur inventé. `t3dd_gpu` la tire
     du `SurfaceWindow` que la surface possède (`HasWindowHandle::window_handle()`), et une poignée
     « indisponible » rend `gpu.surface.window_unavailable`.
     - Sous macOS, seule la sorte AppKit est acceptée : un pointeur vers un `NSView`, que la crate
       dit accessible « seulement depuis le fil principal » (fiche `AppKitWindowHandle`, lue).
     - Sous iOS, iPadOS, tvOS et visionOS (ces deux derniers depuis l'amendement 7, DEC-252),
       seule la sorte UIKit est acceptée : un pointeur vers un `UIView`, même règle (fiche
       `UiKitWindowHandle`, lue), avec la même attache en sous-couche ; les quatre systèmes
       prennent le même code (`cfg` des systèmes d'Apple autres que macOS).
     - Toute autre sorte est refusée par son nom (`gpu.surface.window_kind_unsupported`, avec la
       sorte reçue), avant tout message.
     - **L'attache de la couche à la vue** se fait sur le fil principal (P154 ; `NSView` et `UIView`
       sont déclarées `@MainActor`, fiches lues le 2026-11-27), **par les liaisons sûres des deux
       bibliothèques de vues** : `objc2-app-kit` 0.3.2 sous AppKit (amendement 5, ligne 9) et
       `objc2-ui-kit` 0.3.2 sous UIKit (amendement 7 : `UIView` y est une classe réservée au fil
       principal, et `layer` y est une méthode sûre, source généré lu sur docs.rs le 2026-11-29).
       Avant tout autre message, la frontière vérifie la classe de la vue par une conversion typée,
       sûre (`downcast_ref` d'`objc2` vers `NSView` ou `UIView`) ; seule reste `unsafe` la
       conversion du pointeur de la poignée en référence (P169). Puis, **sans jamais toucher la couche de la vue reçue** (amendement 2,
       ligne 17 ; P170) :
       - **sous AppKit**, la frontière crée **sa propre vue fille**, qui héberge la couche de
         Metal. La procédure, sur le fil principal, une fois à la création de la surface :
         1. lire `bounds` de la vue reçue ; créer la vue fille (`NSView`, initialisée à ce
            cadre : sa taille de départ est celle de la vue reçue) ;
         2. sur cette vue neuve, dont `wantsLayer` vaut faux (« la valeur par défaut est faux »,
            fiche `NSView.wantsLayer`), poser `layer` à la `CAMetalLayer` **d'abord**, puis
            `wantsLayer` à vrai (« l'ordre est crucial », même fiche) ;
         3. poser son masque de redimensionnement à « largeur et hauteur variables » : AppKit
            la redimensionne avec la vue reçue (`autoresizingMask` et
            `resize(withOldSuperviewSize:)`, fiche lue), tant que la vue reçue garde
            `autoresizesSubviews` à vrai (sa valeur par défaut) ; comme la frontière ne le
            garantit pas, `resize_layer` repose aussi le cadre de la vue fille à celui de la vue
            reçue, sur le fil principal, à chaque changement de taille (rien par image), avec
            la taille en pixels de la couche (`drawableSize`) ;
         4. l'ajouter par `addSubview(_:positioned:relativeTo:)` avec « en dessous » et sans vue
            de référence : elle passe **sous toutes les sous-vues déjà là** (« si l'autre vue
            est nulle, la vue est ajoutée en dessous de toutes ses nouvelles sœurs », fiche lue).
            Elle ne cache donc rien. Le test des clics rend la vue la plus profonde qui contient
            le point (`hitTest(_:)`, fiche lue) ; que, entre deux sœurs, il essaie d'abord celle
            posée au-dessus n'est pas écrit dans la fiche lue (non vérifié, §13.3) : l'essai
            `child_view_stays_under_existing_subviews` montre qu'aucun clic destiné à une autre
            vue ne lui arrive. Un clic sur une
            zone qu'elle seule couvre remonte à la vue reçue, qui devient son répondeur suivant
            (même fiche) : le comportement par défaut d'un répondeur est de passer l'événement
            le long de la chaîne (fiche `NSView`, lue) ;
         5. à la destruction de la surface, `removeFromSuperview()` (la vue mère la rend, fiche
            `addSubview`), sur le fil principal.

         **Coût** : une vue de plus dans la hiérarchie, créée une fois ; rien par image. Son
         effet sur la composition et sur la latence de présentation n'est écrit nulle part (non
         vérifié, §13.3) : `bench/gpu-presentation-copie` le mesure, vue fille contre couche
         posée sur la vue reçue dans un essai de comparaison. **Ce que voit l'éditeur** dans sa
         hiérarchie : une sous-vue de plus sous la vue reçue, la première de ses sous-vues
         (`subviews[0]`), à la taille de la vue. Cette voie couvre **la vue déjà adossée à une
         couche** : `winit` 0.30.13, la bibliothèque retenue par `presentation.md`, pose
         `wantsLayer` à vrai sur sa vue de contenu, sans lui donner de couche
         (`src/platform_impl/macos/window_delegate.rs`, code lu le 2026-11-27) : c'est une vue
         adossée, pas une vue qui héberge. La voie écartée, faire de la vue reçue elle-même la
         vue qui héberge la couche, ne marche que si `wantsLayer` est encore faux (ce n'est pas
         le cas avec `winit`), interdit ensuite toute sous-vue (même fiche), et prend la couche
         de la vue de la bibliothèque. La sous-couche posée sur la couche d'une vue adossée est
         écartée aussi : la fiche demande de ne pas toucher directement la couche d'une vue
         adossée ;
       - **sous UIKit**, `layer` est en lecture seule, jamais nul, et son délégué ne se change
         jamais (fiche `UIView.layer`) : la couche de Metal s'ajoute par `addSublayer(_:)`, et
         son cadre et son échelle se reposent à chaque `resize_layer`, **sans animation** (amendement
         8, ligne 11 : une sous-couche qu'aucune vue ne porte anime d'elle-même un changement de
         cadre, un quart de seconde par défaut, pendant que la taille des images change tout de
         suite ; la frontière pose donc toute propriété animable de la couche qu'elle tient elle-même,
         cadre et échelle, sur les deux chemins, dans une transaction de Core Animation sans actions :
         `CATransaction::begin`, `setDisableActions(true)`, `commit`, sûres dans
         `objc2-quartz-core` 0.3.2, option `CATransaction` (fiche docs.rs, lue le 2026-11-29), qui
         n'ajoute aucun paquet : elle ne prend que l'option `NSString` d'`objc2-foundation`, déjà
         prise ; trois messages de classe par recadrage, hors image ; essai
         `layer_frame_changes_without_animation`) ; elle est retirée de sa
         couche mère à la destruction de la surface.

       **Qui tient la vue fille** (amendement 3, ligne 7). **La table du fil principal** de la
       frontière (demande 2, « où vit le lien »), sans marque : l'entrée de la surface y garde la
       vue fille (AppKit) ou la référence de la sous-couche à retirer (UIKit), créée à
       `create_surface`, recadrée par `resize_layer` et retirée à la destruction, tout sur le fil
       principal ; la surface ne tient que le rang et la génération de son entrée, et le drapeau
       « fini » qu'elle partage avec elle. `NSView` étant réservée au fil principal (P170), la tenir
       dans la surface, qui passe au fil de présentation, demanderait une marque `Send` sans règle
       d'Apple : elle n'est pas posée. **La surface garde la couche**, pour `nextDrawable` et la
       présentation depuis le fil de présentation (chemin sans lien), et c'est pourquoi **la
       marque `Send` de la couche (P177) reste** : `objc2-quartz-core` 0.3.2 marque
       `CAMetalLayer` ni `Send` ni `Sync` (fiche docs.rs, lue le 2026-11-28), alors qu'Apple la
       déclare `Sendable` (lu le 2026-11-27) ; la marque repose sur cette déclaration. La forme
       « rang et génération » ne s'en passerait qu'en faisant de chaque acquisition un aller-retour
       par le fil principal, avec `nextDrawable` qui y attend jusqu'à une seconde : un coût et une
       attente sur le chemin de chaque image, écartés. Avec le lien, l'image vient du délégué, sur
       le fil principal, et passe au fil de présentation par le puits, sous la marque de l'image
       (P177). Lâchée hors du fil principal, la surface lève son drapeau « fini » et demande sa fin
       à la file principale (`exec_async` de `dispatch2`, sans attente ; amendement 5, ligne 10) :
       sa vue fille, sa dernière image visible et son lien, mis en pause par le délégué, vivent
       jusqu'au tour suivant de la file principale, sans attendre un autre appel (amendement 7).

       `CAMetalLayer` est déclarée `Sendable` et n'est pas `@MainActor`. `nextDrawable` se fait
       dans une réserve de libération (P181), comme la fiche de `CAMetalLayer` le demande.
       **Limite dite** : sous AppKit, une vue reçue qui **héberge** déjà une couche posée par son
       propriétaire ne doit pas recevoir de sous-vue (fiche `NSView.wantsLayer`), et aucune API
       publique lue ne distingue une telle vue d'une vue adossée. `winit` 0.30.13 n'en fait pas
       (code lu, ci-dessus) ; une autre bibliothèque, ou une vue d'éditeur, pourrait en faire :
       non vérifié (§13.3). La limite est posée au mainteneur par la **question 11 du §13.4**.
       Essais
       `apple_layer_calls_need_the_main_thread`, `metal_child_view_hosts_the_layer`,
       `child_view_passes_events_to_its_parent`, `child_view_stays_under_existing_subviews` (une
       sous-vue posée avant la surface reste visible et reçoit ses clics) ;
  2. **acceptée : le lien d'affichage de Metal** (macOS 14, iOS 17 ; fiche `CAMetalDisplayLink`
     d'Apple, relue le 2026-11-28, amendement 3, ligne 1). La couche le crée sur la couche de la
     surface (`init(metalLayer:)`), le pose sur la boucle du fil principal dans les modes
     communs (`add(to:forMode:)`), règle sa latence (le nombre d'images en vol : « les seules
     valeurs admises sont 1.0 et 2.0 », fiche `preferredFrameLatency`, lue ; P155) et sa plage de
     cadences (`preferredFrameRateRange`), le met en pause (`isPaused`), et livre chaque mise à
     jour (l'image donnée, l'heure visée, l'heure de présentation visée) à un **puits** que la
     présentation donne : une case atomique d'une image. Le lien livre par un **délégué**, pas par
     un bloc (fiche lue : `metalDisplayLink(_:needsUpdate:)`), et ne le retient pas (propriété
     `delegate` faible, fiche lue) ; le délégué est créé une fois avec le lien (P156). `acquire`
     rend alors l'image du lien quand il sert, sans attente. **Une image donnée par le lien et non
     présentée** suit la table ci-dessus (tenue, reprise à la mise à jour suivante) ; ce que Metal
     en ferait autrement n'est pas vérifié (P157, lot `metal-L1`). Sans lien : la présentation à
     une heure, ou après une durée minimale, que Metal offre au command buffer (non relue, P158).
     **Jamais une présentation à une heure tant qu'un lien sert la surface** (amendement 4,
     ligne 2) : la fiche de `metalDisplayLink(_:needsUpdate:)`
     (https://developer.apple.com/documentation/quartzcore/cametaldisplaylinkdelegate/metaldisplaylink(_:needsupdate:),
     lue le 2026-11-28) dit, en avertissement : « employer, à la place de `present()`, des méthodes
     qui visent la présentation à une heure donnée provoque une assertion quand on les emploie avec
     un `CAMetalDisplayLink` ». Elle ne dit pas si la règle vaut aussi pour une image prise par
     `nextDrawable` sur une couche qui a un lien, ni pour la présentation après une durée minimale
     (non vérifié, §13.3) : voie prudente, **la frontière refuse toute heure visée et toute durée
     minimale tant que la surface a un lien vivant**, quelle que soit l'origine de l'image. Le
     refus se fait dans `present` (F21), **avant tout appel natif** : la surface sait si elle a un
     lien (un booléen qu'elle tient, posé par `display_link`, baissé à la fin du lien), et une
     image refusée est **tenue** (table ci-dessus), jamais perdue. Code
     `gpu.surface.target_time_with_link`. Coût : une comparaison par présentation. Du code sûr ne
     peut donc pas provoquer cette assertion. Essai `display_link_image_is_never_presented_at_a_time`
     (P158). Ignorer l'heure et présenter tout de suite (la règle de la demande 5 là où rien ne
     porte l'heure) est écarté ici : `presentation.md` ne passe jamais d'heure avec le lien, donc
     une heure reçue est une faute, qui se voit à son nom au lieu d'être cachée.
     Coût : sur le fil principal, une écriture de case et un réveil par rafraîchissement de
     l'écran tant que le lien n'est pas en pause ; rien sur un worker de frame ; non mesuré,
     `bench/pacing` le chiffre.

     **Régler le lien sans prêter la surface** (demande de `presentation.md`, dépendance ferme de
     son lot `presentation-L2` ; amendement 3, ligne 1). Sans cela, chaque pause, reprise,
     bascule de latence ou changement de plage en jeu prêterait la surface au fil principal, et
     l'image en cours attendrait son retour : une image perdue par réglage. `display_link` rend
     donc, en plus, un **`DisplayLinkControl`**, qui tient **le lien, pas la surface**, et offre
     `set_paused`, `set_latency` et `set_rate_range`.
     - **Où vit le lien.** Ni dans la surface ni dans le contrôle : dans **la table du fil
       principal** de la frontière, un `thread_local!` de la bibliothèque standard (chaque fil a
       la sienne ; la frontière ne touche la table qu'après que `MainThreadMarker::new()` a rendu
       `Some`, donc ne lit jamais que celle du fil principal). Une entrée par surface d'une fenêtre
       (demande 1, « qui tient la vue fille ») : sa vue fille ou sa sous-couche, son lien s'il en
       a un et son délégué (une classe à nous, réservée au fil principal, §10), la génération du
       lien, et le drapeau « fini » partagé avec la surface. Le contrôle ne tient que **le rang de
       l'entrée et la génération de son lien** : deux entiers, donc `Send` et `Sync` par ses
       champs, **sans aucune marque posée par nous** (la recherche d'une voie sans `unsafe` est au
       §10, « Le contrôle du lien d'affichage, sans marque »). Deux surfaces ont deux entrées, et
       rien d'autre n'est partagé entre elles. Le délégué ne touche jamais la table : aucun
       emprunt de la table ne s'imbrique dans un autre.
     - **Sur quel fil.** Chaque réglage se fait **sur le fil principal**, avec le `MainThreadToken`
       de `t3dd_gpu` ; la frontière refait sa vérification par `objc2` et refuse ailleurs par
       `gpu.not_main_thread` (P154). Les fiches lues le 2026-11-28 (`CAMetalDisplayLink`,
       `isPaused`, `preferredFrameLatency`, `preferredFrameRateRange`, `add(to:forMode:)`, et
       celle de `CADisplayLink`) ne disent rien des fils, et la classe n'est déclarée ni
       `@MainActor` ni `Sendable` : qu'un réglage hors du fil principal soit permis est **non
       vérifié** (§13.3), et la voie prudente, le fil principal, où le lien est posé, vaut.
     - **Les bornes** (P155). La latence est 1 ou 2 images (`APPLE_LINK_LATENCY_FRAMES`, imposée
       par l'API, §9), toute autre valeur refusée par `gpu.surface.link_out_of_bounds`. La plage
       n'a pas de bornes écrites dans les fiches lues (`preferredFrameRateRange`,
       `CAFrameRateRange`, son initialiseur) : la frontière refuse par le même code une plage dont
       une valeur n'est pas un nombre fini positif, dont le minimum dépasse le maximum, ou dont la
       cadence préférée sort de la plage (voie prudente, non vérifiée). Les mêmes contrôles valent
       pour la description donnée à `display_link`.
     - **La fin du contrôle.** Le lien finit avec sa surface (hors la faute dite plus bas). La
       surface d'une fenêtre se détruit sous Apple **sur le fil principal**, ce que le retrait de
       la vue fille exige déjà (étape 5 ci-dessus) et ce que `presentation.md` fait (la surface
       prêtée au fil principal n'est pas rendue, et ce fil la détruit) : la destruction
       **invalide le lien** (`invalidate()`, « le retire de toutes les boucles, pour tous les
       modes », fiche lue), lâche le délégué, retire la vue fille (ou la sous-couche) et rend
       l'entrée ; la génération du lien avance. Tout appel d'un contrôle ensuite est refusé par
       son nom (`gpu.surface.link_ended`), sans aucun message. Un second appel de `display_link`
       sur la même surface finit de même le premier lien (ses contrôles sont refusés ensuite)
       avant d'en créer un neuf. `recreate` et `resize_layer` ne touchent pas le lien : il est
       posé sur la couche, que la surface garde, et le contrôle reste valide. **Une surface lâchée
       hors du fil principal** (une faute de l'appelant, que le protocole de `presentation.md` ne
       fait pas) ne peut envoyer aucun message au lien ni à la vue : elle lève le drapeau « fini »
       de son entrée (une écriture atomique) ; dès lors le délégué ne livre plus rien, et le
       premier appel de la frontière sur le fil principal qui suit (un réglage, `display_link`,
       `create_surface`, `resize_layer`) finit d'abord les entrées dont le drapeau est levé : lien
       invalidé, vue fille retirée, entrée rendue. **Ce balayage ne dépend plus d'un appel qui peut ne
       jamais venir** (amendement 5, ligne 10) : (1) le délégué qui voit le drapeau levé met
       lui-même son lien en pause (`setPaused(true)`, sûr dans `objc2-quartz-core`, sur le fil où
       il est appelé) : plus aucun réveil du fil principal ; (2) `Drop`, hors du fil principal,
       demande le balayage à la file principale par `DispatchQueue::main().exec_async(..)` de
       `dispatch2` 0.3.1, sûr et sans attente (son source, `queue.rs`, lu le 2026-11-28 : une
       fermeture `Send + 'static` mise en boîte, une allocation à la fin d'une surface, hors image),
       qui ne porte que le rang et la génération de l'entrée ; le balayage refait sa vérification
       du fil. Ce qui reste en vie d'ici là : la vue fille et sa couche, dont **la dernière image
       reste visible** dans la zone de la vue reçue, et le lien en pause, jusqu'au tour suivant où
       la boucle principale sert la file principale. Apple : l'application exécute les blocs de
       la file principale par « `dispatchMain()` », par « `UIApplicationMain` (iOS) ou
       `NSApplicationMain` (macOS) », ou par « une `CFRunLoop` sur le fil principal », une seule des
       trois (fiche `DispatchQueue.main`, lue le 2026-11-28) ; la boucle de la fenêtre de
       `presentation.md` en est une. Si la file n'est jamais servie (un outil sans boucle sur le fil
       principal), tout reste jusqu'à la fin du processus, le lien en pause, rien par image ; qu'une
       couche garde son dernier contenu : non vérifié ; qu'un message
       `setPaused` soit permis pendant l'appel du délégué : non vérifié. Essai
       `surface_dropped_off_main_thread_ends_without_a_later_call`.
     - **Le puits** (amendement 8, ligne 1, qui remplace le canal borné de la bibliothèque
       standard) est une `ArrayQueue` d'**une place** de `crossbeam-queue` 0.3.14 (déjà une
       dépendance de la frontière), créée une fois par `display_link`, hors image, partagée par le
       délégué et la surface. **L'image la plus récente gagne** : le délégué y met l'image et ses
       deux heures par `force_push`, qui, la place prise, **remplace l'image d'avant et la rend**
       (« si la file est pleine, le plus ancien élément est remplacé et rendu », fiche docs.rs de
       `ArrayQueue::force_push`, lue le 2026-11-29) ; l'image d'avant, dont l'échéance est passée,
       est lâchée sans présentation sur le fil principal, dans la réserve de libération du délégué
       (P181), et comptée (`link_replaced`, ci-dessous ; ce que Metal fait d'une image lâchée : P157,
       non vérifiée, comme avant). La surface la prend par `pop` : aucun des deux n'attend jamais.
       **Ce que le joueur y gagne** : quand le fil de présentation a une mise à jour de retard (un
       pic de travail), il trouve la mise à jour N+1 et rend pour l'échéance qui vient, au lieu de
       la mise à jour N, déjà passée, qui gardait l'image une période d'écran de plus et jetait la
       neuve ; **une image de latence de moins à chaque retard**, aucune de plus ailleurs. Avant,
       avec le canal : la neuve refusée, l'ancienne gardée (le contraire du but du lien). Ni
       allocation (la place est réservée à la création, « elle alloue un tampon de capacité fixe à
       sa construction », fiche docs.rs lue), ni verrou (`force_push` est une boucle de
       comparaisons-échanges, source de la crate 0.3.14 lu dans le cache le 2026-11-29 : un fait du
       code, pas un contrat). Coût sur le fil principal, par mise à jour : une comparaison-échange
       (le canal en faisait autant) et, place prise, la libération de l'image remplacée (un
       message), que le canal payait aussi pour l'image refusée : **le même coût**, pour la latence
       la plus basse. Sur le fil de présentation : un `pop` par tour, au lieu d'un `try_recv`.
       L'image passe du fil principal au fil de présentation sous la marque `Send` de l'image
       (P177) ; `ArrayQueue` est `Sync` pour des éléments `Send` (P189). Vulkan et Direct3D 12
       n'ont pas de lien qui livre des images : sous eux, la règle « la plus récente gagne » est
       celle du mode de présentation sans attente que `presentation.md` choisit. Essai
       `late_present_thread_takes_the_newest_link_update` : deux mises à jour livrées sans lecture,
       la surface rend la seconde, la première est comptée lâchée.
     - **Le délégué**, à chaque mise à jour, ne fait que ceci, dans une réserve de libération à
       lui (P181) : lire le drapeau « fini » (s'il est levé, rien d'autre) ; prendre l'image et les
       deux heures de la mise à jour ; les mettre au puits par `force_push`, et, si une image
       d'avant y attendait, la lâcher et la compter (amendement 8, ligne 1) ; puis **réveiller le
       fil de présentation** (ci-dessous). Aucune
       allocation, aucun verrou, aucun accès à la table (P189). Essai
       `display_link_delegate_allocates_nothing` (binaire d'essai de la surface, sous `--ignored`).
     - **Le réveil du fil de présentation** (amendement 4, ligne 1 ; demande de `presentation.md`,
       dépendance ferme de `presentation-L2`). Le signal de l'écran **est** le réveil du fil de
       présentation : sans lui, ce fil dormirait jusqu'à sa borne. `display_link` reçoit donc de
       l'appelant un **`DisplayLinkSink`**, un type à nous, concret, `Send + Sync`, qui ne porte
       que **le fil à réveiller** (`std::thread::Thread`, la poignée de la bibliothèque standard).
       - **Ce que fait le délégué** : après son dépôt, que l'image ait trouvé la place libre ou
         remplacé une image d'avant (amendement 8, ligne 1), il appelle `unpark()` sur ce fil, sur le fil où le système
         l'appelle (le fil principal, où le lien est posé ; P189). L'appelant n'exécute **aucun
         code à lui** sur le fil principal : le réveil est celui de la bibliothèque standard, qui,
         sous Apple, fait un échange atomique, et un signal du sémaphore de `libdispatch` seulement
         si le fil dort, sans allocation ni verrou (code source de la bibliothèque standard,
         `library/std/src/sys/sync/thread_parking/darwin.rs`, lu le 2026-11-28 : un fait du code,
         pas un contrat). Une forme plus ouverte, un objet de l'appelant appelé à chaque image, est
         écartée : la frontière ne pourrait pas tenir « rien qui alloue, rien qui verrouille, rien
         qui attende » pour du code qu'elle ne connaît pas.
       - **Comment l'image et ses heures arrivent** : par le puits, que lit
         **`GpuSurface::link_update()`** sur le fil de présentation. Elle prend la mise à jour la
         plus récente par `pop` (la seule que le puits garde, amendement 8, ligne 1), garde son
         image dans la surface, **tenue**, et rend ses deux
         heures (`LinkUpdate` : l'échéance de rendu, `targetTimestamp`, « quand l'application doit
         avoir fini de rendre », et l'heure d'affichage estimée, `targetPresentationTimestamp`,
         « l'heure que le système estime jusqu'à l'affichage de l'image suivante », fiche
         `CAMetalDisplayLink.Update`, lue le 2026-11-28), ramenées à l'horloge monotone du moteur
         comme les heures de présentation (leur base de temps n'est pas écrite dans la fiche : non
         vérifié, lot `metal-L1`). `acquire` rend ensuite l'image tenue, sans attente. Une image
         tenue que remplace une mise à jour plus récente est lâchée sans présentation et comptée
         (P157, non vérifiée), comme une image remplacée dans le puits (`link_replaced`, un seul
         compte pour les deux). **Les images présentées se lisent une fois par tour** (amendement
         8, ligne 2) : un tour commence à `link_update` (avec un lien) ou à `acquire` (sans lien,
         ou avec un lien quand `link_update` n'a pas été appelé depuis le dernier `acquire`) ; ce
         premier appel lit les images revenues et l'heure de chaque image gardée (P149) ; les
         autres appels du tour (`acquire` après `link_update`, `present`) ne les relisent pas.
         Avant : deux ou trois lectures par image (`link_update`, `acquire` et `present`), chacune
         un message `presentedTime` par image gardée, à quelques microsecondes d'écart, sans rien
         apprendre de neuf. Ce qui ne change pas : quand une image gardée est lâchée (à sa lecture,
         ou à la borne de la couche), et que `nextDrawable` vient après la lecture du tour. Ce qui
         change : une image revenue entre l'acquisition et la présentation entre dans l'historique
         au début du tour suivant, quand le rythme de l'image suivante se décide, au lieu de quelques
         microsecondes plus tôt. Coût : un booléen de la surface par appel ; **un message par image
         gardée et par image économisé une ou deux fois**. Vulkan et Direct3D 12 suivent la même
         règle pour leurs heures (les statistiques de DXGI, l'attente de présentation de Vulkan) :
         une lecture par tour. Essai `presented_times_read_once_per_turn` (un compte de lectures).
       - **L'entrelacement : aucun réveil n'est perdu.** Le délégué fait (1) `force_push`, puis (2)
         `unpark`. Le fil de présentation tourne en boucle : (a) `link_update()`, (b) ses autres
         sources, (c) `park_timeout` jusqu'à sa borne, puis de nouveau (a). Si (1) et (2) tombent
         entre (a) et (c), le jeton posé par (2) fait revenir (c) tout de suite ; s'ils tombent
         pendant (c), (2) le réveille ; s'ils tombent avant (a), (a) voit l'image. La bibliothèque
         standard le garantit : « `unpark` suivi de `park` fait revenir le second appel tout de
         suite », et « les appels à `unpark` se synchronisent avec les appels à `park` » (ce qui est
         écrit avant `unpark` est vu après `park`), fiche `std::thread::park`, lue le 2026-11-28. Un
         retour sans jeton (« fallacieux », même fiche) ne coûte qu'un tour de boucle. **La règle
         que l'appelant tient** (même fiche : un jeton peut être pris par un autre `park` du même
         fil) : chaque `park` du fil de présentation, son attente précise comprise, est dans une
         boucle qui relit le puits à chaque retour.
       - **Comparé à un fil de présentation qui attendrait sur le canal lui-même** (`recv_timeout`) :
         un fil qui attend s'inscrit dans le canal sous son verrou, et chaque `try_send` du délégué
         prend alors ce verrou, sur le fil principal, à chaque image (`SyncWaker::notify`, code
         source lu) ; et le fil de présentation ne pourrait plus attendre ses autres sources (les
         avis « image soumise », les demandes) dans la même attente. Le réveil par `unpark` ne prend
         aucun verrou et garde une seule attente : **retenu**, parce qu'il n'ajoute rien entre le
         signal de l'écran et le réveil, ni contention, ni second mécanisme (DEC-080). Non mesuré :
         le retard de réveil et sa régularité sont relevés par `bench/pacing` (le banc de C-6 de
         `presentation.md`, où son B4 est fondu).
       - **Coût par image** : sur le fil principal, un échange atomique, et un signal du sémaphore
         quand le fil de présentation dort ; sur le fil de présentation, un `pop` du puits par tour
         de boucle (amendement 8). Aucune allocation. Essais : `display_link_delegate_allocates_nothing` (le réveil
         compris) et `display_link_wakes_the_present_thread` : le fil d'essai tourne dans la
         boucle « `link_update`, se garer **sans délai** » et en sort avec la mise à jour ; un
         réveil perdu le laisserait garé, et un garde-fou de l'essai, qui n'est pas la mesure, le
         fait alors échouer par son nom.
     - **Coût.** Par réglage, sur le fil principal : la vérification du fil, un emprunt de la
       table, une comparaison de génération et **un message au lien** ; aucune allocation ; et, au
       début de chaque appel de la frontière sur le fil principal, une lecture atomique du drapeau
       « fini » par entrée de la table (une entrée par surface d'une fenêtre). **Rien par image**
       sur les fils de l'image ; sur le fil principal, par mise à jour du lien, le corps du
       délégué ci-dessus. Par surface : une entrée de la table (elle grandit hors image) et, avec
       un lien, le puits (une place, amendement 8). Gain : aucun prêt de la surface pour régler le lien, aucune
       image retenue à une bascule ; non mesuré, `bench/pacing` (le banc de C-6 de `presentation.md`).
     - **Lot** : la seconde partie de `metal-pont-L1`, dans `surface.rs` avec `display_link` (le
       contrôle tient dans la frontière : il ne nomme que la table et le lien) ; le type public
       de `t3dd_gpu` vient avec `gpu-L4` (bloqué, `gpu.path_blocked`, hors de Metal), et la
       réalisation Metal le branche dans `metal-L1`. Essais dans le binaire d'essai de la surface
       (§12) : `display_link_control_refuses_values_out_of_bounds`,
       `display_link_delegate_allocates_nothing` (sous `--ignored`),
       `display_link_wakes_the_present_thread`, `display_link_image_is_never_presented_at_a_time`
       (amendement 4),
       `display_link_control_ends_with_its_surface`,
       `display_link_control_survives_recreate`, `surface_dropped_off_main_thread_is_swept` ;
       et deux essais de compilation, `display_link_control_is_send_and_sync` et
       `display_link_control_needs_the_main_thread` ;
  3. **acceptée : DXGI.**
     - L'objet d'attente de latence est offert à une attente **bornée** du fil de présentation
       (`wait_frame_latency(timeout)`, jamais sur un worker de frame : `gpu.wait_in_frame`), et
       la latence maximale est réglée à k (P159).
     - La présentation peut se faire avec un intervalle et la déchirure permise, quand la chaîne
       a été créée pour cela et que le système le porte (P160).
     - Les statistiques d'images nourrissent `presented_times` (P149).
     - Le statut « occultée » d'une présentation est remonté dans les comptes de la surface.
     - La **chaîne d'échange de composition** de Windows 11 est une option de la surface, à
       heure cible. Elle est écrite et non vérifiée (P161, lot `d3d12-L4`) ; bloquée là où le
       système ne la porte pas.
     - Les luminances et l'identité de la sortie sont lues avec l'adaptateur (F1, P135).
     - Règles DXGI non relues aujourd'hui, lots `d3d12-L1` et `d3d12-L4` ;
  4. **acceptée : Vulkan.** La couche lit et emploie, quand l'appareil les porte (règles non
     relues aujourd'hui, lot `vulkan-L4`) :
     - l'identifiant et l'attente bornée d'une présentation (`present_id2`, `present_wait2`) :
       les identifiants viennent de la frontière, croissants (P162) ; l'attente se fait sur le
       fil de présentation ; et le statut « remplacée sans être montrée » ;
     - les heures de présentation : heure cible par présentation, heures passées, genre et durée
       du rafraîchissement (`present_timing`, P163) ;
     - le mode FIFO « le plus récent prêt », parmi les modes que la surface annonce (P111) ;
     - la maintenance des chaînes : changer de mode sans recréer, parmi les modes déclarés à la
       création (P164) ;
     - les métadonnées HDR, déjà écrites (P112).

     **Rendre une image prise sans la présenter** est écrit et non vérifié (P165) : l'état
     « tenue » reste la règle générale tant que `vulkan-L4` n'a pas lu cette règle, puis la
     remplace là où l'extension est lue ;
  5. **acceptée : `present` à une heure visée.**
     - `present` accepte une heure visée facultative. Elle est traduite par API : heures de
       présentation de Vulkan, présentation à une heure de Metal, chaîne de composition de
       DXGI. Là où rien ne la porte, elle est ignorée, et l'heure rapportée est dite
       « estimée ».
     - Il rend un `PresentTicket` rattaché au numéro de l'image du moteur.
     - `presented_times` dit, pour chaque image, `Displayed`, `Replaced` ou `Estimated`.
     - Coût : une valeur de plus par présentation ; non mesuré, `bench/pacing` ;
  6. **acceptée : F31 étendue.** Outre les marqueurs : le sommeil de l'outil du fabricant (« a-t-on
     attendu ? »), son mode et sa hausse de fréquence, et son rapport, pour les outils de NVIDIA et
     d'AMD (extensions de Vulkan, bibliothèques de Direct3D 12 chargées si présentes, DEC-156). Le
     sommeil bloque le fil qui l'appelle : il est **refusé sur un worker de frame**
     (`gpu.wait_in_frame`), et `presentation.md` choisit son fil. Règles non vérifiées (P109,
     lot du module de `presentation.md` qui les branche) ;
  7. **acceptée : le verrou de la caméra.**
     - (a) Une région de l'anneau d'envoi déjà nommée par une bande enregistrée et encodée peut
       être **réécrite par le processeur avant la soumission**, par
       `rewrite_before_submit(region, bytes)` (F12). La frontière vérifie que la région est
       celle de l'image en cours, que son lot n'est pas encore soumis, et que les octets tiennent
       dans la région. Sur une mémoire non cohérente, la frontière vide la plage avant la
       soumission, alignée comme une invalidation (§3.13). Coût : la copie de quelques octets,
       une comparaison d'état, et ce vidage là où la mémoire n'est pas cohérente (P166). Une
       bande gardée n'emploie pas l'anneau (§3.10) : elle n'est pas concernée.
     - (b) Une **boîte aux lettres** en mémoire visible de la carte, écrite par des écritures
       volatiles **après** la soumission, que la carte lit pendant son travail : la carte peut la
       lire pendant qu'on l'écrit. Au pire, c'est une valeur fausse, de la même nature que
       l'anneau d'envoi (§10, invariant 2), jamais une faute de la mémoire du processeur. Coût :
       une écriture volatile par valeur, sur le fil qui l'écrit, rien sur un worker de frame ;
       non mesuré, `bench/latence`. Ce que
       chaque API dit d'une écriture de l'hôte pendant que la carte lit, et la capacité
       garantie : non vérifiés (P167, lots `*-L2`) ;
  8. **acceptée : la bande de la passe composée est `Send`.** Une bande n'est que des mots dans
     des morceaux, sans objet natif (§3.10) : `CommandTape` est `Send` (pas `Sync`), et le fil de
     présentation la possède et la passe à `present`, ou c'est une bande gardée ;
  9. **acceptée : l'identité des écrans.** `GpuAdapterInfo::displays` porte des `DisplayKey`, le
     type commun que `presentation.md` demande à `core.md`. D'ici cet amendement de `core.md`,
     `gpu-L1` garde `DisplayId` ; le passage au type commun est une ligne de `gpu-L1`. Lire
     l'écran que pilote chaque adaptateur : DXGI par ses sorties ; Vulkan et Metal : non vérifié,
     lots `*-L1` ;
  10. **tranchée par le mainteneur : la liaison d'OpenXR se fait dans les crates-frontière de
      Vulkan et de Direct3D 12** (réponse 8 au design `presentation.md`, DEC-251 ; amendement 7).
      L'invariant 1 du §10 tient : aucun objet natif de la carte ne sort de la frontière. La
      voie (a), des poignées sorties comme de simples valeurs, est écartée ; la voie (b) est
      prise pour deux crates-frontière, pas trois : OpenXR ne sert pas sous Apple. Ce qui s'écrit
      maintenant est ci-dessous, « La session d'un casque ».

**La session d'un casque (OpenXR ; amendement 7, DEC-251).** Le module `xr` de `presentation.md`
(crate `t3dd_xr`, éteint par défaut, DEC-182) tient le chargeur et l'instance d'OpenXR par
`t3dd_openxr_bridge` ; tout ce qui nomme un objet natif de la carte vit ici.

1. **Où vit le code, et ce qu'il coûte non choisi.** Une option Cargo `xr` de
   `t3dd_vulkan_bridge` et de `t3dd_d3d12_bridge` (la fonction F33 et ses types, la dépendance
   `openxr` 0.22.0 sans ses options par défaut), et la même option de `t3dd_gpu_vulkan` et de
   `t3dd_gpu_d3d12`, qui l'active chez leur frontière. Seule `t3dd_xr` active ces options ; le
   module `xr` non choisi, ni `openxr` ni la liaison ne sont compilés (DEC-101). **`t3dd_gpu` ne
   nomme aucun type d'OpenXR** : la proposition d'une méthode `GpuDevice::create_xr_session` qui
   prendrait une `openxr::Instance` est écartée, parce qu'elle ferait de `openxr` une dépendance
   de tout jeu qui prend le module `gpu`, et mettrait le code de la liaison dans la table
   virtuelle de chaque réalisation, donc dans le binaire de tout jeu Vulkan ou Direct3D 12. La
   voie retenue n'est **pas** celle des graphes de travail (§3.3), qui donnent un objet de trait
   à la réalisation à l'installation de leur module : ici, aucune table virtuelle ne porte la
   liaison ; c'est une **fonction libre de la réalisation**, que `t3dd_xr` appelle avec l'appareil
   ouvert, `t3dd_gpu_vulkan::create_xr_session(device: &GpuDevice, instance: &openxr::Instance,
   system: openxr::SystemId, desc: &XrSessionDesc) -> Result<XrSessionParts, GpuError>` (et la
   même dans `t3dd_gpu_d3d12`). **L'accès à la réalisation** (retouches de l'amendement 7) :
   `t3dd_gpu` offre `GpuDevice::realization(&self) -> &dyn core::any::Any` et
   `GpuSystem::realization(&self) -> &dyn core::any::Any` (§4), qui rendent `as_any` de leur
   backend et **rien d'autre** : jamais le trait `DeviceBackend` ni `GpuBackend`. Le type concret
   de l'appareil d'une réalisation est privé à sa crate (`pub(crate)`) : seule elle peut le
   nommer, donc le retrouver par `downcast_ref` ; aucune autre crate n'atteint la réalisation
   sans passer par les contrôles de `GpuDevice`. Rust sûr, sans générique public. Coût pour un
   jeu qui ne prend pas le casque : une case de plus dans la table virtuelle de chaque backend,
   et deux fonctions de quelques instructions jamais appelées, que l'éditeur de liens retire s'il
   ne les voit pas appelées (`realization`) ; rien au démarrage, rien par image. Un appareil
   d'une autre réalisation est refusé par `gpu.path_blocked { capability: "xr_session" }`. Sous
   Metal, OpenXR n'existe pas : `t3dd_metal_bridge` ne prend pas `openxr` ; le casque d'Apple
   passe par les services de composition (point 7). C'est l'exception, dite aussi à la règle de
   l'annexe du §10 qui écrit chaque fonction dans les trois crates-frontière : DEC-251 ne fait
   entrer OpenXR que dans deux, et les services de composition n'existent que sous Metal.
2. **L'appareil s'ouvre sous les contraintes du runtime.** `t3dd_xr` lit les exigences par
   `t3dd_openxr_bridge` (appels sûrs de la crate : versions de l'API, extensions d'instance et
   d'appareil sous `XR_KHR_vulkan_enable`, adaptateur imposé et niveau minimal sous Direct3D 12)
   et les passe à `t3dd_gpu` comme de simples valeurs, `DeviceOptions::runtime`
   (`RuntimeConstraints` : noms d'extensions, bornes de version, adaptateur imposé), sans type
   d'OpenXR. Sous Vulkan, l'appareil physique que le runtime impose ne se lit qu'avec une instance
   Vulkan vivante : la réalisation le demande par `t3dd_gpu_vulkan::xr_adapter(system: &GpuSystem,
   instance: &openxr::Instance, system_id: openxr::SystemId) -> Result<AdapterId, GpuError>`
   (F33, sur l'instance de F1 ; appel non sûr, P199). Les extensions d'instance entrent à la
   création de l'instance : si celle du module `gpu` ne les a pas, le module **se rouvre une
   fois** avec elles, par le chemin de la réouverture (§3.21), quand le module `xr` s'allume ; la
   coupure de l'image que cela coûte est celle d'une réouverture, mesurée par
   `device_lost_reopens_modules`. `XR_KHR_vulkan_enable` est préférée quand l'instance d'OpenXR
   l'a : la frontière crée alors elle-même son instance et son appareil (F1, F2) avec les noms
   reçus, sans appel non sûr de plus ; sous `XR_KHR_vulkan_enable2` seule, le runtime crée
   l'instance et l'appareil Vulkan par nos fonctions (`create_vulkan_instance`,
   `create_vulkan_device`, non sûres, P199) ; laquelle l'instance a activée est le choix de
   `t3dd_openxr_bridge` (§13.6). Cette voie demande deux `unsafe` de plus, chacun avec sa ligne
   (retouches de l'amendement 7) : le point d'entrée du chargeur Vulkan passé au runtime, que
   `tracel-ash` donne sous son type de pointeur de fonction et la crate `openxr` sous le sien
   (P202 : une conversion de pointeur de fonction, justifiée à part), et les tables de fonctions
   de l'instance et de l'appareil que le runtime a faits, chargées par `Instance::load` et
   `Device::load`, non sûres (P203). Elle se verrouille seule : la voie `XR_KHR_vulkan_enable`
   s'ouvre sans P202 ni P203.
3. **La fonction de la frontière, F33.** `create_xr_session(&BridgeDevice, instance:
   &openxr::Instance, system: openxr::SystemId, desc: &XrSessionDesc) -> Result<BridgeXrSession,
   BridgeError>`, hors image. Elle remplit la liaison graphique de la session dans la frontière
   (Vulkan : instance, appareil physique, appareil, famille et rang de la **file principale** ;
   Direct3D 12 : appareil et file principale), appelle `Instance::create_session_with_guard`
   (non sûre, P196) en mettant dans la garde une part du cœur natif de l'appareil (P198), crée
   les chaînes d'images du runtime (une par vue, ou une chaîne en tableau de couches quand le
   runtime et la capacité `[multiview]` le portent : choix du lot), et inscrit leurs images
   dans la table comme des textures que la frontière ne détruit jamais elle-même. Sous Vulkan,
   une image du runtime est une poignée non répartie (`VkImage`), que `tracel-ash` reprend par
   une conversion sûre ; sous Direct3D 12, la crate `openxr` rend chaque image comme un pointeur
   brut (`type SwapchainImage = *mut ID3D12Resource`, source de `openxr` 0.22.0,
   `src/graphics/d3d.rs`, lue le 2026-11-29), qui ne devient un objet de `windows` que par une
   reprise non sûre (`from_raw_borrowed`, puis une copie comptée) : P201 (retouches de
   l'amendement 7). La liaison elle-même ne passe que des pointeurs pris par des appels sûrs
   (`as_raw` de `windows`, `handle` de `tracel-ash`).
   `XrSessionDesc` dit la configuration des vues, les formats demandés par ordre de préférence,
   la taille, le nombre d'échantillons et le nombre d'images.
4. **Ce que `XrSessionParts` porte** (un type par réalisation, concret, sans générique : celui
   de `t3dd_gpu_vulkan` et celui de `t3dd_gpu_d3d12`) :
   - `session: XrSession`, une enveloppe de la frontière autour de `openxr::Session` de son API,
     qui n'expose que ce dont le module `xr` a besoin et qui ne touche pas la file : commencer et
     finir la session, demander la sortie, attacher et synchroniser les jeux d'actions, créer les
     espaces, situer les vues. **La session elle-même ne sort pas** : dans la crate `openxr`,
     `Session::create_swapchain` est sûre et rend une chaîne dont `acquire_image` et
     `release_image` sont sûres (docs.rs, lu le 2026-11-29), alors que la spécification dit que
     ces appels peuvent toucher la file de la liaison, qui doit être synchronisée de l'extérieur
     (P197) : donnée telle quelle, du code sûr du module `xr` pourrait faire une course sur la
     file contre `SubmitTask` ;
   - `waiter: openxr::FrameWaiter`, tel quel : l'attente d'image du runtime ne touche pas la file
     (elle n'est pas dans la liste de la spécification) ;
   - `frames: XrFrameGate`, type de la frontière qui tient le flot d'images de la crate et en
     donne `begin()` et `end(display_time, views: &[XrViewLayer], blend)` : la fin construit les
     couches de projection sur les chaînes d'images que la frontière tient (le module `xr` n'a pas
     ces chaînes, il donne pose, champ et rectangle de chaque vue) ; les deux appels prennent le
     **jeton de soumission de la file principale** (invariant 6), comme une soumission ; tenu,
     l'appel est refusé par `gpu.queue_busy` sans rien faire, et l'appelant le refait sur son fil
     (`t3dd-xr-frame`, jamais un worker de frame). **La reprise** (retouches de l'amendement 7) :
     le jeton n'est tenu que le temps de l'appel natif d'une soumission, sans aucune attente
     dedans (invariant 6) ; l'appelant cède donc son tour (`std::thread::yield_now`, sans
     sommeil ni verrou) et refait l'appel, jusqu'à une borne qu'il tient de l'échéance que le
     runtime lui a donnée (l'heure d'affichage prédite, moins une marge) ; la borne passée,
     l'image est perdue et comptée. La marge et le compte sont des réglages et des comptes de
     `presentation.md`, demandés au §13.6 ; rien n'est ajouté au chemin d'une soumission, donc
     rien à un jeu sans casque. La même reprise vaut pour `acquire` et `present` d'une surface de
     runtime ;
   - `surface: GpuSurface`, de `SurfaceTarget::Runtime` : les images du runtime, vues au pluriel ;
     `acquire` y prend l'image (jeton de la file principale), puis attend que le compositeur l'ait
     rendue (`wait_image`, borné par le délai d'`acquire`, refusé sur un worker de frame :
     `gpu.wait_in_frame`) ; `present` y passe l'image dans la disposition que le runtime attend,
     sur la file principale, puis la rend au runtime (`release_image`, sous le même jeton) (P200).
5. **L'ordre de destruction** (P198, P113), tenu par la possession : (1) la surface du runtime
   finit : ses images sortent de la table à leur époque, par la file de retrait, puis ses chaînes
   d'images sont détruites ; (2) l'enveloppe de la session, le flot et l'attente se lâchent dans
   n'importe quel ordre : la dernière copie de la session détruit la session native (la session
   de la crate tient aussi son instance d'OpenXR, `SessionInner`, source de `openxr` 0.22.0 lu le
   2026-11-29) ; (3) la garde, lâchée **après** la destruction de la session (« la garde est
   lâchée après la destruction de la session, et peut servir à la sûreté », fiche de
   `create_session_with_guard`, lue), rend sa part du cœur ; (4) le dernier détenteur du cœur,
   l'appareil, une surface ou une session, le rend sans rien attendre (P194).
6. **Ce qui reste bloqué : le verrou, carte par carte** (retouches de l'amendement 7). Chaque
   crate-frontière tient la liste des lignes d'audit que **sa** fonction engage et qui ne sont
   pas encore lues pour **son** API, une constante de la crate :
   - `t3dd_vulkan_bridge` : P113, P196, P197, P199 ; et, pour la seule voie
     `XR_KHR_vulkan_enable2`, P202 et P203 en plus ;
   - `t3dd_d3d12_bridge` : P113, P196, P197 (la règle de Direct3D 12 sur la file), P200 (l'état
     attendu d'une image rendue au runtime : « le runtime peut avoir un comportement indéfini »
     s'il est faux) et P201 ;
   - `t3dd_metal_bridge` : P204, P205 et P206 (F34, point 7).

   Tant que la liste de sa carte n'est pas vide, la fonction refuse par `gpu.path_blocked {
   capability: "xr_session", reason: "liaison non auditée" }`, **avant de toucher à ses
   arguments** : `xr_adapter`, `create_xr_session` et F34 commencent par la même fonction de leur
   frontière, `xr_audit_gate() -> Result<(), BridgeError>`, qui ne lit que la constante ; la
   ligne `[xr_session]` de la table des chemins le dit. Une ligne ne sort de la liste que lue en
   entier pour cette carte, par le lot qui la lit (`vulkan-pont-xr`, `d3d12-pont-xr`,
   `metal-pont-xr`, §14), qui écrit au même commit la ligne de l'annexe ; une carte ne s'ouvre
   jamais par la lecture d'une autre. **L'essai** `xr_session_refused_until_audited` appelle
   `xr_audit_gate` sans instance ni runtime, sur toute machine où la crate a du contenu (DEC-117),
   et la fonction interne de la réalisation qui juge l'appareil (`realization` puis
   `downcast_ref`), sur un appareil du backend de référence, sans instance non plus ; l'essai de
   bout en bout, avec une instance d'OpenXR, tourne sur le runtime de simulation là où il tourne,
   sinon il est sauté et dit (§12). Coût : rien par image ; une session se crée hors image, une
   fois.
7. **Le casque d'Apple : les services de composition** (retouches de l'amendement 7 ; DEC-251
   appliquée par analogie, précision sans question, DEC-233). visionOS n'a pas d'OpenXR : un
   espace immersif s'y dessine par les services de composition d'Apple, dont chaque image donne
   des **textures Metal natives** (`cp_drawable_get_color_texture` et
   `cp_drawable_get_depth_texture` rendent un `id<MTLTexture>`, en-tête des images des services de composition, dans le SDK
   visionOS 27.2 de la machine, lu le 2026-11-29). Comme pour OpenXR, les objets natifs de la
   carte restent dans la frontière de `gpu.md` (invariant 1 du §10) : la fonction **F34** est à
   `t3dd_metal_bridge`, sous son option `xr`, avec la liaison `objc2-compositor-services` 0.3.2
   (Zlib OR Apache-2.0 OR MIT, crates.io lu le 2026-11-29 ; toutes ses fonctions sont non sûres :
   elles prennent des pointeurs bruts, docs.rs lu). Ce qu'elle fait :
   - `compositor_adapter(renderer)` : l'appareil que la couche impose (`cp_layer_renderer_get_device`,
     « the system uses the returned device to create the textures », en-tête lu), passé à
     `t3dd_gpu` comme l'adaptateur imposé de `RuntimeConstraints` ; sous Metal 4, la file que la
     couche impose (`cp_layer_renderer_get_mtl4_command_queue`) devient la file principale de
     l'appareil ouvert, parce qu'Apple demande de valider le command buffer « to the layer
     queue » avant de présenter (en-tête lu ; que cette file puisse être adoptée à l'ouverture :
     P206) ;
   - `create_compositor_session(&BridgeDevice, renderer, desc)` : la surface de runtime de la
     couche et `CompositorFrameGate`, qui tient la boucle d'une image de la couche (prendre
     l'image suivante, commencer et finir sa mise à jour et sa soumission, demander ses
     images), un fil à la fois (« isn't safe to be called concurrently », en-tête de l'image des services de composition, lu) ; elle
     rend à `presentation.md` les heures prédites et les vues comme de simples valeurs ;
   - `acquire` d'une telle surface inscrit les textures de l'image dans la table comme des
     images de runtime ; `present` encode la présentation dans le dernier command buffer de la
     file principale avant sa validation (Metal 3 : `cp_drawable_encode_present`, qui « aborts
     your app » si le command buffer est déjà validé) ou, sous Metal 4, après la validation sur
     la file de la couche (`cp_drawable_mtl4_encode_present`) ; les textures sortent de la table
     avant la fin de la soumission de leur image.

   Le système : visionOS 2 et plus ; l'en-tête la donne aussi sous macOS 26 (rendu d'un Mac vers
   un casque, `API_AVAILABLE(visionos(1.0), macosx(26.0))`) : même fonction, même verrou, refusée
   par son nom sous un macOS plus ancien. Lignes d'audit **P204** (la couche reçue), **P205** (les
   appels de la boucle et leur ordre), **P206** (les textures, la file et la présentation), toutes
   `non vérifiée` ; F34 est bloquée par son nom jusqu'à leur lecture (point 6). Comment une
   application en Rust reçoit la couche (Apple la donne par une scène SwiftUI, `CompositorLayer`)
   est à `presentation.md` (§13.6). Lot `metal-pont-xr`, après la porte de P1 (§14).

### 3.21 Temps GPU, marqueurs, diagnostic en trois étages, appareil perdu (T-GPU-16, T-GPU-7, T-EFX-24, EX-10, EX-11, EX-17, Q-7, Q-8)

**Temps GPU.** Une bande porte des **portées de temps** (`begin_timing(label)`,
`end_timing`), une par passe au moins. Par API : requêtes d'horodatage (Direct3D 12,
Vulkan), tas de compteurs de Metal 4 (Apple7) ou échantillons aux frontières d'étage de
Metal 3. Les valeurs reviennent par l'anneau de lecture, N images plus tard, et nourrissent :
les chronologies GPU du profileur (`GpuTimeline` de `workspace.md`, une par file native) ;
`FrameLoad::gpu_ns` et `PresentationClock::last_gpu_end` de `frame.md` (horloge GPU étalonnée
sur l'horloge monotone : étalonnage de Vulkan, de Direct3D 12, échantillonnage des horloges de
Metal, par la fonction F24 de la frontière, au point de service, une fois par
`gpu.timing.calibration_ms`) ; le budget en millisecondes des effets (T-EFX-24) ; le répartiteur (§3.22). Un fil de
forum signale un tas d'horodatages qui rend zéro sous Metal 4 (A10) : le lot Metal a un essai
pour ce cas, et retombe sur le début et la fin du command buffer.

**Étage 1, toujours actif, dans un jeu livré compris.** Un **anneau de marqueurs** par image
en vol : au début et à la fin de chaque passe, le GPU écrit l'identifiant de la passe et le
numéro de l'image. Direct3D 12 : écriture immédiate dans un tampon ; Vulkan : marqueur de
tampon de l'extension d'AMD ou points de contrôle de celle de NVIDIA quand ils sont lus, sinon
un remplissage de quatre octets ; Metal : étiquette de chaque encodeur et état d'exécution par
encodeur (option de command buffer), plus un remplissage de quatre octets dans le flux. Pour
une passe dont l'encodage est gardé, les marqueurs sont écrits par un petit lot propre à
l'image, soumis juste avant et juste après le lot gardé (§3.13) : le numéro de l'image reste
juste, et le lot gardé n'écrit jamais l'anneau. Coût
publié par B-GPU-11 ; `gpu.diag.markers` le règle (`passes` par défaut, `commands` en
développement, `off`). Les contrôles de génération de poignée et de bornes restent actifs
(Q-8). Les **étiquettes et groupes de débogage** posés dans l'encodage (les groupes de la bande,
l'étiquette de chaque encodeur sous Metal) sont des commandes de la bande, encodées par la
frontière (F16t de l'annexe du §10) : elle copie chaque chaîne dans une zone à elle, terminée par
un nul, et referme les groupes encore ouverts à la fin de chaque command buffer.

**Étage 2, en développement et en essai.** Validation des API (couches de validation Vulkan,
couche de débogage de Direct3D 12 et sa validation sur le GPU, validation de l'API et des
shaders de Metal), seule capable de voir une lecture par indice non déclarée ; et le
vérificateur strict (§3.9). Ce qui doit être choisi avant l'ouverture de l'appareil le dit :
la validation de Direct3D 12 et de Vulkan prend effet à la réouverture de l'appareil, celle
de Metal au lancement du processus (variable d'environnement posée par l'outil `t3dd` quand
le réglage est vrai) ; aucune ne demande de recompiler (EX-11).

**Étage 3, les mécanismes des API et les outils des fabricants.** DRED de Direct3D 12 (fil
d'Ariane automatique et faute de page, à poser avant l'appareil) ; `VK_EXT_device_fault` et le
rapport de liaison d'adresses (K6) ; erreur de command buffer et informations par encodeur
sous Metal. Les outils des fabricants (débogueur de plantage de NVIDIA, détective de plantage
d'AMD) sont des **crochets chargés s'ils sont présents**, jamais liés ni requis (DEC-156,
DEC-158), après lecture de leur licence. Ils s'initialisent avant la création de l'appareil, par la
frontière, dans l'ordre que leur bibliothèque demande (P136).

**Le rapport de panne** (EX-10, EX-17). Écrit en local (`gpu.crash.dir`), en JSON : appareil,
pilote, système ; type de faute et adresse quand l'API la donne ; **dernière passe commencée
et non finie** par file (anneau de marqueurs) ; ressources déclarées par la bande fautive, avec
leurs noms ; valeurs des compteurs ; compteurs de pipelines ; réglages effectifs. Rien n'est
envoyé (DEC-158) ; `gpu.crash.export` le copie où l'on veut.

**Appareil perdu** (CL-7, RHI-F13). Après le rapport, `gpu.lost.policy` choisit : `reopen`
(le défaut, décidé par DEC-241, question 2 du §13.4) arrête le module `gpu` et ceux qui le requièrent, puis
les rallume par l'hôte des modules de `core.md` ; chacun recrée ses ressources dans son
`install`, comme au premier démarrage ; au plus `gpu.lost.max_reopens` fois par session.
`stop` arrête proprement le jeu. Jamais l'arrêt brutal du processus.

**Pannes provoquées, et ce qu'un essai peut prouver** (`gpu.crash.simulate`, marque `test`).
Provoquer une panne ne doit jamais passer par un appel invalide. Or, sur Metal et sous Vulkan,
aucune source lue aujourd'hui ne donne un moyen permis de perdre l'appareil : qu'un shader valide
qui tourne au-delà du délai de garde du système perde l'appareil sans emploi incorrect n'est
établi par aucune page lue, et ce moyen n'est donc pas retenu. La promesse du §1 est réduite à
ce que des essais tiennent. Quatre genres, chacun là où il est permis :

- `hang` et `page_fault` : **backend de référence seulement**, qui simule la panne au milieu
  d'une passe. La chaîne entière (panne vue dans le délai, anneau recopié, rapport qui nomme la
  passe, politique appliquée) y est prouvée par `hang_is_reported_within_deadline` et
  `provoked_fault_names_the_pass`.
- `device_removed` : là où l'API offre de retirer l'appareil pour l'essai (Direct3D 12 : retrait
  volontaire de l'appareil, règle non relue aujourd'hui, lot `d3d12-L4`). Posé pendant une pause
  (ci-dessous), il prouve la chaîne sur une vraie API : `provoked_fault_names_the_pass` sous
  Direct3D 12.
- `pause_after_pass_begin` : **sur chaque API réelle, Metal compris**. La frontière soumet une
  passe d'essai faite de marqueurs, en deux temps. Le premier envoi (Vulkan, Direct3D 12) ou le
  premier encodeur du command buffer (Metal) écrit le marqueur de début ; la file attend ensuite,
  **entre deux envois** (Vulkan, Direct3D 12) ou **entre deux encodeurs** (Metal, hors de tout
  encodeur ouvert), une valeur que la frontière signale elle-même plus tard ; le second envoi ou
  encodeur écrit le travail et le marqueur de fin. La pause ne se pose donc **jamais au milieu
  d'une passe de rendu native**, qu'aucune API ne laisse enjamber une attente (P41) ; le nom du
  genre dit ce qu'il fait : le GPU s'arrête après le début d'une passe, avant son travail.
  Moyens permis :
  - Metal : l'attente d'un événement encodée dans le command buffer, qui suspend « les passes
    suivantes du buffer jusqu'à ce que l'événement atteigne la valeur » (fiche
    `encodeWaitForEvent(_:value:)` d'Apple, résultats de recherche, page non ouverte ; relue par
    le lot `metal-L4`) ;
  - Vulkan : l'attente d'un sémaphore à compteur soumise avant son signal, que le processeur pose
    ensuite (« wait-before-signal », tutoriel des sémaphores à compteur de docs.vulkan.org,
    résultats de recherche ; règle relue par le lot `vulkan-L4`) ;
  - Direct3D 12 : l'attente de la file sur une fence que le processeur signale (non relue, lot
    `d3d12-L4`).

  Pendant la pause, la frontière recopie l'anneau par lectures volatiles (F14), construit le
  rapport et vérifie qu'il nomme la passe commencée et non finie, puis signale la valeur (signal
  par le processeur). **Le fil qui la relâche de toute façon est le fil de veille de l'appareil**
  (§3.11) : il arme l'échéance `gpu.crash.pause_ms` comme celles des pannes, et signale la valeur
  à son réveil, même si le fil de l'essai s'est arrêté ; la destruction de l'appareil la signale
  aussi. Aucune file ne reste arrêtée, et la pause reste sous le délai de détection d'un blocage,
  le nôtre comme celui du système (réglage `gpu.crash.pause_ms`, §9). Essai `paused_pass_is_named_by_markers` : il prouve,
  sur chaque API, que les marqueurs s'écrivent, se relisent et nomment la passe. Il ne prouve pas
  que l'anneau reste lisible **après** une vraie perte : le §10 le laisse non vérifié (lots
  `*-L4`).

**Une vraie panne d'une vraie carte** n'est provoquée par aucun essai : elle se rattache quand
elle arrive, et son rapport porte `pass_tied` (vrai si l'anneau a nommé une passe ; faux sinon,
avec la raison : anneau illisible, aucune passe ouverte, marqueurs éteints). Les comptes de
pannes rattachées et non rattachées sont publiés par `gpu.status`, et l'événement
`gpu.crash.reported` porte `pass_tied`. Aucun taux de rattachement sur une vraie carte n'est
annoncé avant qu'une panne réelle soit relevée (essai `fault_report_says_whether_tied`). Un genre
demandé hors de l'API qui le permet est refusé par son nom (F32 de l'annexe du §10).

**Captures** (T-GPU-7). `gpu.capture.export` déclenche une capture de l'outil présent (Metal :
gestionnaire de captures, qui exige que le processus l'autorise au lancement ; RenderDoc par
son interface chargée si présent ; PIX par sa bibliothèque si présente), bloquée et dite sinon.

### 3.22 Le répartiteur processeur et carte graphique (module `offload`, DEC-173, DEC-174)

Ce que DEC-173 a posé en P1 (une tâche peut déclarer une version GPU, `gpu_variant`,
`ordonnanceur.md` §3.23 ; la boucle lit le temps GPU, `FrameLoad`) prend son code ici.

- **Mesure** : à chaque image, `FrameLoad` (temps processeur, temps GPU de la couche, période)
  et, pour chaque nœud à deux versions, son coût de chaque côté (temps des nœuds de
  l'ordonnanceur, portées de temps GPU étiquetées).
- **Décision** au point de service, avec hystérésis (`offload.hysteresis_ms`) : le temps
  libre du GPU va d'abord à l'image, puis aux **travaux de fond**, puis au soulagement du
  processeur ; jamais au-delà de `offload.gpu_headroom_permille` de la période ; jamais une
  relecture d'un résultat GPU dans la même image ; jamais un nœud au déterminisme exigé (refusé
  par l'ordonnanceur). Le coût du transfert compte : mémoire unifiée ou séparée (fait
  `gpu.unified_memory`).
- **Travaux de fond** (`GpuJob`) : le module de tâches de calcul partagé (T-PHY-9 : physique
  d'effets ; T-AUD-9 : travaux audio tolérant un bloc de retard ; T-EFX-29 : effets de fond ;
  T-ANI-11 : skinning et foules) : une bande de calcul sur la file `Background`, un budget en
  microsecondes, un résultat lu par l'anneau de lecture ou laissé sur le GPU ; soumis après
  l'image, jamais avant.
- **Bascule** : par une demande à l'ordonnanceur (choisir la version d'un nœud, §13.6), au
  point de service, jamais au milieu d'un pas.
- **Forcer ou épingler une version** (pour un banc, un essai, un agent qui veut un résultat
  reproductible) : la commande `offload.variant.set { node, variant: auto | cpu | gpu,
  dry_run? }` épingle la version d'un nœud à deux versions pour la session (`auto` rend la main
  au répartiteur), et le réglage à clé `offload.variant.pin` (clé : le nom du nœud) l'épingle
  dans un projet ou un profil. `offload.status` dit, pour chaque nœud, la version prise et si
  elle est épinglée, par qui (commande ou réglage). Une version GPU épinglée sur un appareil
  qui ne la porte pas est refusée par son nom (`offload.variant_unavailable`) ; un nœud au
  déterminisme exigé refuse toute version GPU (l'ordonnanceur le dit).
- Commandes `offload.status`, `offload.job.list`, `offload.variant.set` ; réglages `offload.*` (§9).

### 3.23 L'interface d'un backend, la console (DEC-148 point 4)

Un backend implémente **un petit nombre de traits objets**, appelés à des frontières froides
(D14 : aucun générique public entre crates) :

| Trait | Appelé | Ce qu'il fait |
|-------|--------|---------------|
| `GpuBackend` | au démarrage, au changement d'adaptateurs | lister les adaptateurs, leurs capacités et identités ; ouvrir un appareil |
| `DeviceBackend` | création et rendu d'objets (hors image ou au point de service) ; par bloc de bandes (encodage natif) ; par soumission ; par le fil de veille | créer, retirer et rendre tas, ressources, vues, échantillonneurs, pipelines, structures, surfaces (la preuve du rendu est à elle, §3.12) ; écrire une case de table ; **encoder un bloc de bandes** ; soumettre ; attendre l'une de plusieurs valeurs avec délai ; lire les valeurs atteintes ; lire marqueurs, fautes et horodatages |
| `SurfaceBackend` | par la présentation | acquérir, présenter, recréer, lire les horodatages |

Tout le reste (sous-allocation, tables, files repliées, bandes, retrait, anneaux, vérificateur,
rapports, commandes, réglages) est **commun** et n'est jamais réécrit par un backend. Un
backend de console vit dans le dépôt du constructeur, sous sa licence (DEC-148 point 4), et
se branche par `GpuBackend`. Pour le prouver juste, `t3dd_gpu::conformance` est un **jeu
d'essais de conformité** que tout backend joue (derrière l'option `conformance` de `t3dd_gpu`,
que seuls les essais des réalisations activent, comme `reference-backend` : absent d'un jeu
livré, il ne pèse rien dans son binaire, DEC-101) : bandes de référence (copies, effacements,
coupures, compteurs, lots indirects, retrait, lectures), résultats comparés par empreinte à
ceux du backend de référence. Les trois backends de P2 le jouent en CI (lavapipe, WARP) et sur
la machine de mesure (Metal).

### 3.24 Le contrat d'une réalisation WebGPU (chemin 2 de l'export, T-WEB-12 à T-WEB-14)

Le contrat admet une réalisation WebGPU sans rien changer ailleurs : capacité de liaison
`Bounded` (tableaux, atlas, groupes en nombre borné, au lieu des tables par indice), une seule
file (les quatre files logiques repliées), limites demandées à l'ouverture et lues ensuite,
familles de pipelines par capacité, pas de rayons, de mesh ni de tessellation (refus nommé à
l'export, T-NON-65), coût d'un appel d'API publié au profileur (T-WEB-14). En P2, un **profil
de capacités simulé** de ce genre fait tourner le jeu d'essais de conformité sur le backend de
référence, pour que le moteur ne suppose jamais les tables par indice. La réalisation elle-même
est un lot de `export-web-webgpu.md` (P8b), comme DEC-215 l'a décidé (§13.1).

## 4. API publique

Esquisses de signatures, en anglais comme le code. Aucun générique public entre crates :
les seuls traits sont des traits objets appelés à des frontières froides (§3.23), et le chemin
chaud (enregistrer) est fait de types concrets de `t3dd_gpu`.

```rust
// t3dd_gpu — identities and capabilities
pub struct GpuSystem;                                          // one per process, made by the module's install
impl GpuSystem {
    pub fn adapters(&self) -> &[GpuAdapterInfo];
    pub fn reread_adapters(&mut self) -> Result<AdapterChange, GpuError>;   // off-frame
    pub fn open(&mut self, adapter: AdapterId, options: &DeviceOptions) -> Result<GpuDevice, GpuError>;
    pub fn realization(&self) -> &dyn core::any::Any;          // cold; the backend's as_any, never the trait (amendment 7 touch-ups)
}
pub struct AdapterId(pub u64);                                 // stable across a session; LUID, registry id or vendor+device+index
pub enum AdapterKind { Integrated, Discrete, Software, Virtual }
pub struct GpuAdapterInfo { pub id: AdapterId, pub kind: AdapterKind, pub name: NameId, pub driver: DriverIdentity,
                            pub unified_memory: bool, pub floor: FloorVerdict, pub displays: Box<[DisplayId]> }  // no cap: read off-frame
pub enum FloorVerdict { Meets, Below { missing: &'static str } }   // refused by name, never chosen silently
pub struct DriverIdentity { pub vendor: u32, pub device: u32, pub driver_version: u64, pub os_version: u64, pub api: GpuApiLevel }
pub enum GpuApiLevel { Metal4, Metal3, Vulkan13, Vulkan14, D3d12Sm66, Reference }
pub enum PathState { Taken(PathId), Forced(PathId), Blocked { capability: &'static str, reason: &'static str } }
pub struct GpuCapabilities { /* limits, families, queues, memory, one PathState per technique of §3.5 */ }

// devices, queues, timelines
pub struct GpuDevice { /* backend: Box<dyn DeviceBackend>, tables, heaps, rings, retire queue, watcher */ }
pub enum QueueRole { Main, Compute, Copy, Background }
pub struct TimelinePoint { pub role: QueueRole, pub value: u64 }
impl GpuDevice {
    pub fn capabilities(&self) -> &GpuCapabilities;
    pub fn completed(&self, role: QueueRole) -> u64;           // one relaxed atomic load
    pub fn arm_wake(&self, point: TimelinePoint, wake: &WakeHandle);   // the watcher wakes `wake` once the point is reached
    pub fn wait_until(&self, point: TimelinePoint, timeout: NanoDuration) -> Result<(), GpuError>; // tools only: gpu.wait_in_frame on frame workers and the conductor
    pub fn mark_loading_done(&self);                           // C-3: pipelines created from now on are counted
    pub fn realization(&self) -> &dyn core::any::Any;          // cold; only the realization names its device type (pub(crate)) and can downcast it
}

// memory and resources (creation off-frame or at the service point; never inside a tape)
pub enum MemoryKind { Device, Upload, Readback, DeviceVisible }
define_handle! { pub struct BufferId; }  define_handle! { pub struct TextureId; }
define_handle! { pub struct PipelineId; } define_handle! { pub struct AccelId; } define_handle! { pub struct HeapId; }
pub struct BindIndex(pub u32);  pub struct SamplerIndex(pub u32);
pub struct BufferDesc { pub bytes: u64, pub kind: MemoryKind, pub usage: BufferUsage, pub account: MemoryAccount, pub name: NameId }
pub struct TextureDesc { /* extent, format, mips, layers, samples, usage, transient: bool, account, name */ }
pub struct Placement { pub heap: HeapId, pub offset: u64 }   // render-graph aliasing
pub enum ResourceState { Ready, AwaitingResidency }  // AwaitingResidency: Metal, own allocation, before the service point that commits it; Direct3D 12, evicted, before the service point that makes it resident again (P151); Vulkan and the reference backend: always Ready (amendment 2 line 11)
impl GpuDevice {
    pub fn create_buffer(&self, desc: &BufferDesc, at: Option<Placement>) -> Result<BufferId, GpuError>;  // placed: nameable at once; own allocation under Metal: nameable once buffer_state (texture_state) says Ready (after the next service point); a command naming it earlier is skipped and counted (gpu.not_resident_yet), a view on it reads the neutral view, and the next image is requested (ImageRequestHandle::request_all of frame.md, amendment 2 line 11, amendment 3 line 5)
    pub fn create_texture(&self, desc: &TextureDesc, at: Option<Placement>) -> Result<TextureId, GpuError>;  // same residency rule as create_buffer
    pub fn create_view(&self, view: &ViewDesc) -> Result<BindIndex, GpuError>;          // gpu.table_full when full
    pub fn create_sampler(&self, desc: &SamplerDesc) -> Result<SamplerIndex, GpuError>;
    pub fn create_heap(&self, desc: &HeapDesc) -> Result<HeapId, GpuError>;
    pub fn buffer_state(&self, id: BufferId) -> ResourceState;    // one atomic read through DeviceBackend::is_ready (amendment 2 line 11)
    pub fn texture_state(&self, id: TextureId) -> ResourceState;  // same
    pub fn destroy(&self, object: GpuObject);                  // any thread; retired after every queue passed (§3.12)
    pub fn create_pipeline(&self, desc: &PipelineDesc<'_>) -> PipelineId;                // Pending at once; built off-frame; desc holds SealedArtifact values only
pub struct VerifiedPackage { /* built only by the boundary (verify_package): the signed table whose Ed25519 signature it checked (key fixed at build: gpu.shader.trust_key), keyed by the BLAKE3 hash of the table bytes; per artifact: its hash and the capability bits it requires */ }
pub struct SealedArtifact<'p> { /* artifact bytes + &'p VerifiedPackage + its index in the table; at creation the boundary hashes the bytes against the table and compares the required capabilities with those enabled at open */ }
    pub fn pipeline_state(&self, id: PipelineId) -> PipelineState;                       // Pending | Ready | Failed { error }
    pub fn export_allocation(&self, buffer_or_texture: GpuObject) -> Result<ExportableAllocation, GpuError>;
    pub fn import_allocation(&self, from: &ExportedHandle) -> Result<GpuObject, GpuError>;
}

// tapes and recording (hot path: concrete types, no allocation, no destructor per command)
pub struct CommandTape { /* chunk ids; header: pass id, declared resources and accesses, timing labels */ }
pub struct PassRecorder<'t> { /* the tape being written, the upload chunk being filled */ }
impl GpuDevice {
    pub fn begin_render(&self, pass: &RenderPassDesc<'_>, header: &PassHeader<'_>) -> Result<PassRecorder<'_>, GpuError>;
    pub fn begin_compute(&self, header: &PassHeader<'_>) -> Result<PassRecorder<'_>, GpuError>;
    pub fn begin_copy(&self, header: &PassHeader<'_>) -> Result<PassRecorder<'_>, GpuError>;
}
impl PassRecorder<'_> {
    pub fn cuts(&mut self, cuts: &[SyncCut]);
    pub fn set_pipeline(&mut self, pipeline: PipelineId) -> Result<(), GpuError>;          // gpu.pipeline_not_ready
    pub fn push_data(&mut self, bytes: &[u8]) -> Result<(), GpuError>;                    // at most gpu.push_data_bytes
    pub fn upload(&mut self, bytes: usize) -> Result<UploadSlice<'_>, GpuError>;           // gpu.upload_full
    pub fn draw(&mut self, draw: &DrawArgs);
    pub fn draw_indirect(&mut self, batch: &IndirectBatch);   // level 1 everywhere (§3.15)
    pub fn draw_mesh(&mut self, groups: [u32; 3]);  pub fn draw_mesh_indirect(&mut self, batch: &IndirectBatch);
    pub fn dispatch(&mut self, groups: [u32; 3]);   pub fn dispatch_indirect(&mut self, args: BufferRange);
    pub fn next_phase(&mut self) -> Result<(), GpuError>;     // tile phases of one render pass (§3.16)
    pub fn copy_buffer(&mut self, copy: &BufferCopy);  pub fn copy_texture(&mut self, copy: &TextureCopy);
    pub fn build_accel(&mut self, build: &AccelBuild);
    pub fn begin_timing(&mut self, label: TimingLabel);  pub fn end_timing(&mut self);
    pub fn read_back(&mut self, ring: &ReadbackRing, from: ReadSource) -> Result<ReadTicket, GpuError>;
    pub fn finish(self) -> Result<CommandTape, GpuError>;      // GpuError::TapeFull { dropped, chunks }: never half a pass
}
impl CommandTape { pub fn keep(self) -> Result<KeptTape, GpuError>; }  // reused while unchanged (D16); refused if it writes a readback slot
pub struct IndirectBatch { pub args: BufferRange, pub count: BufferRange, pub max_count: u32, pub stride: u32 }
pub enum SyncCut {
    Stages { before: StageMask, after: StageMask, before_access: AccessMask, after_access: AccessMask },
    Layout { texture: TextureId, range: SubresourceRange, from: Layout, to: Layout },
    Alias { before: Option<GpuObject>, after: GpuObject },
    Handoff { object: GpuObject, from: QueueRole, to: QueueRole },
    Discard { texture: TextureId },
}

// submission (exclusive node of the image graph), watcher, readback
pub struct SubmitTask { /* ExclusiveTask of ordonnanceur.md: encodes nothing, submits blocks in queue order */ }
pub struct NativeEncodeTask { /* FrameTask: whole tapes grouped into balanced blocks by word count over the applied frame worker count (Scheduler::worker_counts, at least 1); one native command buffer per block */ }
pub struct HandleTable { /* concrete: generation check and native slot lookup, inlined; no virtual call per handle */ }
impl HandleTable { #[inline] pub fn resolve(&self, word: HandleWord) -> Resolved; }   // Live(NativeSlot) | Stale | Retiring
pub struct Submission<'a> { pub role: QueueRole, pub tapes: &'a [TapeRef], pub waits: &'a [TimelinePoint] }
pub struct ReadbackRing { /* cases of Readback memory, reserved at creation */ }
impl ReadbackRing { pub fn try_take(&self, ticket: ReadTicket) -> ReadOutcome<'_>; }  // Ready(MappedRead) | NotYet | Lost; never waits
// MappedRead derefs to &[u8]; made by the boundary only once the writing batch is complete; while it lives no batch writing the slot is submitted (§3.13)
pub struct RangeBuffer { /* durable Device buffer cut in ranges (T-ANI-11) */ }

// surfaces (policy: presentation.md)
pub struct GpuSurface { /* owns its SurfaceTarget: the window cannot be dropped before the surface; Send, not Sync */ }
pub trait SurfaceWindow: raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle + Send + Sync {}
impl GpuDevice { pub fn create_surface(&self, target: SurfaceTarget, desc: &SurfaceDesc) -> Result<GpuSurface, GpuError>; }
pub enum SurfaceTarget { Window(Box<dyn SurfaceWindow>), Runtime(RuntimeImages), Offscreen }   // owned, off-frame
impl GpuSurface {
    pub fn formats(&self) -> &[SurfaceFormat];                 // formats, colour spaces, modes announced
    pub fn acquire(&mut self, timeout: NanoDuration) -> Result<Option<SurfaceImage>, GpuError>; // None: none free yet, counted; Metal: timeout ignored and said so (gpu.surface.list shows the acquisition bound as the layer's), the layer's own bound (one second, allowsNextDrawableTimeout set true at creation), the wait measured by two CACurrentMediaTime reads and counted by the bridge; with a link, never waits (amendment 5 line 8)
    pub fn present(&mut self, output: TextureId, image: SurfaceImage, compose: Option<&CommandTape>, target: Option<MonotonicInstant>) -> Result<PresentTicket, GpuError>; // ticket carries the engine frame number
    pub fn resize_layer(&mut self, extent: Extent2d, main: MainThreadToken) -> Result<(), GpuError>;   // Apple: main thread only; MainThreadToken (ours, !Send, !Sync, every platform): Some only on the main thread under Apple, always Some elsewhere; the bridge re-checks with objc2 itself
    pub fn presented_times(&self) -> &[PresentedTime];         // brought to the engine's monotonic clock; under Metal the bridge gives its ring in two parts, oldest first, and metal-L1 converts only the new times into this history, kept in one piece (each time written twice, in a buffer of twice the history, the window of the last ones read whole; amendment 6)
    pub fn counters(&self) -> SurfaceCounters;                 // missed acquisitions, dropped presents, lost
    pub fn display_link(&mut self, desc: &DisplayLinkDesc, sink: DisplayLinkSink, main: MainThreadToken)
        -> Result<DisplayLinkControl, GpuError>;               // Metal; gpu.path_blocked elsewhere; a second call ends the first link (amendment 3 line 1)
    pub fn link_update(&mut self) -> Option<LinkUpdate>;      // present thread: the newest update, popped from a one-place sink the delegate force-pushes into (the newest wins, the one before is let go and counted); its image is held for acquire; never waits (amendment 4 line 1; amendment 8 line 1); starts the turn: the presented times are read here, not again by acquire nor present (amendment 8 line 2)
    // display_link: refused by gpu.surface.target_time_with_link while a presentation at a time waits; present: an image whose size or format no longer matches is released, gpu.surface.image_stale (amendment 5 line 15)
    // SurfaceCounters: missed and expired acquisitions, dropped presents, lost, link images replaced (in the sink or held, one count, amendment 8 line 1), past target times, skipped and overwritten presentation times, delegate calls off the main thread (amendment 5 lines 13 and 15)
}   // present: while the surface has a live link, any target time or minimum duration is refused before the native call, gpu.surface.target_time_with_link (amendment 4 line 2)
pub struct DisplayLinkSink { pub wake: std::thread::Thread }  // the thread the delegate unparks after every update (deposited, or replacing the one before: amendment 8); Send + Sync; no code of the caller runs on the main thread
pub struct LinkUpdate { pub render_deadline: MonotonicInstant, pub target_display: MonotonicInstant }  // targetTimestamp and targetPresentationTimestamp, on the engine's monotonic clock: the bridge gives Core Animation seconds (f64), metal-L1 converts (amendment 5 line 11)
pub struct DisplayLinkDesc { pub latency_frames: u8, pub rate: FrameRateRange }   // latency 1 or 2 (APPLE_LINK_LATENCY_FRAMES, P155)
pub struct FrameRateRange { pub minimum_hz: f32, pub maximum_hz: f32, pub preferred_hz: Option<f32> }  // finite, positive, minimum <= preferred <= maximum
pub struct DisplayLinkControl { /* the link, not the surface: rank and generation of its entry in the bridge's main-thread table; Send + Sync by its fields, no mark */ }
impl DisplayLinkControl {                                      // main thread only; one message to the link per call, nothing per image
    pub fn set_paused(&self, paused: bool, main: MainThreadToken) -> Result<(), GpuError>;
    pub fn set_latency(&self, frames: u8, main: MainThreadToken) -> Result<(), GpuError>;            // gpu.surface.link_out_of_bounds
    pub fn set_rate_range(&self, range: FrameRateRange, main: MainThreadToken) -> Result<(), GpuError>;  // gpu.surface.link_out_of_bounds
}   // every call: gpu.not_main_thread off the main thread; gpu.surface.link_ended once its surface is destroyed or its link replaced

// diagnostics
pub struct PassMarkers { /* one ring per image in flight, written by the GPU at pass begin and end */ }
pub struct CrashReport { /* JSON-serialisable: device, driver, fault, last pass per queue, resources, timelines, settings */ }

// backend contract (§3.23): trait objects at cold boundaries only
pub trait GpuBackend: Send {
    fn adapters(&mut self) -> Result<Vec<GpuAdapterInfo>, GpuError>;               // off-frame, may allocate
    fn open(&mut self, adapter: AdapterId, options: &DeviceOptions) -> Result<Box<dyn DeviceBackend>, GpuError>;
    fn as_any(&self) -> &dyn core::any::Any;                    // cold: read through GpuSystem::realization only (xr_adapter, amendment 7)
}
// DeviceOptions gains `runtime: Option<RuntimeConstraints>` (amendment 7): plain values read from the XR runtime by the
// module `xr` — instance and device extension names, API version bounds, imposed adapter — no type of OpenXR in t3dd_gpu
pub struct RuntimeConstraints { pub instance_extensions: Box<[NameId]>, pub device_extensions: Box<[NameId]>,
                                pub api_version: (u32, u32), pub adapter: Option<AdapterId> }
pub struct DeviceId(u64);   // boundary instance id: process-wide counter, new at every open (reopen included), never reused
pub struct NativeSlot { rank: u32, generation: u32, device: DeviceTag }   // fields private to the boundary; DeviceTag = low 32 bits of DeviceId, opens refused past u32::MAX
// NativeBatch, KeptBatch, EpochGuard, MappedRead, KeptObjects, SurfaceImage carry the DeviceId of the device that made them;
// every boundary call that receives one compares it first (one integer comparison) and refuses with gpu.wrong_device.
pub trait DeviceBackend: Send + Sync {
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError>;  // views: the boundary writes the descriptor into the given case itself and records the link view -> resource
    fn retire(&self, slot: NativeSlot) -> Result<(), GpuError>; // stale slot (wrong generation or device) or already retiring: refused, nothing marked
    fn release(&self, slot: NativeSlot) -> Result<(), NotYet>; // the proof is here: epochs, dependants, then null written and a second wait (§3.12)
    fn service(&self);                                          // once per service point: advances the epoch if the previous one is closed (§3.12 point 3)
    fn encode(&self, block: &[&CommandTape], handles: &HandleTable, out: &mut NativeBatch) -> EncodeReport;  // one call per block
    fn submit(&self, queue: NativeQueue, batches: &mut BatchList, waits: &[NativeWait]) -> Result<u64, GpuError>;  // drains the list (reused, reserved: no allocation): each batch moved out once; returns the value the boundary signals (next of that native queue); waits are taken here, never when a batch opens, each checked against the value already submitted on its queue (Metal 3: a wait-only command buffer committed just before, amendment 2 line 3)
    fn resubmit_kept(&self, queue: NativeQueue, kept: &KeptBatch, waits: &[NativeWait]) -> Result<u64, KeptStale>;  // device, pending state, then retirements (§3.10); returns the signalled value
// NativeQueue: index into this device's native queues, checked against their count; NativeWait { queue, value }: value checked to be already
// submitted on that queue and within the device's timeline limit. Neither carries a DeviceId: an index from another device can only name
// one of this device's own queues and an already submitted value, which is a valid call (wrong waiting, never an invalid API call).
    fn wait_any(&self, armed: &[NativeWait], timeout: NanoDuration) -> WaitOutcome;  // the watcher thread only
    fn completed(&self, queue: NativeQueue) -> u64;
    fn read_fault(&self, out: &mut FaultInfo);                 // device fault, DRED, encoder status
    fn is_ready(&self, slot: NativeSlot) -> bool;              // residency of an object (Metal: the ready bit of its state word; Direct3D 12: not evicted; others: true) (amendment 2 line 11)
    fn as_any(&self) -> &dyn core::any::Any;                    // cold, never on the path of an image; read through GpuDevice::realization only (amendment 7)
}

// t3dd_gpu_vulkan and t3dd_gpu_d3d12, Cargo feature `xr` only, enabled by t3dd_xr alone (amendment 7; §3.20 "la session d'un casque")
pub fn xr_adapter(system: &GpuSystem, instance: &openxr::Instance, system_id: openxr::SystemId) -> Result<AdapterId, GpuError>;
pub fn create_xr_session(device: &GpuDevice, instance: &openxr::Instance, system: openxr::SystemId, desc: &XrSessionDesc)
    -> Result<XrSessionParts, GpuError>;   // gpu.path_blocked { capability: "xr_session" } while the audit list of its card is not empty (§3.20 point 6), or for a device of another realization
pub struct XrSessionParts { pub session: XrSession, pub waiter: openxr::FrameWaiter, pub frames: XrFrameGate, pub surface: GpuSurface }
// XrSession: the session of the bridge's API, wrapped; no swapchain creation, no frame begin or end (P197).
// XrFrameGate: begin(), end(display_time, &[XrViewLayer], blend) under the submission token of the main queue; gpu.queue_busy if held.
// GpuSurface of SurfaceTarget::Runtime(RuntimeImages): RuntimeImages is made by a realization only.

// t3dd_gpu_metal, Cargo feature `xr` only, enabled by t3dd_xr alone (amendment 7 touch-ups; §3.20 point 7; visionOS, macOS 26)
pub fn compositor_adapter(system: &GpuSystem, renderer: &CompositorRenderer) -> Result<AdapterId, GpuError>;
pub fn create_compositor_session(device: &GpuDevice, renderer: CompositorRenderer, desc: &CompositorSessionDesc)
    -> Result<CompositorSessionParts, GpuError>;   // gpu.path_blocked { capability: "xr_session" } while P204 to P206 are not read
pub struct CompositorSessionParts { pub frames: CompositorFrameGate, pub surface: GpuSurface }
// CompositorRenderer: the layer renderer received from presentation.md's shell, wrapped by the bridge (P204).
// CompositorFrameGate: next frame, update, submission, drawables; one thread at a time; plain predicted times and views out (P205).

// t3dd_offload (module `offload`)
pub struct GpuJob { pub label: TimingLabel, pub budget: NanoDuration, pub tape: KeptTape, pub result: JobResult }
pub trait OffloadSink: Send { fn submit_job(&mut self, job: GpuJob) -> Result<JobTicket, OffloadError>; }
```

`WakeHandle`, `FrameLoad` et `ImageRequestHandle` (amendement 13, point 91 ; ici, amendement 3,
ligne 5) viennent de `frame.md` ; `MemoryAccount`, `NameId`,
`NanoDuration`, `define_handle!` de `core.md` ; `ExclusiveTask`, `FrameTask`,
`WorkerLocal` d'`ordonnanceur.md`. `GpuAdapterInfo` est rendu dans un `Vec` par le backend au
démarrage seulement (hors image), avec la liste de ses écrans sans plafond. `SurfaceWindow`
est réalisé par le type de fenêtre de `presentation.md` (§13.6). `HandleTable` est un type
concret de `t3dd_gpu`, que les réalisations reçoivent par référence : elles dépendent déjà de
`t3dd_gpu`, aucun générique public n'est nécessaire, et la résolution d'une poignée est une
lecture et une comparaison en ligne.


## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| ouverture de l'appareil, lecture des capacités, création des tables, tas, anneaux, fil de veille | tâche de préparation du module (`prepare`, bande `Deferred`), puis `install` (nœud S3 du lot de service) | au démarrage et à la réouverture | aucune avec l'image |
| création, retrait et rendu d'objets natifs | création : tâches de fond ; retrait : le fil qui détruit ; rendu : point de service | hors image | file de retrait sans verrou ; cases par file sans verrou ; table des objets natifs de la frontière sans verrou (§10, invariant 5) |
| création de pipelines | tâches de fond (`Deferred`) ; file de qualité de service du compilateur de Metal 4 | au chargement | état atomique du pipeline |
| enregistrement des bandes | workers de frame, une tâche par passe ou par lot de passes (render graph) | dans le lot d'image | aucune : chaque tâche possède sa bande |
| encodage natif des bandes | workers de frame, nœud parallèle `NativeEncodeTask` (blocs équilibrés, §3.10) | dans le lot d'image, après l'enregistrement | réservoirs natifs par worker (`WorkerLocal`) |
| vérification stricte (développement) | nœud exclusif, avant la soumission | dans le lot d'image | sérielle par nature (ordre des files) |
| soumission | nœud exclusif `SubmitTask` | fin du lot d'image | jeton de soumission par file native (atomique) |
| veille des compteurs, détection de panne | fil `t3dd-gpu-watch-<n>` (un par appareil, `Sleeping`) | quand une valeur armée est atteinte ou une échéance de panne passe | atomiques ; `WakeHandle::wake` |
| rendu des objets retirés, lecture des horodatages, budget mémoire | point de service (lot de service) | entre deux lots | entrée possédée du lot |
| acquisition et présentation | le fil que `presentation.md` choisit | au dernier moment | jeton de soumission |
| répartiteur (`offload`) | nœud du lot de service | au point de service | — |

**Place dans le recouvrement des étages (D3).** Pendant que la piste calcule les pas de
l'image N+1 et que le lot d'image prépare et enregistre l'image N, le GPU exécute l'image N-1 :
la couche n'ajoute **aucune** attente entre ces étages. La borne d'images en vol est tenue par
la présentation à partir des compteurs (`completed`) : le conducteur ne lance pas l'image
N+2 tant que le compteur de N n'est pas atteint, et il est réveillé par le fil de veille quand
il l'est (`arm_wake`). La couche ne se sert pas du port de fin des lots de `frame.md` : la
capacité de ce port ne change pas (réponse à `frame.md` §6).

**Fils qui ne sont pas les nôtres.** Les pilotes et les bibliothèques du système créent leurs
propres fils (le compilateur de Metal 4, la couche de présentation, la file de distribution de l'écouteur
d'événements de Metal qui réveille le fil de veille, §3.11, les pilotes Vulkan et Direct3D 12). Notre code n'en crée aucun hors de l'ordonnanceur (`07-conventions-rust.md`) ;
ces fils-là sont hors de notre portée, et le rapport de chantier les liste comme tels.

**Points de synchronisation, et pourquoi chacun existe.** La soumission est sérielle parce
que l'ordre des files l'est ; le vérificateur est sériel parce qu'il rejoue cet ordre ; le
rendu des objets retirés est au point de service parce qu'il s'y fait en série, dans l'ordre
de la file de retrait ; il peut croiser un encodage en cours sans danger : la frontière ne
libère un objet qu'après la clôture de l'époque des lots qui ont pu le nommer (§3.12). Il n'y a
aucun rendez-vous entre l'enregistrement et l'encodage natif (contre RHI-F3, CL-2, CL-3).


## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin d'une image ? |
|--------|------------|--------------|-----------------------------|
| morceaux de bandes | réservoir de l'appareil, `gpu.tape.chunks` morceaux de `gpu.tape.chunk_bytes`, réservés à l'ouverture ; file de morceaux libres `BoundedQueue` | une bande ; gardée tant que la passe est inchangée | une prise et un rendu atomiques par morceau ; **aucune allocation** |
| anneau d'envoi | région `Upload` ou `DeviceVisible` par image en vol | jusqu'au compteur de l'image | un ajout atomique par morceau |
| anneaux de lecture | cases `Readback` réservées à leur création ; sous Metal, chaque anneau est un objet de la table, créé hors image par `create_readback_ring` (amendement 5, ligne 5) | jusqu'à la lecture ; l'anneau, jusqu'à ce que ses cases soient libres | aucune allocation |
| table de liaison de la frontière Metal | 20 octets par case, en trois tableaux réservés à l'ouverture (amendement 5, ligne 2) | l'appareil | aucune allocation |
| réservoirs de réserves de la frontière Metal | une `ArrayQueue` par réservoir, réservée à sa création (amendement 5, ligne 3) | l'appareil | une prise et un rendu atomiques ; aucune allocation |
| tables de liaison | une allocation GPU à l'ouverture ; file de cases libres réservée | appareil | écriture de descripteur hors image ou au point de service |
| métadonnées des tas | `Pool` par tas, réservé à sa création | tas | allocation et libération en temps constant, sans tas du processeur |
| poignées | `Pool` par genre d'objet (`core.md`), taille réglée par `gpu.objects.*` | jusqu'au rendu | lecture de génération |
| réserves de fond et de secours | `gpu.pools.background` et `gpu.pools.spare` réserves créées à l'ouverture, files de réserves libres sans verrou | le temps d'un lot de fond, ou d'une image | une prise atomique par lot de fond ou par réserve occupée ; réservoir vide : refus, croissance au point de service suivant (§3.10) |
| réserves des formes gardées (Vulkan, Direct3D 12) | `gpu.kept.pools` réserves de command buffers ou allocateurs, créés à l'ouverture, file de réserves libres sans verrou | tant que la forme gardée vit ; remises à zéro à son rendu | une prise atomique quand une bande devient gardée |
| anneau de relevés des époques (frontière) | tableau réservé à l'ouverture, `gpu.epoch.snapshots` entrées d'une valeur de 64 bits par file native | jusqu'à ce que le GPU atteigne le relevé | une écriture par point de service |
| table des objets natifs (frontière) | tableau de cases réservé à l'ouverture pour `gpu.objects.*` objets (Metal, Direct3D 12 : une case `ArcSwapOption` et un `Arc` par objet, alloué à sa création ; Vulkan : un `AtomicU64`), pile de cases libres sans verrou, deux compteurs d'époque (§10, invariant 5) | jusqu'au rendu accepté | une lecture de case par objet nommé ; par lot encodé ou resoumis, une ouverture (un ajout et deux lectures atomiques) et une fermeture (un retrait) du jeton d'époque ; par case de lecture, un mot d'état changé par comparaison et échange |
| lots natifs gardés (Metal : tampons indirects) | Vulkan, Direct3D 12 : le command buffer de l'image, gardé ; Metal : tampon indirect créé et encodé **sur une tâche de fond** quand la bande devient gardée (jamais dans l'image ; d'ici là, la bande est réencodée) ; liste des objets nommés en direct, bornée par la bande | tant que la bande est gardée | une lecture atomique du compteur de retraits par resoumission |
| file de retrait | anneau réservé, `gpu.retire.capacity` demandes | jusqu'au compteur | une poussée par destruction |
| réservoirs natifs par worker | `WorkerLocal` (ordonnanceur), un par worker et par image en vol | appareil | remis à zéro au compteur |
| anneau de marqueurs | un petit tampon `Readback` par image en vol (`gpu.diag.marker_slots` passes) | appareil | écrit par le GPU |
| vérificateur strict (développement) | tables par sous-ressource, réservées pour `gpu.validate.max_subresources` | appareil | développement seulement ; hors de la fenêtre de C-2 en développement, présent dans le test C-2 d'un hôte de développement avec le réglage éteint |
| rapports de panne | tas, après la panne | — | jamais en régime |

**Budget en régime établi : 0 allocation du tas** (C-2), y compris pour l'enregistrement,
l'encodage natif, la soumission, la veille, les lectures et le rendu des objets retirés ; 0 verrou ;
aucune entrée-sortie. Les seules allocations sont à l'ouverture, au chargement, à la
croissance d'un anneau (au point de service, comptée, hors de la fenêtre de C-2), et à la
panne.

**Ce que coûtent les passages** (cibles proposées, **estimations**, à confirmer par les bancs
du §12 sur la machine de mesure ; aucune n'est une mesure) :

| Passage | Cible proposée |
|---------|----------------|
| enregistrer une commande | ≤ 10 ns (quelques mots écrits) |
| encoder une commande en natif (Metal 4) | ≤ 60 ns ; une bande gardée : 0 sous Vulkan et Direct3D 12, une exécution de tampon indirect par bande sous Metal |
| soumettre une image de 50 bandes | ≤ 20 µs de processeur, tous fils |
| image où rien n'est soumis | 0 appel au backend, 0 réveil du fil de veille |
| réveil du fil de veille par image | un réveil, ≤ 5 µs de processeur |
| marqueurs de passe (étage 1) | ≤ 1 % du temps GPU d'une image de 50 passes (B-GPU-11) : un **budget de coût** que le banc vérifie, pas un seuil de choix entre deux options (DEC-130) |

**Quand rien ne change** (D16) : aucune bande n'est réécrite (gardées), aucune n'est
réencodée là où l'API garde l'encodage, rien n'est soumis si la présentation ne redessine
pas, le fil de veille dort sans délai, aucune lecture n'est demandée. Une scène immobile
**présentée** à la cadence de l'écran ne coûte que la soumission des lots natifs gardés.


## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucune référence comptée, aucun graphe d'objets : poignées générationnelles dans des `Pool` ; les objets natifs ne sortent jamais de la réalisation ; la seule possession partagée est l'infrastructure de l'appareil, une par appareil, prise hors image, visible par commande (DEC-115) | relecture ; test `handles_are_generational` (poignée périmée refusée) |
| D2 | oui | Enregistrement et encodage natif en tâches parallèles de l'ordonnanceur ; aucun fil d'encodage ni de soumission ; un seul fil dédié par appareil, endormi | `task.thread.list` montre le seul fil de veille ; banc `bench/gpu-enregistrement` à 1, 4 et tous les workers de frame |
| D3 | oui | Le GPU exécute l'image N-1 pendant que l'image N s'enregistre et que les pas de N+1 se calculent ; aucune attente entre étages ; la borne d'images en vol se lit sur les compteurs | test `no_gpu_wait_on_frame_threads` ; `bench/pacing` (présentation) |
| D4 | oui | Bandes en morceaux réservés, anneaux réservés, métadonnées des tas en `Pool` : zéro allocation par commande, par soumission, par destruction | C-2 : tests `tape_records_without_allocation`, `submission_without_allocation`, `retire_without_allocation` (allocateur qui compte) |
| D5 | non | Sans objet : la couche n'a pas de réflexion ; ses types de commandes passent par la réflexion à la compilation de `ecs.md` | — |
| D6 | oui | Création des pipelines au chargement, sur des tâches de fond ; un pipeline non prêt est refusé à l'enregistrement, jamais attendu ; compteur « créés après le chargement » | C-3 : test bloquant `no_pipeline_created_after_load` ; `bench/pipelines-chargement` |
| D7 | oui | L'opération de base est le lot de dessins indirect à compte GPU, présent sur les trois API, Metal compris ; niveaux 2 et 3 là où le matériel les porte | B-GPU-6 ; test de conformité `indirect_batch_count_from_gpu` sur chaque backend |
| D8 | oui | Coupures émises par le render graph ; la couche ne garde, par ressource, que la disposition des images qui en changent et le dernier accès déclaré (le contrôle des accès déclarés, DEC-241, §3.9) ; une coupure manquante entre accès déclarés est refusée en production sur chaque backend, Metal compris, et le vérificateur strict juge le reste en développement ; alias par placement sur les trois API | tests `missing_cut_is_refused_in_production`, `verifier_refuses_missing_cut_on_every_backend` ; B-GPU-2, B-GPU-5 |
| D9 | non | Sans objet : aucun script | — |
| D10 | oui, en partie | Pipelines créés en tâches de fond, cache natif ouvert ; la recompilation à chaud est à `shaders-et-pipelines.md` (T-EDI-11) : la couche garde l'ancien pipeline actif tant que le nouveau n'est pas `Ready` | test `old_pipeline_stays_until_new_is_ready` |
| D11 | oui, en partie | Surfaces partagées entre processus et compteurs partagés : l'image du jeu revient à l'éditeur sans que l'éditeur partage l'appareil du jeu (DEC-207) | essai `shared_surface_between_processes` (P3b le branche) |
| D12 | non | Sans objet : la couche ne connaît pas le monde ; la scène relative à la caméra est au renderer | — |
| D13 | oui, en partie | Aucune lecture ni écriture de fichier sur un fil de l'image ; la lecture directe vers la carte est déclarée ici, faite en P4 | test `no_gpu_wait_on_frame_threads` ; P4 |
| D14 | oui | Pas de générique public entre crates ; un trait objet par frontière froide ; les réalisations sont des crates séparées, compilées seulement sur leur plateforme ; les crates-frontière sont minces | mesure « crate feuille » de C-1 sur `t3dd_gpu_metal` |
| D15 | oui | Aucune attente d'acquisition pendant le rendu ; acquisition bornée ou sans attente, horodatages de présentation rapportés ; aucune soumission qui bloque | test `acquire_never_inside_encoding` ; C-7 (présentation) |
| D16 | oui | Bandes gardées, lots natifs gardés (command buffers réexécutés sous Vulkan et Direct3D 12, tampons de commandes indirectes sous Metal, §3.10), rien de soumis sans changement, fil de veille endormi sans délai | C-5 côté GPU : `bench/scene-immobile-gpu`, test `idle_scene_submits_nothing` |

**Défauts locaux de `rhi.md`.**

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| RHI-F1 commandes polymorphes et fermetures recopiées | Bande de mots, sans destructeur ni appel virtuel par commande ni par poignée (`HandleTable` concrète) ; un appel virtuel par bloc de bandes (§3.10) | `bench/gpu-enregistrement` ; C-2 |
| RHI-F2 états à la charge de l'appelant, comportements divergents | Coupures du modèle le plus exigeant, vérificateur strict sur chaque backend (§3.9) | `verifier_refuses_missing_cut_on_every_backend` |
| RHI-F3 verrous de ressource et rendez-vous | Rien de ce qu'on enregistre ne touche un état partagé ; descripteurs écrits hors des bandes (§3.7, §3.10) | relecture ; banc à plusieurs workers |
| RHI-F4 lectures bloquantes | Anneaux de lecture sans attente, aucune lecture synchrone ; acquisition hors du rendu (§3.13, §3.20) | `no_gpu_wait_on_frame_threads` |
| RHI-F5 pas de transitoire natif sur Metal | Tas de placement Metal et coupures d'alias (§3.8) | B-GPU-5 |
| RHI-F6 surface pensée par dessin | Lot de dessins indirect à compte GPU, trois niveaux (§3.15) | B-GPU-6 |
| RHI-F7 allocations par soumission et par suppression | Réservoirs et anneaux réservés (§3.10, §3.12) | C-2 |
| RHI-F8 résidence par encodeur, cache défectueux | Un ensemble de résidence par appareil qui contient les tas, posé une fois par file (§3.7) | B-GPU-1 ; relecture du nombre d'appels par image |
| RHI-F9 travail sans changement | Rien de soumis, aucun réveil (§3.11) | `idle_scene_submits_nothing` |
| RHI-F10 pipelines créés à la demande | Création au chargement, refus d'un pipeline non prêt (§3.14) | C-3 |
| RHI-F11 drapeaux de contournement entre backends | Aucun : une capacité dit ce qui existe, jamais comment contourner ; le code appelant ne change pas selon le backend | relecture de l'API publique |
| RHI-F12 suppression en trois sauts | Un saut : la file de retrait, rendue au point de service dès que la frontière l'accepte (§3.12) | `retired_resource_outlives_every_queue` |
| RHI-F13 diagnostic inégal, Metal non rattachable à une passe | Marqueurs de passe sur les trois API, rapport local, réouverture (§3.21) | `provoked_fault_names_the_pass` (référence, Direct3D 12) ; `paused_pass_is_named_by_markers` (chaque API réelle, Metal compris) |
| RHI-F14 états globaux | Capacités et appareil sont des valeurs ; plusieurs appareils côte à côte (§3.6) | essai à deux appareils de référence |
| RHI-F15 allocateur temporaire sous verrou | Anneau d'envoi par ajout atomique (§3.8) | C-2 ; banc à plusieurs workers |
| RHI-F16 durée de vie sans filet sur Metal | Le retrait au compteur est le filet, commun aux trois API (§3.12) | `retired_resource_outlives_every_queue` sur Metal |
| RHI-F17 bindless D3D12 par copie de tas | Écriture directe d'une case libre, jamais de copie (§3.7) | `table_update_needs_no_heap_copy` |
| RHI-F18 files conditionnelles, capacité déclarée sans gain | Files repliées par défaut là où le gain n'est pas mesuré ; table de politique mesurée (§3.9) | B-GPU-3 |
| RHI-F19 deux chemins de barrières D3D12 | Un seul : barrières renforcées (plancher DEC-158) ; le trou des deux files contourné (§3.2 P-14, §3.9) | essai de conformité sous WARP |
| RHI-F20 attente de fence quasi infinie | Délai de panne `gpu.watch.hang_ms`, puis diagnostic (§3.11) | `hang_is_reported_within_deadline` (panne provoquée) |
| RHI-F21 Mac non déclaré GPU à tuiles | Capacité `tile_based` lue, cibles sans mémoire, passes à phases (§3.16) | B-GPU-4 |
| RHI-F22 Metal d'avant la version 4 seulement | Metal 4 en voie principale, Metal 3 écrit (§3.2 P-6) | `bench/gpu-enregistrement` et B-GPU-1 en Metal 4 et Metal 3 |

**Défauts des autres specs que cette couche porte.**

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| RDG-F5 alias absent sur Metal | Placement Metal (§3.8) | B-GPU-5 |
| RDG-F13 détection d'accès éteinte en parallèle | Le vérificateur juge les bandes après l'enregistrement parallèle (§3.9) | `verifier_runs_with_parallel_recording` |
| RDG-F14 calcul asynchrone inexistant et barrières grossières sur Metal | Deux files écrites sur Metal, repliées tant que non mesurées ; barrières de file par étage sous Metal 4 (§3.9) | B-GPU-2, B-GPU-3 |
| SHD-F2, SHD-F13 dessin qui attend une compilation ; création Metal bloquante | Création hors des fils critiques, refus d'un pipeline non prêt (§3.14) | C-3 ; `bench/pipelines-chargement` |
| SHD-F9 éviction par minuterie | Aucune éviction des pipelines par le temps (§3.14) | relecture |
| Acquisition de l'image Metal sous verrou, sur le fil qui encode les commandes natives (`presentation-et-latence.md`, CL-5 de `rhi.md`) | Image de sortie du moteur, acquisition au dernier moment hors du rendu (§3.20) | `acquire_never_inside_encoding` |


## 8. Techniques appliquées

Le chemin de chaque plateforme et son état sont dans la table du §3.5. « Pour sa part » :
la technique est partagée avec un autre design de P2, qui en porte le reste.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-GPU-1 bindless complet, un seul modèle de liaison | MUST | oui | §3.7 : deux tables, indices, données poussées, résidence par tas ; tas de descripteurs Vulkan et tables d'arguments Metal 4 en tête | à mesurer ici, Metal 4 et Metal 3 (B-GPU-1, `bench/prep-gpu-liaison`) ; Vulkan, D3D12 conçus sans être mesurés |
| T-GPU-2 planchers d'API | MUST | oui | §3.6 : D3D12 6.6 et barrières renforcées, Vulkan 1.3, Metal 4 principal et Metal 3 écrit ; DEC-049 tranchée par DEC-158, le gain de Metal 4 se mesure (§12) | gain de Metal 4 sur Metal 3 : à mesurer ici (`bench/gpu-enregistrement`) ; planchers vérifiés par l'essai `adapter_below_floor_is_named` |
| T-GPU-3 plusieurs files à compteurs | MUST | oui | §3.9 : quatre files logiques, compteurs, repli ; asynchrone par politique mesurée | adapté : files Metal et événements partagés établis, concurrence à mesurer (B-GPU-3) |
| T-GPU-4 un appareil par GPU, un seul par défaut | MUST | oui | §3.6, §3.19 | vérifié par l'essai `two_devices_side_by_side` (backend de référence) ; rien à chiffrer |
| T-GPU-5 cache de pipelines sur disque | MUST | pour sa part | §3.14 : cache natif et identité ; inventaire et fichiers à `shaders-et-pipelines.md` | à mesurer ici (`bench/pipelines-chargement`, archives Metal) |
| T-GPU-6 lectures toujours asynchrones | SHOULD | oui, dès la première version | §3.13 | vérifié par l'essai `readback_never_waits` ; c'est une propriété, rien à chiffrer |
| T-GPU-7 RenderDoc, PIX, outils des fabricants | SHOULD | oui | §3.21 : captures et crochets chargés s'ils sont présents | adapté : capture Metal vérifiée ici par `gpu.capture.export` dans l'étape `gpu-metal` ; le reste conçu sans être mesuré |
| T-GPU-8 architecture à tuiles | MUST (GPU à tuiles) | pour sa part | §3.16 : capacité lue, cibles sans mémoire, passes à phases ; fusion à `render-graph.md` | à mesurer ici (B-GPU-4) |
| T-GPU-9 pas de suivi d'état par ressource en production | MUST | oui, **avec un écart partiel déclaré** (§13.1) | §3.9 : coupures, vérificateur strict en développement ; deux exceptions, gardées en production par la frontière pour la sûreté : la chaîne des dispositions des images qui en changent (une lecture, une comparaison, une écriture par sous-ressource et par coupure `Layout` ou `Handoff`), et le dernier accès déclaré de chaque ressource (contrôle des accès déclarés, DEC-241 : une lecture, au plus quatre comparaisons de masques, une écriture par ressource déclarée et par passe ; un test de bit par ressource nommée), en série à la soumission | à mesurer ici (B-GPU-2) ; le coût des deux dans `bench/gpu-soumission` |
| T-GPU-10 graphe compilé, alias sur trois API, fusion | MUST | pour sa part | §3.8 placement et alias ; §3.16 phases | à mesurer ici (B-GPU-4, B-GPU-5) |
| T-GPU-11 pilotage niveau 1 partout | MUST | oui | §3.15 : lot de dessins indirect à compte GPU ; Metal par tampon indirect encodé par le GPU | à mesurer ici, Metal 4 et Metal 3 (B-GPU-6) |
| T-GPU-12 niveaux 2 et 3 | SHOULD | oui | §3.15 ; niveau 3 en module éteint (`gpu_work_graphs`) | niveau 2 Metal : à mesurer ici (B-GPU-6, partie niveau 2) ; niveau 3 conçu sans être mesuré |
| T-GPU-13 Slang, inventaire, pipelines en morceaux | MUST | pour sa part | §3.14 : objets et capacités ; le reste à `shaders-et-pipelines.md` | — |
| T-GPU-14 Rust-GPU, convertisseurs comme outils | SHOULD | non (pas ici) | à `shaders-et-pipelines.md` ; la couche ne lit que les artefacts | — |
| T-GPU-15 un appareil par GPU, ressources et compteurs partagés | SHOULD | oui (API) | §3.19 ; usage écrit, module éteint | conçu sans être mesuré, bloqué sans second GPU (B-GPU-10) |
| T-GPU-16 débogage en trois étages, rapports locaux | MUST | oui | §3.21 | à mesurer ici (B-GPU-11) ; rattachement à la passe vérifié par `provoked_fault_names_the_pass` (référence, Direct3D 12) et `paused_pass_is_named_by_markers` (chaque API réelle) |
| T-GPU-17 structures d'accélération, capacités de rayons séparées, passes rayons et mesh séparées sur Metal | SHOULD | oui (couche) | §3.18 | capacités lues ; usage P3c, P10 : conçu sans être mesuré en P2 |
| T-LAT-1 présentation à faible latence | MUST | pour sa part | §3.20 : modes et horodatages annoncés par chaque API ; choix à `presentation.md` | à mesurer ici par `bench/latence` (`presentation.md`) ; la couche fournit horodatages et comptes |
| T-LAT-2 au plus deux images en vol | MUST | pour sa part | §3.11 : compteurs et réveil ; la borne et le choix 1 ou 2 à `presentation.md` ; les anneaux sont dimensionnés par `gpu.images_in_flight_capacity` | à mesurer ici par `bench/pacing` (`presentation.md`) ; essai `no_gpu_wait_on_frame_threads` |
| T-LAT-3 entrées lues au plus tard, présentation tardive de la caméra | MUST | pour sa part | la caméra tardive est un petit tampon que le GPU lit à l'exécution : un tampon `DeviceVisible` écrit juste avant la soumission (§3.8) ; le reste à `presentation.md` | à mesurer ici par `bench/latence` (`presentation.md`) |
| T-LAT-4 limiteur précis | MUST | non (pas ici) | `presentation.md` | — |
| T-LAT-5 Reflex, Anti-Lag 2 par le pilote | MUST | pour sa part | les marqueurs de rythme de `frame.md` restent à la présentation ; la couche expose les extensions de faible latence des pilotes Vulkan et la bibliothèque chargée de D3D12 comme capacités (DEC-156), et leurs marqueurs par la fonction F31 de la frontière, écrite ici et branchée par `presentation.md` | conçu sans être mesuré (aucun équivalent Apple) |
| T-LAT-6 aucune compilation, allocation ou entrée-sortie bloquante dans une image | MUST | oui | §3.11, §3.13, §3.14, §6 | vérifié par les essais de C-2 et C-3 (`tape_records_without_allocation`, `no_pipeline_created_after_load`) |
| T-LAT-8, T-LAT-9 pilote de rythme sur l'heure d'affichage, attendre le système | MUST | pour sa part | §3.20 : horodatages de présentation par API, ramenés à l'horloge monotone ; horloge GPU étalonnée (§3.21) | à mesurer ici par `bench/pacing` (`presentation.md`) |
| T-LAT-12 HDR par profil | SHOULD | pour sa part | §3.20 : formats et espaces annoncés | vérifié ici à l'écran par `examples/p2-fenetre` (`presentation.md`) ; rien à chiffrer |
| T-LAT-13 interface unique de mode basse latence | MUST | pour sa part | capacités des pilotes (DEC-156), le reste à `presentation.md` | conçu sans être mesuré |
| T-LAT-14 reprojection de rotation tardive | SHOULD | pour sa part | la passe finale composée dans l'image acquise (§3.20) est l'endroit où elle s'insère ; elle est à `presentation.md` | — |
| T-LAT-15, T-LAT-16 images rendues contre affichées, mesure de latence | MUST | pour sa part | comptes de la surface, horodatages (§3.20) | à mesurer ici par `bench/latence` et `bench/pacing` (`presentation.md`) |
| T-CPU-17, T-CPU-21 attente précise, `follow_sim` | SHOULD | non (pas ici) | `presentation.md` | — |
| T-RND-1, T-RND-2 rendu piloté par le GPU, mesh | MUST (P3) | préparées | §3.15 : lot indirect, mesh et ses limites lues | mesh direct : à mesurer ici en P3 (`renderer.md`) ; indirect bloqué ici (Apple8) |
| T-RND-45 multiplication matricielle par capacité | SHOULD | oui (capacités) | §3.5 : produit scalaire empaqueté, matrices coopératives, tenseurs Metal 4 lus | capacités lues ; conçu sans être mesuré en P2 |
| T-IO-8 interface de lecture unique, côté carte | MUST | pour sa part | §3.17 : `FileToGpu` ; l'interface unique est à `t3dd_io` (P4) | file d'entrée-sortie Metal en P4 ; conçu sans être mesuré en P2 |
| T-IO-9 éparse et retour d'échantillonnage | MUST | oui (capacités) | §3.17 | capacités lues ; conçu sans être mesuré en P2 |
| T-PHY-9 détection des capacités de calcul, deux chemins, tâches de calcul partagées | MUST | oui | §3.22 : `GpuJob`, file de fond ; capacités de calcul dans la table des chemins | à mesurer ici (`bench/offload`, tranches sur Metal) |
| T-ANI-11 file de calcul de fond, tampons persistants par plages | MUST | oui | §3.8 `RangeBuffer`, §3.9 file `Background` | à mesurer ici (`bench/offload`) ; plages inchangées sans envoi : essai `range_buffer_sends_only_changes` |
| T-AUD-9 travaux GPU de fond, mémoire unifiée et séparée | SHOULD | oui | §3.22 ; fait `gpu.unified_memory` | unifiée : à mesurer ici (`bench/offload`) ; séparée conçue sans être mesurée |
| T-EFX-1 indirect partout, arguments écrits par le GPU, tri stable par indice de naissance | MUST | oui | §3.15 : lot indirect, lancement indirect, noyaux communs (`t3dd_gpu_kernels`) | à mesurer ici après `shaders-et-pipelines.md` (B-GPU-6 pour le lot indirect) ; noyaux vérifiés par leur conformité au processeur |
| T-EFX-24 horodatages GPU par effet | MUST | oui | §3.21 : portées de temps étiquetées | vérifié ici par `timestamp_heap_returns_values` ; coût à mesurer ici (B-GPU-11) |
| T-EFX-28 table capacité, chemin, repli, état | MUST | oui | §3.5 ; lisible par `gpu.capability.list` | vérifié par l'essai `capability_paths_follow_profiles` (une table ne se mesure pas) |
| T-EFX-29 calcul de fond à basse priorité | SHOULD | oui | §3.9, §3.22 | adapté : tranches sur Metal |
| T-XR-1, T-XR-2 module `xr`, vues au pluriel, chemin visionOS | MUST | pour sa part | §3.20 : surfaces faites des images d'un runtime ; vues multiples (§3.5) ; ouverture de l'appareil sous les contraintes du runtime (`DeviceOptions` : extensions demandées, adaptateur imposé, K8) ; le module est à `presentation.md` ; **amendement 7** : la liaison d'OpenXR dans les crates-frontière de Vulkan et de Direct3D 12 (F33, P196 à P200, DEC-251), bloquée jusqu'à la lecture de ses lignes ; visionOS au plancher de Metal (DEC-252), dont la surface d'une fenêtre est celle d'UIKit ; **retouches de l'amendement 7** : la part de cette couche dans l'espace immersif de visionOS, les textures des services de composition, est écrite dans la frontière Metal (F34, P204 à P206, `non vérifiée`, bloquée par son nom ; lot `metal-pont-xr`, après la porte de P1), DEC-251 appliquée par analogie ; la scène qui donne la couche, et la boucle des heures, restent à `presentation.md` | conçu sans être mesuré (sans casque) |
| T-XR-3 multivue | MUST (P3) | préparée | §3.5 capacités | capacité lue (Apple6 : amplification) |
| T-XR-4 rendu fovéal par le matériel (densité de fragments, cadence de rastérisation variable) | SHOULD (P3, P2) | pour sa part | §3.5, ligne `[variable_rate]` : capacité lue et forçable sur les trois API ; usage à `renderer.md` (P3), sans suivi du regard (T-NON-21) | conçu sans être mesuré en P2 |
| T-XR-5, T-XR-7 reprojection de rotation tardive, latence d'un casque | SHOULD | pour sa part | la passe finale composée dans l'image acquise (§3.20) est l'endroit où la reprojection s'insère ; horodatages de soumission et de présentation fournis (§3.20, §3.21) ; le reste à `presentation.md` | conçu sans être mesuré (sans casque) |
| T-XR-6 regard et mains jamais journalisés | MUST | sans objet ici | la couche ne voit pas ces données | — |
| T-UI-7, T-UI-9 accessibilité, HDR et blanc de papier de l'interface | MUST | pour sa part | formats et espaces de la surface (§3.20) | vérifié ici à l'écran par `examples/p2-fenetre` ; rien à chiffrer en P2 |
| T-JEU-11, T-JEU-13 entrées | MUST, SHOULD | non (pas ici) | `presentation.md` | — |
| T-EDI-1 image du jeu par surface partagée | MUST | oui (couche) | §3.19 | Metal : vérifié par `shared_surface_between_processes` ; mesuré en P3b |
| T-EDI-6 une surface et un rythme par fenêtre | MUST | pour sa part | plusieurs `GpuSurface` par appareil, une par fenêtre (§3.20) | vérifié par l'essai `two_surfaces_one_device` (hors écran) ; mesuré en P3b |
| T-EDI-7 identifiant d'objet au pixel | MUST | pour sa part | lecture d'un rectangle par l'anneau de lecture (§3.13) | vérifié par `readback_never_waits` ; latence de la lecture mesurée en P3b |
| T-EDI-11 recompilation en fond, ancien pipeline actif | MUST | pour sa part | §3.14, D10 | vérifié par `old_pipeline_stays_until_new_is_ready` ; rien à chiffrer en P2 |
| T-WEB-12 à T-WEB-14 réalisation WebGPU | MUST, SHOULD | contrat seulement | §3.24 ; réalisation en P8b (DEC-215) | profil simulé en CI |
| T-NON-4 génération d'images à vecteurs « vers l'avant » | à ne pas faire | respecté | rien de cela dans la couche | — |
| T-NON-8 chemins maison brevetés, graphes de travail comme cœur, images alternées | à ne pas faire | respecté | niveau 3 optionnel, aucune image alternée (§3.15, §3.19) | — |
| T-NON-21 fovéation par le regard | à ne pas faire avant avis | respecté | la couche expose le taux variable comme capacité, sans suivi du regard | — |
| T-NON-47, T-NON-51 entrées, licences non lues | à ne pas faire | respecté | aucune dépendance d'entrée ici ; licences lues (§10) | — |
| T-NON-65 shader à rayons, mesh ou tessellation qui passe en silence à l'export | à ne pas faire | respecté | capacités absentes du profil WebGPU, refus nommé (§3.24) | profil simulé |

### État de l'art

Recherche faite le 2026-11-27 ; elle complète l'étude `etude-gpu-shaders.md` (2026-11-18),
dont les dix recommandations sont reprises (R1 à R10). Ce qui est neuf depuis l'étude :

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Metal 4 : files et command buffers découplés, allocateurs, tables d'arguments, barrières de file, aucune ressource suivie | Apple A2, A3 (consultés le 2026-11-27) | moins de processeur par image (pas de suivi du pilote, tables partagées entre encodeurs) | oui, voie principale | `bench/gpu-enregistrement`, B-GPU-1, B-GPU-2 en Metal 4 contre Metal 3 |
| Suspension et reprise d'une passe de rendu d'un command buffer à l'autre (Metal 4) | Apple A2 | enregistrement parallèle d'une même passe sans encodeur parallèle | oui | `bench/gpu-enregistrement` |
| Tampon indirect exécuté sur une plage lue en mémoire GPU (Metal 4) | Apple A8 | niveau 1 du pilotage par le GPU sur Metal, sans aller-retour processeur | oui | B-GPU-6 |
| Tampon indirect encodé une fois et réexécuté à chaque image, pour une bande gardée (Metal 3 et Metal 4) | Apple A8 (consulté le 2026-11-27) | scène immobile ou passe inchangée : plus de réencodage processeur sous Metal, comme les command buffers réexécutés de Vulkan et Direct3D 12 | oui, par défaut là où la bande s'y prête, retiré si le banc le contredit | `bench/gpu-enregistrement`, `bench/scene-immobile-gpu` |
| Architecture de l'adaptateur lue sous Direct3D 12 (GPU à tuiles, mémoire unifiée cohérente) et passes de rendu à actions de début et de fin | Microsoft M6, M9 | mémoire de tuile et rejet de contenu sur les GPU Windows à tuiles (puces ARM) | oui, par capacité | conçu sans être mesuré |
| Tables de fonctionnalités d'octobre 2026 (Apple10, Apple11 : progression garantie des fils, nouveaux états dans les tampons indirects) | Apple A1 (23 octobre 2026) | chemins plus simples sur les GPU récents | oui, par capacité | conçu, bloqué ici |
| Tas de descripteurs Vulkan, version KHR en cours | Khronos K1 (SIGGRAPH 2026) | liaison à la forme de Direct3D 12 sur Vulkan | oui, tête de chaîne (DEC-158) | conçu ; lavapipe à vérifier |
| Feuille de route Vulkan 2026 (Vulkan 1.4, matrices coopératives, taux variable) | Khronos K2 | capacités standard sur les appareils récents | oui, par capacité | conçu |
| `VK_EXT_device_fault` porté par les pilotes Mali | Arm, octobre 2026 (K6) | diagnostic des pannes sur téléphone | oui | conçu |
| Barrières renforcées : pas une exigence des pilotes ; un trou de deux files non clarifié | Microsoft M1 | correction (éviter un chemin fragile) | oui (contournement, §3.9) | essai sous WARP |
| Étude « barrières globales sans suivi par ressource » (Blade, juillet 2026), reprise de l'étude GPU | B1 : https://huggingface.co/papers/2607.26506 | jusqu'à environ 30 % sur des chaînes de calcul indépendantes, perte possible sur certains GPU intégrés | oui (T-GPU-9), avec mesure | B-GPU-2 |
| Distribution de shaders précompilés de Windows (*Advanced Shader Delivery*), reprise de l'étude GPU | Microsoft, annonce de la GDC du 12 mars 2026 et disponibilité sur tous les fabricants le 21 octobre 2026 : https://devblogs.microsoft.com/directx/advanced-shader-delivery-whats-new-at-gdc-2026/ ; https://devblogs.microsoft.com/directx/advanced-shader-delivery-is-available-now-across-hardware (résultats de recherche, pages non ouvertes) | zéro compilation au premier lancement sous Windows | à `shaders-et-pipelines.md` | — |
| Liaisons `jay-ash`, `tracel-ash` et `vulkanalia` à jour de Vulkan 1.4 | crates.io, consulté le 2026-11-27 : https://crates.io/crates/tracel-ash ; https://crates.io/crates/jay-ash ; https://crates.io/crates/vulkanalia | accès aux extensions de 2024 à 2026 | question 1 du §13.4 | — |

Sur la machine de mesure, ce qui sert C-10 : la mémoire de tuile (B-GPU-4), l'absence de suivi
du pilote (B-GPU-2), le coût processeur par image (Metal 4, bandes gardées). C-11 : sans effet
direct ; la couche garde toute la précision (formats flottants, HDR jusqu'à l'écran).

### Notions tirées de Trillion3D

`docs/regles/11-trillion3d.md` n'attribue aucune étude à `gpu.md` ; une lecture rapide du
runtime WebGPU de Trillion3D (`packages/sdk-browser/src/gpu/core`, lecture seule) donne
quelques notions, sans plafond ni architecture.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| un appareil absent est refusé par son nom, jamais dégradé en silence | retenu : adaptateur sous le plancher listé avec ce qui manque (§3.6) | `adapter_below_floor_is_named` |
| un anneau de tampons de lecture sans attente, qui ne rend rien quand tout est en vol | retenu et dépassé : anneaux réservés, ticket, `NotYet` (§3.13) | `readback_never_waits` |
| une erreur d'appareil rattachée à son propriétaire par l'étiquette de l'objet | retenu : chaque objet porte un nom ; le rapport nomme les ressources de la bande fautive (§3.21) | `provoked_fault_names_the_pass` (référence, Direct3D 12) ; `paused_pass_is_named_by_markers` (chaque API réelle) |
| la perte de l'appareil écoutée une fois par appareil | dépassé : rapport, puis réouverture du module (§3.21) | `device_lost_reopens_modules` |
| le retrait des objets par image, avec un délai | dépassé : retrait au compteur de chaque file, commun aux trois API (§3.12) | `retired_resource_outlives_every_queue` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| chemin 1 (par Trillion3D) : toute la couche | perdue | Trillion3D fait son rendu ; rien à écrire ici (DEC-215) |
| chemin 2 (notre moteur avec WebGPU) : liaison par tables | réduite | liaison bornée (§3.24) |
| files multiples, file de fond | réduite | une seule file ; files repliées |
| pilotage par le GPU | réduite | niveau 1 sans compte GPU (dessin indirect seul) |
| mesh, rayons, tessellation | perdue | refus nommé à l'export (T-NON-65) |
| mémoire de tuile | réduite | fusion selon ce que permet WebGPU, sinon passes séparées |
| temps GPU | réduite | requête d'horodatage si l'extension est accordée |
| diagnostic, rapports | réduite | perte de l'appareil rapportée par le navigateur |
| plusieurs GPU, surfaces partagées | perdue | sans objet |


## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Domaine `gpu` (le nom du module, `commandes.md`
§9.3) et domaine `offload`. Classes d'effet de `commandes.md` (`observe`, `control`, `edit`,
`persist`, `destroy`, `external`, `admin`). Toute commande qui exige un appareil rend
`unsupported_in_mode` dans un hôte `gpu.headless = none`, avec la raison.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `gpu.status` | — | réalisation, génération d'API, adaptateur ouvert, files (natives, repliées, compteurs soumis et atteints), mémoire (budget, usage, pression), état (`open`, `lost`, `reopening`, `off`, `blocked` et sa raison), images en vol permises ; pannes rattachées à une passe ou non (§3.21) ; réservoirs de réserves : taille, refus, croissances (§3.10) ; lots et réserves lâchés en vol (§3.10) ; commandes sautées faute de résidence, `gpu.not_resident_yet` (§3.8, amendement 2) | `observe` | non | — |
| `gpu.adapter.list` | — | adaptateurs : identité, genre, mémoire, écrans pilotés, verdict du plancher et ce qui manque | `observe` | non | — |
| `gpu.adapter.reread` | — | adaptateurs ajoutés et retirés | `control` | non | `gpu.adapter.changed` |
| `gpu.device.open` | `adapter?` (identifiant ou rang ; défaut : la règle de `gpu.adapter.choice`), `dry_run?` | appareil ouvert, ou refus nommé | `control` (arrête puis rallume les modules qui requièrent `gpu`) | non | `gpu.device.opened` |
| `gpu.device.close` | `dry_run?` | modules arrêtés avec lui | `control` | non | `gpu.device.closed` |
| `gpu.capability.list` | `filter?` | pour chaque technique de la table des chemins : chemin pris, forcé ou bloqué et sa raison ; limites lues | `observe` | non | — |
| `gpu.capability.get` | `name` | une capacité et ce qui la fixe (lu, forcé par quel réglage) | `observe` | non | — |
| `gpu.queue.list` | — | files logiques : file native ou repliée, priorité, compteurs | `observe` | non | — |
| `gpu.queue.wait` | `queue`, `value?` (défaut : la dernière soumise), `timeout_ms` (au plus `gpu.wait.max_ms`) | atteinte ou délai dépassé | `observe` ; travail de fond, jamais un fil de l'image | non | — |
| `gpu.memory.status` | `by?` (`kind`, `account`, `heap`) | budget, usage, pression, tas, anneaux et leur plus haut niveau, résidence | `observe` | non | — |
| `gpu.memory.trim` | `dry_run?` | octets rendus (blocs de tas vides, régions d'anneaux agrandies) | `control` | non | `gpu.memory.trimmed` |
| `gpu.resource.list` | `kind?`, `account?`, `cursor?`, `limit?` | ressources : poignée, genre, nom, taille, compte, état (vivante, en retrait) | `observe` | non | — |
| `gpu.resource.get` | `handle` | description complète, case de table, tas et décalage | `observe` | non | — |
| `gpu.resource.read` | `handle`, `range?` ou `region?`, `limit_bytes?` (au plus `gpu.read.max_bytes`) | octets lus (travail de fond, après le compteur) | `observe` | non | `job.finished` |
| `gpu.texture.export` | `handle`, `path`, `format` (`png`), `mip?`, `layer?` | chemin écrit, taille, empreinte | `persist` (travail de fond) | non | `job.finished` |
| `gpu.surface.list` | — | surfaces : fenêtre, taille, format, espace de couleur, mode annoncé, images, comptes (acquisitions manquées, présentations rejetées ; amendement 5 : acquisitions expirées et leur attente, heures passées, images du lien refusées, images tenues remplacées, images sautées et heures remplacées dans l'historique plein des heures de présentation, appels du délégué hors du fil principal), la borne d'acquisition (sous Metal : « celle de la couche ») | `observe` | non | — |
| `gpu.surface.export` | `surface`, `path`, `format` (`png`) | la dernière image de sortie présentée, écrite dans un fichier : la **capture d'une image** du brief | `persist` (travail de fond) | non | `job.finished` |
| `gpu.pipeline.list` | `state?`, `cursor?` | pipelines : état, durée de création, après le chargement ou non, mémoire | `observe` | non | — |
| `gpu.pipeline.status` | — | compteurs : créés, en attente, en échec, **créés après le chargement** (C-3), cache natif lu ou refusé | `observe` | non | `gpu.pipeline.created_after_load` (quand le compteur bouge) |
| `gpu.timing.get` | `images?` (au plus `gpu.timing.history_images`), `labels?` | durées GPU par portée et par image, horloge GPU étalonnée | `observe` | non | — |
| `gpu.marker.read` | `queue?` | anneau de marqueurs : dernières passes commencées et finies | `observe` | non | — |
| `gpu.validate.status` | — | vérificateur et couches de validation : allumés, erreurs (dédoublonnées par empreinte, avec la passe et la ressource) | `observe` | non | — |
| `gpu.validate.clear` | — | erreurs vidées | `control` | non | — |
| `gpu.crash.list` | — | rapports gardés : date, appareil, type de faute | `observe` | non | — |
| `gpu.crash.get` | `id` | le rapport | `observe` | non | — |
| `gpu.crash.export` | `id`, `path` | chemin écrit | `persist` | non | — |
| `gpu.crash.clear` | `id?` (tous si absent), `dry_run?` | rapports effacés | `destroy` (ne s'annule pas, comme toute commande `destroy` : écart déclaré par `commandes.md` §13 ; l'essai à blanc liste ce qui serait effacé, et `gpu.crash.export` garde une copie avant) | **oui** | — |
| `gpu.crash.simulate` | `kind` (`hang`, `page_fault` : backend de référence seulement ; `device_removed` : là où l'API l'offre ; `pause_after_pass_begin` : chaque API, §3.21), `dry_run?` ; marque `test` (absente d'une sortie « production ») | panne provoquée, rapport, politique appliquée ; pour `pause_after_pass_begin`, l'anneau relu et la passe nommée | `destroy` (perd l'appareil ; `pause_after_pass_begin` ne perd rien) | **oui** | `gpu.device.lost`, `gpu.crash.reported` |
| `gpu.capture.export` | `images` (1 par défaut, au plus `gpu.capture.max_images`), `path` | fichier de capture de l'outil présent, ou refus nommé (outil absent, capture non permise au lancement) | `persist` | non | `job.finished` |
| `offload.status` | — | charge processeur et GPU par image, nœuds à deux versions, la version choisie et si elle est épinglée (par commande ou par `offload.variant.pin`), travaux de fond en cours et leur budget | `observe` | non | — |
| `offload.job.list` | `cursor?` | travaux GPU de fond : étiquette, budget, dernière durée | `observe` | non | — |
| `offload.variant.set` | `node`, `variant` (`auto`, `cpu`, `gpu`), `dry_run?` | version épinglée pour la session, ou refus nommé (`offload.variant_unavailable`, nœud au déterminisme exigé) ; `auto` rend la main au répartiteur | `control` (appliqué au point de service) | non | `offload.variant.changed` |

**Événements** : `gpu.device.opened`, `gpu.device.closed`, `gpu.device.lost`,
`gpu.device.reopened`, `gpu.device.hung`, `gpu.epoch_stalled`, `gpu.adapter.changed`,
`gpu.memory.pressure_changed`, `gpu.memory.trimmed`, `gpu.pipeline.created_after_load`,
`gpu.validation.error`, `gpu.crash.reported`, `gpu.surface.lost`, `gpu.surface.changed`,
`offload.variant.changed`, `gpu.pool_dropped_in_flight` (amendement 2 : un lot ou une réserve
lâchés pendant que la carte travaille, revenus à leur origine). `gpu.device.closed`
dit aussi le nombre d'objets natifs gardés jusqu'à la fin du processus quand l'attente de
`gpu.device.close_wait_ms` a expiré.

**Les refus nommés des crates-frontière** (amendement 2, ligne 14). Chaque refus a un seul code
et un seul sens ; la variante Rust porte le même nom. Ceux du reste du design (`gpu.stale_handle`,
`gpu.already_retiring`, `gpu.pool_exhausted`, `gpu.readback_full`, `gpu.readback_in_use`,
`gpu.cut_missing`, `gpu.access_undeclared`, `gpu.access_records_full`, `gpu.object_shared`,
`gpu.not_main_thread`, `gpu.surface.*`, `gpu.path_blocked`, `gpu.adapter_below_floor`) gardent
le leur. Les seize codes que l'écriture de `metal-pont-L1` a fait naître sont rangés ainsi :

| Code | Sens | Décision |
|------|------|----------|
| `gpu.out_of_bounds` | une plage, un indice de case ou de case de lecture, ou un placement hors de sa ressource, de sa table ou de son tas | gardé ; prend aussi le placement hors du tas (P10) et l'indice de case de lecture hors de l'anneau |
| `gpu.usage_mismatch` | la ressource n'a pas l'usage que la commande demande | gardé |
| `gpu.invalid_description` | une description refusée pour une autre raison que les bornes (format, genre, taille nulle) | gardé ; ne sert plus aux placements |
| `gpu.wait_not_submitted` | une attente vers une valeur pas encore soumise sur sa file, comparée à `submit` | gardé |
| `gpu.native_refused` | l'API a refusé une création (objet nul ou erreur rendue) | gardé, **réservé** aux refus de l'API ; un état interne impossible se tient par le type, jamais par un code |
| `gpu.case_taken` | la case demandée pour une vue est occupée | gardé |
| `gpu.queue_busy` | le jeton de soumission de la file est tenu | gardé |
| `gpu.unknown_queue` | un rang de file que l'appareil n'a pas | gardé |
| `gpu.adapter_not_found` | l'adaptateur demandé n'existe plus à l'ouverture | gardé |
| `gpu.device_opens_exhausted` | 2³² ouvertures dans le processus (P3) | gardé |
| `gpu.not_resident_yet` | une ressource de son allocation propre nommée avant le point de service qui la rend résidente (P180) | gardé |
| `gpu.pool_busy` | une réserve tendue à `open_batch` dont la dernière valeur n'est pas atteinte | gardé, sens restreint (§3.10) ; « plus rien de libre » est `gpu.pool_exhausted` |
| `gpu.readback_marks_full` | — | **retiré** : les cases d'un lot se chaînent dans les cases elles-mêmes (§3.13), sans capacité ni refus |
| `gpu.watch_thread` | — | **renommé** `gpu.not_watch_thread`, sur le modèle de `gpu.not_main_thread` ; variante `NotWatchThread` |
| `gpu.waits_full` | — | **retiré** : les attentes se donnent à `submit` (§3.11), aucune place n'est réservée dans le lot |
| `gpu.readback_not_requested` | — | **découpé** : indice hors de l'anneau, `gpu.out_of_bounds` ; anneau sans mémoire (d'un autre appareil, ou rendu), `gpu.readback_unavailable` ; case libre (rien de demandé, emprunt ou abandon), `gpu.readback_not_requested` ; case abandonnée pendant un emprunt, `gpu.readback_abandoned` |

Codes neufs de l'amendement 2 : `gpu.pool_mismatch` (un lot rendu à une autre réserve que la
sienne, §3.10), `gpu.readback_unavailable`, `gpu.readback_abandoned` (le découpage ci-dessus),
`gpu.system_floor_undecided` (tvOS et visionOS, en attendant la question 10 du §13.4 ; **retiré par
l'amendement 7** : tvOS 18 et visionOS 2 sont au plancher, DEC-252, et un système sous sa version
est refusé par `gpu.adapter_below_floor { missing: "system.version" }`) ; nom neuf d'un code existant : `gpu.not_watch_thread`.

Codes neufs de l'amendement 3 (ligne 1), de la famille `gpu.surface.*` : `gpu.surface.link_ended`
(un réglage par un `DisplayLinkControl` dont le lien est fini : sa surface détruite, ou son lien
remplacé par un second `display_link`) et `gpu.surface.link_out_of_bounds` (une latence du lien
autre que 1 ou 2 images, ou une plage de cadences refusée, P155).

Code neuf de l'amendement 4 (ligne 2) : `gpu.surface.target_time_with_link` (une heure visée ou une
durée minimale donnée à `present` alors que la surface a un lien d'affichage vivant ; refus avant
l'appel natif, l'image tenue, P158 ; depuis l'amendement 5, ligne 15, aussi `display_link` tant
qu'une présentation à une heure attend).

Code neuf de l'amendement 5 (ligne 15) : `gpu.surface.image_stale` (une image de la couche dont la
taille ou le format ne correspondent plus à la chaîne courante ; l'image est lâchée, P84, P150). Une
image d'une autre surface ou d'une chaîne recréée garde `gpu.stale_handle` (sa génération).

**Ce qui n'est pas une commande, et pourquoi.** Enregistrer une passe, soumettre, créer une
ressource dans une image : ce sont des appels du moteur faits par ses systèmes, pas des
actions d'un utilisateur ; leur effet et leur état se lisent par les commandes ci-dessus. Le
vidage et le préchauffage des pipelines sont des commandes de `shaders-et-pipelines.md`
(domaine `shader`) ; le mode de présentation, les images en vol et le limiteur, de
`presentation.md` ; la lecture du graphe compilé, de `render-graph.md`.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Portée `global` sauf mention ; sources « projet,
plateforme, utilisateur, session » sauf mention ; `writer = author` sauf mention. « Règle » :
défaut `derived(…)`, qui accepte la valeur `auto`. Aucun nombre lu sur la machine de mesure
n'est un défaut. **Chaque défaut fixe porte `machine = none`** (`reglages.md` §3.3) : son
auteur déclare que la bonne valeur ne dépend pas de la machine ; tout ce qui en dépend (cache,
mémoire, cadence, nombre de workers) a un défaut dérivé d'un fait lu. La colonne « par niveau
de rendu » est vide presque partout : une couche d'accès ne choisit pas une qualité d'image ;
seuls le mesh et les rayons, qui changent un chemin de rendu, en ont une. La table a 81 lignes
et 87 clés : trois lignes portent plusieurs clés de même forme (deux, deux et cinq) ; le compte
des réglages est celui des clés.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `gpu.backend` | choix `auto`, `metal`, `vulkan`, `d3d12`, `reference` | règle : la réalisation de la plateforme (fait `os`) ; Direct3D 12 sous Windows | celles compilées | — | global | rechargement (module) | — |
| `gpu.headless` | choix `offscreen`, `none` | `by_host(development = offscreen, shipped = none)` ; `reasoning` : un outil sans fenêtre rend encore des images d'essai | — | — | global | rechargement (hôte) | — |
| `gpu.adapter.choice` | texte (`auto`, rang, ou identifiant) | `auto` : écran de la fenêtre si haute performance, sinon haute performance (§3.6) ; `machine = none` | 64 caractères | — | global ; `writer = player` | rechargement (module) | — |
| `gpu.adapter.allow_software` | booléen | `by_host(development = true, shipped = false)` ; `reasoning` : la CI rend sur lavapipe et WARP, un joueur jamais sans le savoir | — | — | global | rechargement (module) | — |
| `gpu.metal.api` | choix `auto`, `metal4`, `metal3` | `auto` : Metal 4 si famille et système le portent (DEC-158) ; `to_measure` : `bench/gpu-enregistrement` | — | — | global | rechargement (module) | — |
| `gpu.vulkan.binding` | choix `auto`, `heap`, `buffer`, `indexing` | `auto` : le premier de la chaîne que l'appareil porte (DEC-158) | — | — | global | rechargement (module) | — |
| `gpu.push_data_bytes` | entier | 128 ; `standard:` minimum garanti des constantes poussées de Vulkan ; borne haute 256 : `standard:` taille maximale d'une signature racine de Direct3D 12 (64 mots de 32 bits), qu'un bloc plus grand ne pourrait pas tenir en constantes de racine | 128 à 256 | octets | global | **build** (raison : la forme des shaders en dépend) | — |
| `gpu.table.resource_slots` | entier | règle : min(limite de l'appareil, budget mémoire × `gpu.table.memory_permille` ÷ taille d'un descripteur lue) | 1 024 à 16 777 216 | cases | global | rechargement (module) | — |
| `gpu.table.sampler_slots` | entier | règle : la limite de l'appareil | 16 à 1 048 576 | cases | global | rechargement (module) | — |
| `gpu.table.memory_permille` | entier | 10 ; `reasoning` : la table ne prend pas plus de 1 % du budget ; `to_measure` B-GPU-1 | 1 à 200 | ‰ | global | rechargement (module) | — |
| `gpu.heap.block_bytes` | entier | règle : budget ÷ `gpu.heap.blocks_per_budget`, arrondi à la puissance de deux, entre les bornes | 4 Mio à 1 Gio | octets | global | rechargement (module) | — |
| `gpu.heap.blocks_per_budget` | entier | 64 ; `to_measure` B-GPU-5 | 8 à 4 096 | blocs | global | rechargement (module) | — |
| `gpu.heap.dedicated_min_bytes` | entier | règle : `gpu.heap.block_bytes` ÷ 2 ; `to_measure` B-GPU-5 | 64 Kio à 1 Gio | octets | global | immédiat | — |
| `gpu.images_in_flight_capacity` | entier | 3 ; `reasoning` : au plus 2 images en vol (T-LAT-2) plus celle qui s'enregistre ; les anneaux sont réservés pour ce nombre | 2 à 4 | images | global | rechargement (module) | — |
| `gpu.upload.bytes_per_image` | entier | règle : budget × `gpu.upload.memory_permille` ÷ `gpu.images_in_flight_capacity` | 1 Mio à 1 Gio | octets | global | rechargement (ressource `upload_ring`) | — |
| `gpu.upload.memory_permille` | entier | 8 ; `to_measure` `bench/gpu-enregistrement` | 1 à 200 | ‰ | global | rechargement (ressource) | — |
| `gpu.upload.chunk_bytes` | entier | 64 Kio ; `to_measure` `bench/gpu-enregistrement` | 4 Kio à 16 Mio | octets | global | rechargement (ressource) | — |
| `gpu.tape.chunk_bytes` | entier | règle : la part d'un cœur du cache de second niveau du niveau de cœurs le plus rapide (`cpu.levels[0].l2_bytes` ÷ `cores_per_l2`, `reglages.md` §3.6) × `gpu.tape.chunk_l2_permille` ÷ 1 000, arrondie à la puissance de deux inférieure, entre les bornes. **Quand la plateforme ne donne pas ce cache** (champ absent), la règle prend le cache de premier niveau de données lu (`l1d_bytes`) avec la même part, et à défaut des deux la page mémoire lue (`memory.page_bytes`) ; `setting.get` dit quelle branche s'applique ; jamais une taille supposée | 4 Kio à 4 Mio | octets | global | rechargement (module) | — |
| `gpu.tape.chunk_l2_permille` | entier | 250 ; `machine = none` ; `reasoning` : pendant l'encodage, un worker lit un morceau, écrit les commandes natives et lit la table des poignées : un quart de sa part de cache va au morceau ; `to_measure` `bench/gpu-enregistrement` ; bornes : la seule borne utile est celle de `gpu.tape.chunk_bytes` (4 Kio au moins), celle-ci n'exclut que zéro et plus que le cache entier | 1 à 1 000 | ‰ | global | rechargement (module) | — |
| `gpu.tape.chunks` | entier | règle : `gpu.tape.commands_per_image` × taille moyenne d'une commande × `gpu.images_in_flight_capacity` ÷ `gpu.tape.chunk_bytes`, plus les bandes gardées | 16 à 1 048 576 | morceaux | global | rechargement (module) | — |
| `gpu.tape.commands_per_image` | entier | 65 536 ; `to_measure` (P3, `bench/rendu-1m-instances`) | 1 024 à 16 777 216 | commandes | global | rechargement (module) | — |
| `gpu.encode.min_block_words` | entier | 0 (aucun plancher : les blocs ne suivent que le partage équitable entre workers, §3.10) ; `machine = none` ; `to_measure` `bench/gpu-enregistrement`, qui mesure par API le coût fixe d'un command buffer natif et le coût d'un mot, et en tire le plancher (le nombre de mots qui coûte autant qu'un command buffer) | 0 à 16 777 216 | mots | global | immédiat | — |
| `gpu.retire.capacity` | entier | 65 536 ; `reasoning` : les destructions de plusieurs images de chargement progressif ; une file pleine refuse et le dit | 1 024 à 16 777 216 | demandes | global | rechargement (module) | — |
| `gpu.readback.max_rings` (amendement 8, ligne 6) | entier | 64 ; `machine = none` ; `reasoning` : le §3.13 nomme six usages d'un anneau de lecture (horodatages, identifiant au pixel, tailles compactées, statistiques, captures, marqueurs relus) ; même un anneau par usage et par image en vol (`gpu.images_in_flight_capacity`, trois au plus) en fait 18, et 64 en laisse plus du triple aux anneaux d'un jeu ; 16 octets par place, réservés à l'ouverture ; `to_measure` au rapport de `metal-L1` (anneaux vivants au plus haut) | 1 à 65 536 | anneaux | global | rechargement (module) | — |
| `gpu.bind.neutral_buffer_bytes` (amendement 8, ligne 9) | entier | 65 536 ; `machine = none` ; `reasoning` : la plus grande plage qu'une vue de tampon constant donne d'un coup sous Direct3D 12 (4 096 éléments de 16 octets) et la valeur courante de la plage d'un tampon uniforme sous Vulkan ; une lecture d'un indice périmé dans cette plage lit des zéros, jamais une mémoire rendue (§3.8) ; une allocation par appareil, à l'ouverture | 16 à 16 777 216, multiple de 16 | octets | global | rechargement (module) | — |
| `gpu.readback.slots` | entier | 64 ; `reasoning` : plusieurs lectures par image sur `gpu.images_in_flight_capacity` images ; c'est le défaut d'un anneau, qu'un propriétaire peut demander plus grand à sa création, dans les mêmes bornes | 4 à 4 096 | cases | global | création de l'anneau | — |
| `gpu.read.max_bytes` | entier | 64 Mio ; `reasoning` : une commande de lecture ne vide pas la mémoire | 4 Kio à 4 Gio | octets | global | immédiat | — |
| `gpu.queue.compute` | choix `auto`, `native`, `fold` | `auto` (§3.9) ; Metal : repliée jusqu'à B-GPU-3 | — | — | global | rechargement (module) | — |
| `gpu.queue.copy` | choix `auto`, `native`, `fold` | `auto` : réelle si une file de copie distincte existe | — | — | global | rechargement (module) | — |
| `gpu.queue.background` | choix `auto`, `native`, `slices`, `off` | `auto` : réelle à priorité basse si lue, sinon tranches | — | — | global | rechargement (module) | — |
| `gpu.watch.hang_ms` | entier | 2 000 ; `standard:` délai par défaut de détection d'un GPU bloqué sous Windows, 2 secondes (M8, page du 5 novembre 2025, relue le 2026-11-27) ; `machine = none` ; `reasoning` pour toutes les plateformes : sous Windows, au-delà de ce délai le système réinitialise le pilote, un délai plus long ne verrait donc jamais la panne avant lui ; ailleurs, aucun délai documenté n'a été trouvé (Metal, Vulkan) et une valeur commune garde un seul comportement ; un hôte d'outil qui lance de longs calculs (cuisson hors ligne) le relève | 100 à 60 000 | ms | global | immédiat | — |
| `gpu.kept.max_tapes` | entier | 512 ; `machine = none` ; `reasoning` : les passes d'un graphe d'image complet se comptent en centaines ; au-delà, une bande gardée se réencode ; `to_measure` en P3 (`bench/scene-immobile-gpu`) | 0 à 65 536 | bandes | global | rechargement (module) | — |
| `gpu.kept.pools` | entier | règle : `gpu.kept.max_tapes` × `gpu.images_in_flight_capacity` (une réserve par copie gardée et par image en vol) | 0 à 1 048 576 | réserves | global | rechargement (module) | — |
| `gpu.pools.background` | entier | règle : le nombre de workers de service appliqué (`Scheduler::worker_counts()`) × `gpu.images_in_flight_capacity` ; `reasoning` : un lot de fond par worker de service et par image de retard possible ; **la taille vaut par famille de files** (amendement 6 ; sous Metal, une famille est une file native, P152) : une réserve ne sert que sa famille, donc chaque famille a son réservoir, de cette taille | 1 à 65 536 | réserves par famille | global | rechargement (module) | — |
| `gpu.pools.spare` | entier | règle : le nombre de workers de frame appliqué ; `reasoning` : une réserve de secours par worker dont la réserve est encore occupée ; **par famille de files** (amendement 6), pour la même raison | 1 à 65 536 | réserves par famille | global | rechargement (module) | — |
| `gpu.pools.max_growth_factor` | entier | 4 ; `machine = none` ; `reasoning` : un réservoir qui a dû quadrupler ne répond plus à un pic mais à une carte qui n'avance plus ; au-delà, la croissance s'arrête et le refus reste dit (§3.10) ; il dimensionne aussi la file sans verrou de chaque réservoir de la frontière Metal à sa création (amendement 5, ligne 3) | 1 à 64 | × la taille de départ | global | rechargement (module) (raison : la file de chaque réservoir est réservée à sa création à cette borne, et une file pleine perdrait une réserve) | — |
| `gpu.shared.images` | entier | 3 ; `machine = none` ; `reasoning` : une surface que le jeu écrit, une que l'éditeur montre, une prête à montrer : quand l'éditeur rend chaque surface dans l'image qui suit, le jeu en trouve toujours une libre et rien n'est copié (§3.19 ; essai `shared_ring_steady_state_never_skips`) ; lu du seul côté qui exporte, et envoyé à l'autre | 2 à 8 | surfaces | global | rechargement (module) | — |
| `gpu.timing.calibration_ms` | entier | 1 000 ; `machine = none` ; `reasoning` : les deux horloges dérivent lentement, un étalonnage par seconde suffit à garder les chronologies alignées ; `to_measure` (dérive mesurée par l'essai de temps de `gpu-L7`) | 10 à 600 000 | ms | global | immédiat | — |
| `gpu.shader.trust_key` | texte (clé publique Ed25519) | vide, et alors aucun artefact n'est accepté ; posé par la préparation du jeu ; `machine = none` | 64 caractères hexadécimaux | — | global | **build** (raison : une clé changée à l'exécution par du code sûr romprait le sceau, §3.14) | — |
| `gpu.pipeline_cache.enable` | booléen | `true` ; `machine = none` ; `reasoning` : relire le cache du pilote évite de recompiler les pipelines à chaque lancement (§3.14) ; sa limite est déclarée (DEC-241, question 9) | — | — | global ; `writer = player` | rechargement (module) | — |
| `gpu.pipeline_cache.keep_identities` | entier | 4 ; `machine = none` ; `reasoning` : une machine à deux cartes, plus un pilote mis à jour dont l'ancien cache n'a pas encore été remplacé, avec une de marge | 1 à 64 | identités | utilisateur | immédiat | — |
| `gpu.pipeline_cache.max_bytes` | entier | règle : deux fois la taille du dernier cache écrit, dans les bornes ; `reasoning` : un cache ne grandit que de ce qu'un chargement ajoute | 1 Mio à 16 Gio | octets | utilisateur | immédiat | — |
| `gpu.epoch.stall_ms` | entier | 1 000 ; `machine = none` ; `reasoning` : ne compte que les **lots d'image**, qui se ferment dans leur image ; une époque retenue une seconde entière par un lot d'image dit un jeton gardé hors de son lot. Ce délai dit une **fuite de jeton**, pas un GPU bloqué : il est à part de `gpu.watch.hang_ms` | 10 à 600 000 | ms | global | immédiat | — |
| `gpu.epoch.background_stall_ms` | entier | 60 000 ; `machine = none` ; `reasoning` : un lot de fond (chargement, travail de fond) peut rester ouvert longtemps sans faute ; au-delà d'une minute, il est signalé comme oublié (`gpu.epoch_stalled`, avec la sorte du lot). Un signal, pas une alerte de sûreté | 1 000 à 3 600 000 | ms | global | immédiat | — |
| `gpu.epoch.snapshots` | entier | règle : 2 × (`gpu.images_in_flight_capacity` + 1) ; `reasoning` : une époque se clôt par point de service et le GPU a au plus `gpu.images_in_flight_capacity` images de retard ; le double laisse une image qui enjambe un point de service sans bloquer ; plein, l'époque n'avance plus (sûr, compté) | 4 à 1 024 | relevés | global | rechargement (module) | — |
| `gpu.watch.metal_mode` | choix `notify`, `slices` | `notify` (§3.11 : la première file qui finit réveille) ; `machine = none` ; `to_measure` `bench/gpu-soumission` (allocations du système par notification) | — | — | global | rechargement (module) | — |
| `gpu.watch.metal_slice_us` | entier | 1 000 ; `machine = none` ; `reasoning` : en repli `slices`, une file armée qui n'est pas la plus ancienne est vue au plus une milliseconde après sa fin, soit la période d'un écran à 1 000 Hz ; `to_measure` `bench/gpu-soumission` | 50 à 100 000 | µs | global | immédiat | — |
| `gpu.watch.thread_class` | choix (classes de l'ordonnanceur) | `prompt` ; `reasoning` : le réveil sert la borne d'images en vol | — | — | global | rechargement (module) | — |
| `gpu.wait.max_ms` | entier | 10 000 ; `reasoning` : borne des attentes des outils (`gpu.queue.wait`) | 1 à 600 000 | ms | global | immédiat | — |
| `gpu.device.close_wait_ms` | entier | règle : la valeur de `gpu.watch.hang_ms` ; `reasoning` : à la destruction de l'appareil (hors image), on attend une fois la fin du travail en vol aussi longtemps qu'une carte saine peut le faire ; au-delà, la carte est tenue pour bloquée et les objets natifs sont gardés jusqu'à la fin du processus, jamais rendus sous elle (P4, P81, amendement 2) | 0 à 600 000 | ms | global | rechargement (module) ; raison : la frontière ne dépend d'aucune crate du moteur et sa destruction ne prend pas d'argument, la valeur lui est donc donnée avec les options d'ouverture ; un changement vaut pour l'appareil ouvert ensuite | — |
| `gpu.tile.mode` | choix `auto`, `on`, `off` | `auto` : la capacité lue (§3.16) | — | — | global | rechargement (module) | — |
| `gpu.path.force` | réglage à clé (clé : nom d'une capacité de la table des chemins sans réglage propre, §3.5 ; valeur : un chemin de la ligne ou `off`) | vide (toutes les capacités suivent ce qui est lu) ; `machine = none` | les clés et chemins de la table ; une valeur inconnue est refusée par son nom | — | global | rechargement (module) | — |
| `gpu.metal.kept_tape_icb` | choix `auto`, `off` | `auto` : une bande gardée qui s'y prête devient un tampon indirect réexécuté (§3.10) ; `to_measure` `bench/gpu-enregistrement`, `bench/scene-immobile-gpu` | — | — | global | rechargement (module) | — |
| `gpu.indirect.max_level` | entier | règle : le plus haut niveau que l'appareil porte, au plus 2 (le 3 est le module `gpu_work_graphs`) | 1 à 3 | niveau | global | rechargement (module) | — |
| `gpu.mesh.mode`, `gpu.rays.mode` | choix `auto`, `off` | `auto` : la capacité lue | — | — | global | rechargement (module) | par niveau (`off` aux niveaux bas si un banc le justifie) |
| `gpu.surface.final_copy` | choix `auto`, `compose`, `copy`, `direct` | `auto` : `compose` quand une passe finale est donnée, `copy` sinon (couche Metal réglée en conséquence, §3.20), `direct` là où l'acquisition n'attend pas et que la présentation le demande ; `to_measure` `bench/gpu-presentation-copie` | — | — | global | rechargement (ressource `surface`) : changer de chemin change le réglage de la couche et le format de l'image de sortie, la surface est donc recréée à la frontière suivante, hors de l'image | — |
| `gpu.validate.tracking` | booléen | `by_host(development = true, shipped = false)` ; `reasoning` : la détection n'est jamais éteinte en développement (contre RDG-F13) | — | — | global | immédiat | — |
| `gpu.validate.declared_accesses` | booléen | `true` ; `machine = none` ; `writer = author` ; `reasoning` : tient la règle du projet pour toute barrière entre accès déclarés (DEC-241, question 8 (b), §3.9) ; l'éteindre est une exception que le projet choisit, dite au démarrage, jamais un défaut | — | — | global | rechargement (module) | — |
| `gpu.validate.aliases` | booléen | `false` ; `machine = none` ; `writer = author` ; `reasoning` : la recherche, à chaque accès d'une ressource placée, des autres ressources de sa plage (P168) ; « mesurer, puis décider » (DEC-253) : `bench/gpu-alias-controle` compare `true` et `false` dans le jeu livré ; dans le bruit, un amendement passe le défaut à `true` et ferme la limite ; sinon il reste `false` et le chiffre est publié (retouches de l'amendement 7) | — | — | global | rechargement (module) | — |
| `gpu.validate.access_memory_permille` | entier | 10 ; `machine = none` ; `reasoning` : comme la table de liaison (`gpu.table.memory_permille`), les enregistrements d'accès ne prennent pas plus de 1 % du budget ; la capacité est cette part du budget ÷ la taille d'un enregistrement, bornée par `gpu.objects.*` (§3.9) ; `to_measure` `bench/gpu-soumission` | 1 à 200 | ‰ du budget | global | rechargement (module) | — |
| `gpu.validate.api` | booléen | `false` ; la CI le pose ; `reasoning` : coût élevé des couches de validation | — | — | global | rechargement (module) ; Metal : rechargement (hôte), raison : variable posée au lancement | — |
| `gpu.validate.max_subresources` | entier | 1 048 576 ; `reasoning` : taille réservée du vérificateur | 1 024 à 67 108 864 | sous-ressources | global | rechargement (module) | — |
| `gpu.diag.markers` | choix `off`, `passes`, `commands` | `passes` ; `to_measure` B-GPU-11, qui vérifie le **budget de coût** de ≤ 1 % du temps GPU d'une image (un budget, pas un seuil de choix entre options, DEC-130 ; s'il est dépassé, le coût se réduit, le défaut reste `passes` tant que le rapport de panne en a besoin) | — | — | global | immédiat | — |
| `gpu.diag.marker_slots` | entier | 1 024 ; `reasoning` : passes d'une image, toutes files | 64 à 65 536 | passes | global | rechargement (module) | — |
| `gpu.diag.api_fault_trail` | booléen | `true` ; `to_measure` B-GPU-11 (DRED, état par encodeur de Metal) | — | — | global | rechargement (module) | — |
| `gpu.crash.dir` | texte (chemin) | règle : dossier de données de l'utilisateur, sous-dossier du projet (fait `os.user_data_dir`) | 1 024 caractères | — | utilisateur | immédiat | — |
| `gpu.crash.keep` | entier | 16 ; `reasoning` : quelques pannes gardées, les plus anciennes effacées | 1 à 1 024 | rapports | utilisateur | immédiat | — |
| `gpu.crash.pause_ms` | entier | 100 ; marque `test` ; `machine = none` ; `reasoning` : la pause ne sert qu'à lire l'anneau de marqueurs (quelques lectures volatiles) pendant que la file attend ; cent millisecondes laissent ce temps sur une machine chargée, et restent loin des délais de détection d'un blocage connus (le nôtre, `gpu.watch.hang_ms` ; celui de Windows, deux secondes par défaut, M8) | de 1 ms à **strictement moins** que le plus petit de `gpu.watch.hang_ms` et du délai de garde du système quand il est connu (Windows : M8) ; une valeur hors de cette plage, y compris le défaut quand `gpu.watch.hang_ms` est baissé sous lui, est refusée par son nom (`gpu.crash.pause_too_long`) et la pause n'a pas lieu, pour qu'une pause ne soit jamais prise pour une panne | ms | global | immédiat | — |
| `gpu.lost.policy` | choix `reopen`, `stop` | `reopen` (décidé par DEC-241, question 2 du §13.4) | — | — | global ; `writer = player` | immédiat | — |
| `gpu.lost.max_reopens` | entier | 3 ; `reasoning` : au-delà, la panne revient et la réouverture ne sert plus | 0 à 100 | réouvertures | global | immédiat | — |
| `gpu.timing.scopes` | choix `off`, `passes`, `labels` | `passes` | — | — | global | immédiat | — |
| `gpu.timing.history_ms` | entier | 2 000 ; `machine = none` ; `reasoning` : deux secondes d'historique, ce qu'un profileur affiche d'un coup d'œil | 100 à 600 000 | ms | global | rechargement (ressource) | — |
| `gpu.timing.history_images` | entier | règle : `gpu.timing.history_ms` × la plus haute cadence des écrans lus (fait demandé à `presentation.md`, §13.6), à défaut la borne haute de `frame.output.rate_hz` (`frame.md`) ; jamais une cadence supposée ; et la taille de l'historique des heures de présentation de chaque surface (prise à `create_surface`, passée par `t3dd_gpu` dans la description de la surface ; une surface vivante garde la sienne jusqu'à sa fin ; `recreate` ne la change pas ; plein, la plus ancienne heure est remplacée et comptée ; amendement 5, ligne 13) | 8 à 1 048 576 | images | global | rechargement (ressource) | — |
| `gpu.metal.presented_times` | choix `keep`, `estimate` | `keep` ; `to_measure` `bench/pacing` (garde contre sans garde, amendement 5, ligne 13) ; `keep` : les images présentées sont gardées jusqu'à leur heure (P149) ; `estimate` : aucune image gardée après son lot, l'heure rendue est l'heure visée ou celle du lien, dite `Estimated` ; sans effet hors de Metal, où la question ne se pose pas (les autres API donnent leurs heures sans garder d'image) | — | — | global | rechargement (module) | — |
| `gpu.capture.max_images` | entier | 8 ; `reasoning` : une capture d'outil est lourde | 1 à 600 | images | global | immédiat | — |
| `gpu.memory.warning_permille`, `gpu.memory.critical_permille` | entier | 850, 950 ; `machine = none` ; `reasoning` : deux marges sous le budget que le système donne, avertir d'abord, rendre les blocs vides ensuite ; `to_measure` sous pression simulée (essai `memory_pressure_trims`) | 100 à 1 000 | ‰ du budget | global | immédiat | — |
| `gpu.objects.max_buffers`, `.max_textures`, `.max_pipelines`, `.max_accels`, `.max_heaps` | entier | règle : la taille de la table des ressources (`gpu.table.resource_slots`) pour les tampons et les textures ; 65 536 pipelines et 65 536 structures (`reasoning` : un jeu complet en compte quelques milliers ; `to_measure` en P3) ; tas : budget ÷ `gpu.heap.block_bytes` | 64 à 16 777 216 | objets | global | rechargement (module) | — |
| `gpu.debug.retire_delay_images` | entier | 0 ; marque `development` | 0 à 64 | images | global | immédiat | — |
| `gpu.debug.poison_retired` | booléen | `false` ; marque `development` | — | — | global | immédiat | — |
| `offload.enable` | booléen | `true` | — | — | global | immédiat | — |
| `offload.hysteresis_ms` | entier | 500 ; `machine = none` ; `reasoning` : une durée, pas un nombre d'images, pour que la bascule ne change pas de sens plus de deux fois par seconde quelle que soit la cadence ; `to_measure` `bench/offload` | 10 à 60 000 | ms | global | immédiat | — |
| `offload.variant.pin` | réglage à clé (clé : nom du nœud ; valeur `auto`, `cpu`, `gpu`) | vide (aucun nœud épinglé) ; `machine = none` | les nœuds déclarés à deux versions | — | global | point de service | — |
| `offload.gpu_headroom_permille` | entier | 900 ; `reasoning` : viser 100 % du GPU n'est pas le but (DEC-173) | 100 à 1 000 | ‰ de la période | global | immédiat | — |
| `offload.background.budget_permille` | entier | 100 ; `to_measure` `bench/offload` | 0 à 1 000 | ‰ de la période | global | immédiat | — |
| `offload.background.slice_us` | entier | 500 ; `to_measure` `bench/offload` | 50 à 100 000 | µs | global | immédiat | — |

**Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage.**

| Constante | Valeur | Raison |
|-----------|--------|--------|
| planchers d'API | Direct3D 12 modèle 6.6 et barrières renforcées ; Vulkan 1.3 ; Metal 4 en voie principale, chemin Metal 3 écrit ; sous Apple, famille Apple7 (`APPLE_FAMILY_FLOOR`) et macOS 15, iOS 18, iPadOS 18, tvOS 18, visionOS 2 (`APPLE_SYSTEM_FLOOR`, amendement 7), constantes de `t3dd_metal_bridge` | décision du mainteneur (DEC-158) ; les changer est une décision, pas un réglage. la famille Apple et les systèmes d'Apple minimaux sont décidés par DEC-241 (questions 4 et 5 du §13.4) ; un Mac à processeur Intel est refusé par son nom (§3.6). Les noms `APPLE_FAMILY_FLOOR` et `APPLE_SYSTEM_FLOOR` sont ceux du code. Les ensembles de résidence existent dès macOS 15, iOS 18 et iPadOS 18 (fiche `MTLResidencySet`, lue le 2026-11-27), ce qui fonde ce plancher. **tvOS 18 et visionOS 2** y entrent (DEC-252, question 10 (a) du §13.4, amendement 7) : les ensembles de résidence y existent dès ces versions (fiche `MTLResidencySet`, plateformes lues le 2026-11-29 : tvOS 18.0, visionOS 2.0) ; `APPLE_SYSTEM_FLOOR` a donc quatre entrées (macOS 15, iOS et iPadOS 18, tvOS 18, visionOS 2), et un système sous la sienne est refusé par `gpu.adapter_below_floor { missing: "system.version" }` ; `APPLE_BUFFER_COPY_ALIGNMENT` est déjà la valeur la plus stricte, partout : rien n'y change |
| plus grand côté d'une texture 2D, par famille Apple (`APPLE_TEXTURE_2D_SIDE_BY_FAMILY`) | Apple7, Apple8, Apple9 : 16 384 pixels ; Apple10, Apple11 : 32 768 pixels | **imposée par l'API** : *Metal Feature Set Tables*, page 8, ligne « Maximum 2D texture width and height » (version du 23 octobre 2026, lue le 2026-11-27) ; aucune méthode de l'appareil ne la donne. La frontière prend la valeur de la plus haute famille de la table que l'appareil porte (`supportsFamily`) : une famille plus récente que la table garde la valeur de la plus haute qu'elle porte aussi, qui est un minimum sûr (note 1 de la fiche : tout appareil Metal 3 et Metal 4 porte au moins les limites d'Apple7). Si `objc2-metal` 0.3.2 ne nomme pas une famille de la table (Apple10, Apple11), la frontière ne la demande pas : la plus haute famille nommée qu'elle peut demander donne la valeur, toujours un minimum sûr (par exemple 16 384 si Apple9 est la plus haute nommée). Vérifiée avant chaque création de texture (P9) |
| alignement des copies de tampon à tampon (`APPLE_BUFFER_COPY_ALIGNMENT`) | 4 octets (décalages et taille), sur tous les systèmes d'Apple | **imposée par l'API** : fiche `copy(from:sourceOffset:to:destinationOffset:size:)` (« sous macOS … un multiple de 4, mais toute valeur sous iOS et tvOS », lue le 2026-11-27). La valeur la plus stricte vaut partout, parce qu'un binaire compilé pour iOS peut tourner sous macOS (application d'iPad sur Mac) et sur le casque (son plancher se lit alors comme le §3.6 le dit) : un choix à la compilation y serait faux. Ce qu'on perd : sous iOS, une copie à un décalage non multiple de 4 est refusée alors que Metal l'accepterait ; les régions du moteur sont toujours alignées. Vérifiée avant chaque copie (P53) |
| alignement d'une copie de texture vers un tampon (`APPLE_TEXTURE_TO_BUFFER_ALIGNMENT`) | 16 octets | **imposée par l'API** : *Metal Feature Set Tables*, page 8, ligne « Buffer alignment for copying an existing texture to a buffer », 16 octets d'Apple3 à Apple11 (lue). S'ajoute à la règle des fiches de copie entre tampon et texture : décalage, octets par rangée et par image multiples de la taille du pixel, octets par rangée au plus la taille du pixel fois le plus grand côté (P53) |
| alignement d'une tranche de l'anneau d'envoi (`UPLOAD_SLICE_ALIGNMENT`, amendement 8, ligne 7) | la plus grande de `APPLE_BUFFER_COPY_ALIGNMENT` et de la taille d'un pixel, ou d'un bloc compressé, des formats que la frontière admet : 16 octets aujourd'hui | **imposée par l'API, calculée** : une tranche peut être la source de toute copie, et la copie d'un tampon vers une texture demande un décalage multiple de la taille d'un pixel (fiches de copie entre tampon et texture, déjà tenues par la frontière) ; la valeur est calculée à la compilation sur la table des formats (une fonction constante), jamais écrite : un format plus large l'élève de lui-même |
| cibles de couleur par passe de rendu (`APPLE_COLOR_TARGETS_PER_PASS`) | 8 | **imposée par l'API** : *Metal Feature Set Tables*, page 8, « Maximum number of color render targets per render pass descriptor », 8 d'Apple2 à Apple11 (lue) ; borne l'indice d'une attache (P40) |
| latences admises du lien d'affichage (`APPLE_LINK_LATENCY_FRAMES`) | 1 et 2 images | **imposée par l'API** : fiche `preferredFrameLatency` de `CAMetalDisplayLink` (« les seules valeurs admises sont 1.0 et 2.0 », lue le 2026-11-28) ; aucune méthode ne la donne à l'exécution : constante nommée de `t3dd_metal_bridge`, comparée à chaque réglage (P155 ; amendement 3, ligne 1). Le choix entre les deux est à `presentation.md`, par ses réglages |
| largeur du compteur d'une file | 64 bits | invariant de structure : il ne revient jamais à zéro (à un milliard de valeurs par seconde, il dure plus de cinq siècles), et les trois API natives ont des compteurs de 64 bits (fences, sémaphores à compteur, événements partagés) |
| longueur maximale d'une plage d'exécution d'un tampon indirect sous Metal 3 | 16 384 commandes | **imposée par l'API** : la fiche d'Apple le dit (A11, lue le 2026-11-27) ; aucune méthode de l'appareil ne la donne, elle ne peut donc pas être lue au démarrage : constante nommée de `t3dd_metal_bridge`, vérifiée à chaque encodage (invariant 3) ; si Apple publie une méthode qui la donne, elle sera lue |
| alignement de l'adresse de la plage d'exécution sous Metal 4 | 4 octets | **imposée par l'API** (A8) ; non lisible sur l'appareil : constante nommée de `t3dd_metal_bridge`, vérifiée à l'encodage |
| version du format des bandes | un entier | identifiant de format |
| codes d'opération des bandes | une énumération | identifiants de format |
| largeur d'une poignée (rang et génération sur 32 bits chacun) | 64 bits | invariant de structure (`core.md`) |
| forme d'un marqueur écrit par le GPU | identifiant de passe et numéro d'image, 32 bits chacun | identifiant de format, lu après la panne |
| forme d'un enregistrement d'accès (contrôle des accès déclarés) | 32 octets pour l'écrivain, 16 par file logique ; 4 files logiques (`QueueRole`) | identifiant de format, comme la forme d'un marqueur ; le nombre de files logiques est celui du modèle (§3.9), pas un trait de machine |
| places de lecture rapides d'`arc-swap` par fil (`ARC_SWAP_FAST_SLOTS`) | 8 | **imposée par la bibliothèque** : `DEBT_SLOT_CNT` d'`arc-swap` 1.9.5 (`src/debt/fast.rs`, lu) ; elle n'est pas lisible à l'exécution ; un essai (`encode_never_touches_the_shared_count`) la vérifie à chaque montée de version |
| limites des API (taille des tables, groupes, charge du mesh, profondeur des rayons) | lues, jamais écrites | imposées par le matériel : détectées |

### Dans l'éditeur

Sans objet en P2 : le premier éditeur arrive en P3b (DEC-063), et la règle demande cette
section à partir de P3c. Ce qui viendra, pour mémoire : la liste des GPU et des capacités
(P3b), la vue des temps GPU par passe et de la mémoire (P3b), le visionneur des rapports de
panne (P8) ; chacun n'appellera que les commandes ci-dessus.


## 10. Stack et dépendances

**Choix des liaisons, sur les trois critères de DEC-102.** Toutes les sources de ce paragraphe
et du suivant ont été consultées le **2026-11-27** ; l'adresse de chacune est donnée.

| Besoin du moteur (et le chantier où il arrive) | `objc2-metal` 0.3.2 (imposée) | `apple-metal` 0.10.4 | `mtl-rs` 0.3.0 | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------------------|----------------------|----------------|-----------------------------------------------|
| Metal 4 : files, tables d'arguments, compilateur, archives (P2) | offert (types et méthodes présents, §3.2) | **absent** : les types de Metal 4 n'y sont que des poignées opaques, sans méthode | annoncé (« liaisons de Metal 4 ») ; la documentation de 0.3.0 n'a pas été construite sur docs.rs : couverture non vérifiable | — |
| ensembles de résidence, tampons indirects, événements partagés et leurs notifications, file d'entrée-sortie (P2, P4) | offert | ensembles de résidence (macOS 15), tampons indirects, événements partagés avec notifications : offerts ; file d'entrée-sortie : non trouvée | non vérifiable (même raison) | — |
| méthodes sûres là où l'appel est sûr (moins de code `unsafe` à notre charge) | sûreté annotée méthode par méthode : la plupart des créations de l'appareil sont sûres | API sûre en partie ; restent non sûrs l'accès à la mémoire d'un tampon, les envois et lectures de textures, les arguments, les command buffers à références non retenues | blocs `unsafe` internes, garanties non documentées | — |
| construction | Rust seul | **un pont en Swift**, qui exige la chaîne Swift d'Apple à la compilation et une seule version liée par binaire | Rust seul (sur `objc2`) | — |
| licence | Zlib OR Apache-2.0 OR MIT | MIT OR Apache-2.0 | MIT | — |

Sources : https://docs.rs/objc2-metal/0.3.2/objc2_metal/ ; https://docs.rs/crate/apple-metal/latest
(dépôt https://github.com/doom-fish/apple-metal-rs) ; https://docs.rs/crate/mtl-rs/latest (dépôt
https://github.com/computer-graphics-tools/mtl-rs) ; versions et licences sur
https://crates.io/crates/objc2-metal, https://crates.io/crates/apple-metal,
https://crates.io/crates/mtl-rs. **`metal` 0.33 est retiré de la comparaison** : ses auteurs le
déclarent déprécié et renvoient à `objc2` et `objc2-metal` (« Use of this crate is deprecated
[…] For new development, please use objc2 and objc2-metal instead », https://github.com/gfx-rs/metal-rs).
Verdict : `objc2-metal`, la seule qui offre Metal 4 sans pont dans une autre langue ; aucune
des deux autres ne retire la frontière (chacune garde des appels non sûrs là où notre chemin
chaud passe).

| Besoin du moteur | `ash` 0.38 (imposée) | `tracel-ash` 0.39.5 | `jay-ash` 0.25.0 | `vulkanalia` 0.35.0 | Si cela manque : ce que coûte de le compléter |
|------------------|----------------------|---------------------|------------------|---------------------|-----------------------------------------------|
| Vulkan 1.3 (plancher) | offert (1.3.281) | offert | offert | offert | — |
| tas de descripteurs EXT (tête de chaîne, DEC-158) | **absent** (publié en janvier 2026) | offert (en-têtes 1.4.357) | offert (1.4.369) | offert (en-têtes 1.4.343, publiés le 15 février 2026 ; l'extension date de 1.4.340) | écrire nous-mêmes les types et fonctions manquants dans la crate-frontière, à la main, ou générer nos liaisons à partir du registre de Khronos |
| commandes générées EXT, binaires de pipelines KHR, Vulkan 1.4, `VK_EXT_device_fault` à jour | absents ou anciens | offerts | offerts | offerts (générées depuis le registre) | idem |
| entretien | aucune publication depuis avril 2024 | une entreprise (dernière publication : août 2026) | une personne, publication chaque semaine, rupture à chaque version | une personne ; versions tous les un à deux mois jusqu'en février 2026, la suivante en préparation (journal des changements à jour en juillet 2026) | — |
| forme de l'API | la référence | celle d'`ash` | celle d'`ash` | **une autre** (ses propres traits d'extension) : un changement vers ou depuis elle réécrit la crate-frontière | — |
| licence | MIT OR Apache-2.0 | MIT OR Apache-2.0 | MIT OR Apache-2.0 | Apache-2.0 | — |
| ce que changer touche | la seule crate-frontière Vulkan | idem | idem | idem, plus la réécriture de ses appels | — |

Sources : https://crates.io/crates/ash ; https://crates.io/crates/tracel-ash (dépôt
https://github.com/tracel-ai/tracel-ash) ; https://crates.io/crates/jay-ash (dépôt
https://github.com/mahkoh/jay-ash) ; https://crates.io/crates/vulkanalia et son journal des
changements https://github.com/KyleMayes/vulkanalia/blob/master/CHANGELOG.md.

**Écart à la stack imposée** (`ash` 0.38) : le tas de descripteurs, tête de chaîne décidée
(DEC-158), n'existe pas dans la version publiée. Justification chiffrée : 0 des 3 extensions
de tête (tas de descripteurs, commandes générées EXT, binaires de pipelines) dans `ash` 0.38 ;
3 sur 3 dans les trois autres. **Décidé** (DEC-241, question 1 du §13.4) : **`tracel-ash`
0.39.5, à version exacte** (`=0.39.5`), dépendance de la seule crate-frontière Vulkan
(`t3dd_vulkan_bridge`) ; aucune autre crate ne la nomme. Retour à `ash` dès qu'une version
publiée porte les trois extensions de tête : le changement ne touche que cette crate, puisque
l'API est celle d'`ash`. Ce que `deny.toml` doit admettre est demandé au §13.6.

**Licences, toute la chaîne, avec les options retenues** (relevées sur crates.io le
2026-11-27 ; la résolution complète avec `cargo deny` se fait au premier lot de chaque crate,
puisque ce design ne lance pas Cargo) :

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `objc2-metal` | 0.3.2 | sans défaut ; seulement les fichiers des types employés, et `block2` (le bloc de notification des événements partagés, §3.11) | Zlib OR Apache-2.0 OR MIT | `objc2` 0.6.5 (MIT), `block2` 0.6.2 (MIT), `objc2-encode` 4.1.0 (MIT), `objc2-foundation` 0.3.2 (MIT), `objc2-core-foundation` 0.3.2 (Zlib OR Apache-2.0 OR MIT), `dispatch2` 0.3.1 (Zlib OR Apache-2.0 OR MIT), `bitflags` 2.13.2 (MIT OR Apache-2.0) | toutes dans la liste blanche ; admise |
| `objc2-quartz-core` | 0.3.2 | la couche de présentation Metal et son lien d'affichage seulement (options `CAMetalDisplayLink` et `CAFrameRateRange` en plus de celles de la couche, fiche docs.rs lue le 2026-11-28 ; amendement 3, ligne 1 ; amendement 5, ligne 11 : toutes les options nommées, `std`, `CALayer`, `CAMetalLayer`, `objc2-metal`, `objc2-core-foundation`, `CAMetalDisplayLink`, `CAFrameRateRange`, `CAEDRMetadata` (métadonnées HDR de la couche), `CABase` (`CACurrentMediaTime`, P158) et `objc2-core-graphics` (l'espace de couleur, ligne 14) ; amendement 8, ligne 11 : `CATransaction` (le cadre et l'échelle de la couche posés sans animation), qui ne prend que l'option `NSString` d'`objc2-foundation`, déjà prise : aucun paquet neuf) | Zlib OR Apache-2.0 OR MIT | idem | admise |
| `crossbeam-queue` (amendement 5, ligne 3) | 0.3.14 (la clé du workspace, prise par `t3dd_collections` ; `Cargo.lock` lu) | sans défaut, `std` | MIT OR Apache-2.0 | `crossbeam-utils` 0.8.23 (MIT OR Apache-2.0) ; déjà dans l'arbre, rien n'entre au `Cargo.lock` | admise ; dépendance de `t3dd_metal_bridge` (réservoirs de réserves, P183) ; poids : déjà compilée pour `t3dd_collections`, rien de plus |
| `objc2-app-kit` (amendement 5, ligne 9) | 0.3.2 (dans le cache de la machine) | sans défaut ; `std`, `NSResponder`, `NSView`, `NSGraphics`, `NSColorSpace`, `objc2-core-graphics`, `objc2-quartz-core` ; `NSScreen` pour les essais | Zlib OR Apache-2.0 OR MIT | avec ces options elle ne tire rien de neuf (`bitflags`, exigé par `NSView`, `objc2`, `objc2-foundation`, `objc2-core-foundation`, `objc2-quartz-core`, `objc2-core-graphics`) ; son option `objc2-quartz-core` ajoute à cette crate les options `CADisplayLink`, `CAMediaTiming`, `CAMediaTimingFunction`, `CAOpenGLLayer` ; **elle entre au `Cargo.lock`** | admise ; macOS seulement ; poids : 5,1 Mo de source dans le cache, dont seuls les fichiers des options prises se compilent ; temps de compilation non mesuré, relevé au lot ; sous iOS, iPadOS, tvOS et visionOS, `objc2-ui-kit` 0.3.2, ligne suivante (amendement 7) |
| `objc2-ui-kit` (amendement 7) | 0.3.2 (téléchargement accordé par le mainteneur le 2026-11-29 et fait le même jour, 551 Ko, DEC-253 : la crate est dans le cache ; la relecture de conformité de l'amendement 7 y a relu son `Cargo.toml`, qui confirme tout ce que cette ligne en dit) | **sans défaut** (le défaut prend environ trois cents options) ; `UIResponder` (la classe mère, sans laquelle `UIView` n'est pas déclarée), `UIView`, `objc2-quartz-core` (la méthode `layer`, qui rend une `CALayer`) ; pas `std` (`std = ["alloc"]`, `alloc = []` : elle n'active aucune dépendance, et rien du chemin de `UIView` n'en dépend), pas `objc2-core-foundation` (`bounds` et `frame` de la vue ne servent pas : la frontière lit ceux de la couche) | Zlib OR Apache-2.0 OR MIT (crates.io, version 0.3.2 du 2025-10-04, lue le 2026-11-29) | ses dépendances obligatoires, `objc2` (option `std`) et `objc2-foundation` (option `alloc`), sont au `Cargo.lock` ; ses options prises n'activent que deux dépendances facultatives, `bitflags` (par `UIView`, option `std`) et `objc2-quartz-core` (avec `CADisplayLink`, `CAFrameRateRange`, `CALayer`, `CAMediaTiming`, `CATransform3D` et `objc2-core-foundation`), **toutes deux déjà au verrou** (`bitflags` 2.13.2, `objc2-quartz-core` 0.3.2) ; les options d'`objc2-foundation` qu'elles ajoutent (`NSArray`, `NSAttributedString`, `NSCoder`, `NSDate`, `NSDictionary`, `NSObject`, `NSSet`, `NSString`, `NSUndoManager`, `NSUserActivity`) et celles d'`objc2-quartz-core` (`CALayer` : `bitflags` ; `CADisplayLink` : `NSRunLoop`…) n'activent que `bitflags`, déjà là (`Cargo.toml` d'`objc2-foundation` et d'`objc2-quartz-core` 0.3.2, cache, lus) ; aucune des options prises ne nomme une dépendance par la forme faible (`dep?/option`), celle qui a fait écrire `objc2-io-surface` au verrou (amendement 5, ligne 18 (c)) : **le seul paquet neuf au `Cargo.lock` est `objc2-ui-kit` 0.3.2** (constaté par Cargo : le `Cargo.lock` de `lot/P2-metal-pont-L1` au commit `7d37b357` ne gagne que ce paquet, et DEC-253 le dit vérifié avant et après) | admise ; iOS, iPadOS, tvOS, visionOS seulement (`cfg` de ces quatre systèmes) ; elle retire un `unsafe` de la crate (le message `layer`, P170) et la recherche de la classe par son nom ; poids : non relevé (rien dans le cache), temps de compilation relevé au lot |
| `openxr` (amendement 7, DEC-251) | 0.22.0 (crates.io, publiée le 2026-09-17, lue le 2026-11-29) | **sans défaut** (le défaut est `loaded`, le chargeur, qui est à `t3dd_openxr_bridge`) ; aucune option : les types de liaison de Vulkan (`openxr::Vulkan`) et de Direct3D 12 (`openxr::D3D12`, sous `cfg(windows)` dans la crate) ne demandent aucune option (`src/graphics/mod.rs`, lu) | MIT OR Apache-2.0 | `openxr-sys` 0.14.0 (MIT OR Apache-2.0 ; sans ses options `linked` et `static`, ni `cmake` ni `mint`), `libc` 0.2 (MIT OR Apache-2.0, déjà au verrou, 0.2.191) ; `libloading` 0.9 (ISC) seulement par l'option `loaded`, que prend `t3dd_openxr_bridge` | admise sous réserve de `cargo deny` au premier lot ; dépendance de `t3dd_vulkan_bridge` et de `t3dd_d3d12_bridge` sous leur option `xr` seulement, et de `t3dd_gpu_vulkan` et `t3dd_gpu_d3d12` sous la leur (types de leur API publique) ; deux paquets neufs au verrou avec `t3dd_openxr_bridge` (`openxr`, `openxr-sys`) ; poids non relevé ; **retouches de l'amendement 7** : les essais de `vulkan-pont-xr` et de `d3d12-pont-xr` qui ont besoin d'une instance prennent `openxr` en dépendance d'essai **avec** `loaded` (le chargeur, `libloading` 0.9, ISC, déjà admise pour `t3dd_openxr_bridge`), jamais dans le jeu livré : ces lots ne dépendent pas d'`openxr-pont-L1` |
| `objc2-compositor-services` (retouches de l'amendement 7) | 0.3.2 (crates.io, du 2025-10-04, lue le 2026-11-29 ; pas dans le cache : un téléchargement, à accorder au lot `metal-pont-xr`) | **sans défaut** (le défaut prend toutes les options) ; options au plus juste, à fixer par le lot sur ce qu'il appelle : `drawable`, `frame`, `frame_timing`, `layer_renderer`, `layer_renderer_configuration`, `view`, `objc2-metal` (manifeste `Cargo.toml.orig`, docs.rs, lu) | Zlib OR Apache-2.0 OR MIT | `objc2` (option `std`), et par ses options `objc2-metal` (options `MTL4CommandQueue`, `MTLCommandBuffer`, `MTLTexture`… de la même crate), `objc2-core-foundation`, `bitflags` : toutes déjà au verrou ; le seul paquet neuf attendu est elle-même (à constater par Cargo au lot) | admise sous réserve de `cargo deny` au lot ; `t3dd_metal_bridge` sous son option `xr`, visionOS et macOS seulement (`cfg`) ; poids non relevé |
| `objc2-core-graphics` (amendement 5, ligne 14) | 0.3.2 (dans le cache de la machine) | sans défaut ; `CGColorSpace` | Zlib OR Apache-2.0 OR MIT | ne tire que `objc2-core-foundation`, et `objc2` par l'option d'`objc2-quartz-core`, qui y ajoute `CGColor`, `CGContext`, `CGPath` ; **elle entre au `Cargo.lock`** ; l'option `objc2-core-graphics` d'`objc2-app-kit`, prise pour `NSColorSpace`, y ajoute `CGColor`, `CGColorSpace`, `CGContext`, `CGDirectDisplay`, `CGEventTypes`, `CGFont`, `CGImage`, `CGPath` et `objc2` (`objc2-app-kit` 0.3.2, `Cargo.toml`, lu) ; aucune crate de plus n'entre | admise ; poids : 920 Ko de source dans le cache ; temps non mesuré, relevé au lot |
| `dispatch2` (amendement 5, ligne 10) | 0.3.1 (au `Cargo.lock` de la branche du lot par la chaîne des liaisons ; pas encore sur `develop`) | sans défaut, `alloc` (`exec_async` met la fermeture en boîte ; `main` et `exec_async` ne sont sous aucune autre option, `src/queue.rs`, lu) | Zlib OR Apache-2.0 OR MIT | sans ses options par défaut, elle ne tire que `bitflags` ; `objc2` et `block2` sont facultatifs | admise ; dépendance directe de `t3dd_metal_bridge` (la fin d'une surface lâchée hors du fil principal) ; poids : 348 Ko de source, temps non mesuré |
| `objc2-metal` et `objc2-foundation`, options (amendement 5, ligne 11) | 0.3.2 | `objc2-metal` : l'option `objc2-core-foundation` (les heures de `presentDrawable:atTime:` et `presentedTime`, P149) ; `objc2-foundation` : `NSGeometry`, `NSRunLoop`, `NSString`, `NSData` (métadonnées HDR), et, pour les essais, `NSArray`, `NSBundle`, `NSDate` | — | — | admises |
| `block2` (amendement 1 point 20) | 0.6.2 | défaut (`std`) | MIT | `objc2` 0.6.5 (MIT) ; la même version que celle que `objc2-metal` tire déjà : rien de neuf dans la chaîne | admise |
| liaisons Vulkan : `tracel-ash` (DEC-241) | `=0.39.5` | `loaded` (chargement de la bibliothèque Vulkan à l'exécution) | MIT OR Apache-2.0 | `libloading` 0.9.1 (ISC) | ISC est dans la liste ; admise |
| `windows` | 0.62.2 | `Win32_Graphics_Direct3D12`, `Win32_Graphics_Dxgi`, `Win32_Graphics_Direct3D`, `Win32_Foundation`, `Win32_System_Threading`, `Win32_Security` | MIT OR Apache-2.0 | `windows-core`, `windows-link`, `windows-result`, `windows-strings`, `windows-implement`, `windows-interface` (MIT OR Apache-2.0) ; leurs macros tirent `syn`, `quote`, `proc-macro2` (MIT OR Apache-2.0) et `unicode-ident` (MIT OR Apache-2.0, et Unicode-3.0) | toutes dans la liste ; admise |
| `raw-window-handle` | 0.6.2 | défaut | MIT OR Apache-2.0 OR Zlib | aucune | admise |
| `ed25519-compact` (vérification de la signature d'un paquet de shaders, §3.14, dans les trois crates-frontière) | 2.6.1 | vérification seule, sans génération de clés | MIT | chaîne à relire par `cargo deny` au premier lot | admise (MIT est dans la liste blanche de `deny.toml`) |
| `blake3` (empreintes des artefacts et du cache du pilote) | 1.8.7, **déjà** dans `[workspace.dependencies]` (`core.md` §10) | celles de `core.md` : sans défaut, `std` | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | voir `core.md` | admise ; aucune dépendance neuve |
| `png` (écriture des captures) | 0.18.1 | défaut | MIT OR Apache-2.0 | `bitflags`, `crc32fast`, `fdeflate`, `flate2` (MIT OR Apache-2.0), `miniz_oxide` (MIT OR Zlib OR Apache-2.0), `simd-adler32` (MIT), `adler2` (0BSD OR MIT OR Apache-2.0), `cfg-if` (MIT OR Apache-2.0) | toutes admises (0BSD n'est pas dans la liste, mais `adler2` offre MIT) ; admise |
| bibliothèques des systèmes (Metal, QuartzCore, Vulkan du pilote, Direct3D 12, DXGI) | celles du système | — | licences des systèmes, non liées statiquement | — | hors de `deny.toml` |
| SDK optionnels chargés à l'exécution s'ils sont présents (DirectStorage, débogueur de plantage de NVIDIA, PIX, RenderDoc) | — | jamais liés, jamais requis | licences propres, **à lire avant tout chargement** (DEC-156, DEC-158) | — | demande au mainteneur au lot qui les charge |

**La règle « Ajouter ou changer une dépendance »** (`docs/regles/04-stack-imposee.md`), tenue pour
les quatre dépendances directes neuves de `t3dd_metal_bridge` (amendement 5, lignes 3, 9, 10, 14) :
le besoin, la version, la licence et le poids sont aux lignes ci-dessus ; les licences et leurs
chaînes sont de la liste blanche de `deny.toml` (lue) ; les lignes à ajouter au
`[workspace.dependencies]` du `Cargo.toml` racine, écrites par le lot (fichier accordé par la règle
de partage du §14) : `objc2-app-kit = { version = "0.3.2", default-features = false }`,
`objc2-core-graphics = { version = "0.3.2", default-features = false }`,
`dispatch2 = { version = "0.3.1", default-features = false }` (la crate prend l'option `alloc`) (`crossbeam-queue` y est déjà), et, par l'amendement 7, `objc2-ui-kit = { version = "0.3.2", default-features = false }` (la crate-frontière Metal prend ses trois options sous le `cfg` d'iOS, de tvOS et de visionOS ; ligne écrite par `metal-pont-L1`, après le téléchargement accordé) et `openxr = { version = "0.22.0", default-features = false }` (ligne écrite par le premier des lots `vulkan-pont-xr` et `d3d12-pont-xr`, ou par `openxr-pont-L1` de `presentation.md`, qui y ajoute `loaded` dans sa crate), et, par les retouches de l'amendement 7, `objc2-compositor-services = { version = "0.3.2", default-features = false }` (ligne écrite par `metal-pont-xr`, après son téléchargement accordé),
chaque crate les héritant par `workspace = true` avec ses options ; **la carte des crates**,
`docs/architecture/crates.md`, est produite par `dev.crate_map.generate` et jamais écrite à la main :
c'est **l'agent qui conduit** qui la régénère sur `develop` avec la fusion du lot, et `crate-graph`
y voit alors la crate-frontière tirer ces quatre crates extérieures, comme `objc2-metal` aujourd'hui.
Choix entre candidates (DEC-102) : capable (chacune couvre seule son besoin, sans autre candidate
dans le cache), rapide (aucune ne coûte sur le chemin d'une image, sauf la file des réservoirs,
écrite au §3.10), réversible (aucune ne sort de la frontière : changer de liaison ne touche que
`t3dd_metal_bridge`).


Aucune dépendance sous GPL, LGPL, MPL ou CDLA. `gpu-allocator` (MIT OR Apache-2.0) n'est pas
retenu (§11) ; il sert d'étalon au banc `prep-gpu-sous-allocation`.

**Pourquoi `ed25519-compact`, et pourquoi une signature.** Le `Cargo.toml` racine (lu le
2026-11-27) n'a aucune crate de signature ; il a `blake3`, qui fait les empreintes, et qui est
pris tel quel. Une empreinte ne suffit pas pour les shaders : l'appelant la donnerait avec les
octets, et du code sûr la recalcule ; seule une signature à clé privée hors du jeu et à clé
publique fixée au build tient la règle (§3.14). Une empreinte suffit, en revanche, pour le
cache du pilote, où aucune clé n'est possible : on n'y prend pas de signature. Entre
`ed25519-compact` (MIT, Rust pur, sans dépendance obligatoire d'après sa fiche) et
`ed25519-dalek` (BSD-3-Clause, admise aussi, mais une chaîne plus lourde), la plus petite est
prise ; son poids à la compilation est publié par le premier lot qui la tire.

**Les dépendances neuves hors des liaisons** (`04-stack-imposee.md`, « Ajouter une
dépendance », point 1). Leur poids à la compilation n'est **pas mesuré** ici (ce design ne lance
pas Cargo) : le premier lot qui les ajoute publie leur temps de compilation (`cargo build
--timings`) et leur part dans la mesure « crate feuille » de C-1.

| Dépendance | Ce qu'elle tire | Alternatives examinées | Pourquoi elle |
|------------|-----------------|------------------------|---------------|
| `raw-window-handle` 0.6.2 | aucune dépendance | nos propres types de poignées par plateforme | c'est la forme commune des poignées de fenêtre de l'écosystème : la fenêtre de `presentation.md` la donne sans conversion, et toute bibliothèque de fenêtre la parle ; nos types ne feraient que la recopier |
| `png` 0.18.1 (écriture des captures) | huit petites crates de compression et de sommes de contrôle (table ci-dessus) | `image` (beaucoup plus lourde : tous les formats) ; écrire nous-mêmes un PNG (il faut la compression de flux, donc la même chaîne) ; un format sans compression (fichier bien plus gros, mal lu par les outils) | la plus petite qui écrit un fichier que tout outil lit ; elle n'est tirée que par la commande de capture, dans `t3dd_gpu` |
| `arc-swap` 1.9.5 (MIT OR Apache-2.0 ; amendement 1, ligne 25), dans `t3dd_metal_bridge` et `t3dd_d3d12_bridge` | une seule dépendance obligatoire, `rustversion` (sa licence et sa chaîne sont à relire par `cargo deny` au premier lot) | une case `UnsafeCell` et un `unsafe impl Sync` à nous (écartée : une voie sûre existe, DEC-083) ; `sharded-slab`, `boxcar`, `crossbeam-epoch`, `once_cell`, `papaya` (raisons au §10, « les `unsafe` de structure ») | la seule voie trouvée qui range un objet compté, le lit sans verrou ni compteur partagé dans le cas courant, le retire et reprend la case, avec une API sûre |

### Frontières non Rust

Parler à Metal, à Vulkan et à Direct3D 12, c'est appeler du code qui n'est pas du Rust. Les
trois écrits de DEC-083 suivent ; le design **propose** les crates-frontière, l'agent qui
conduit le chantier les inscrit s'il le juge, dossier fait (DEC-086).

**Ce qui a été cherché, le 2026-11-27.** Recherches sur le web (requêtes, sans nom de projet) :
« safe Rust bindings Metal 4 MTL4CommandQueue crate » ; « safe Vulkan wrapper Rust
VK_EXT_descriptor_heap support crate » ; « safe Rust wrapper Direct3D 12 crate without
unsafe 2026 » ; puis lecture des fiches crates.io, de la documentation docs.rs et des dépôts
de chaque piste trouvée.

| Piste sans `unsafe` à notre charge | Source (consultée le 2026-11-27) | Ce qu'elle fait | Pourquoi elle ne convient pas |
|------------------------------------|----------------------------------|-----------------|-------------------------------|
| `wgpu` 30.0.2 (MIT OR Apache-2.0), interface sûre au-dessus des trois API | https://crates.io/crates/wgpu ; https://docs.rs/wgpu/30.0.2/wgpu/ | sûre, mûre, multiplateforme | **sur les capacités seules** : elle suit chaque ressource et choisit pour nous ce que ce design doit choisir : pas de Metal 4 (tables d'arguments, ensembles de résidence posés sur la file, barrières de file), pas de tas de descripteurs Vulkan, pas de files multiples à compteurs exposées, pas d'alias placés, pas de tampon indirect encodé par le GPU ; la stack la réserve à l'export (« jamais comme socle »). L'écart de vitesse que l'étude Blade lui mesure (enregistrement 1,3 à 5,9 fois plus coûteux sur six charges, B1, étude GPU §2.11) n'est qu'un appoint : un gain de vitesse ne justifie un `unsafe` qu'en dernier recours et par **notre** banc (DEC-086), et le rejet tient sans lui |
| `wgpu-hal` 30.0.2 | https://docs.rs/wgpu-hal/30.0.2/wgpu_hal/ | la couche sous `wgpu`, sans suivi | son API est elle-même **non sûre** (sa documentation : « une mauvaise utilisation cause souvent un comportement indéfini », exigences de sûreté « pas entièrement documentées ») : l'`unsafe` resterait chez nous, avec un modèle qui n'est pas le nôtre |
| `vulkano` 0.35.2 (MIT OR Apache-2.0), Vulkan sûr | https://crates.io/crates/vulkano ; https://docs.rs/vulkano/0.35.2/vulkano/ | sûr | Vulkan seul ; dernière publication en août 2025 ; suivi des ressources ; ni tas ni tampon de descripteurs trouvés dans sa documentation |
| `vulkane` 0.30.9 (MIT OR Apache-2.0), Vulkan généré du registre avec une couche sûre | https://crates.io/crates/vulkane ; https://docs.rs/crate/vulkane/latest | couche sûre à possession automatique, jeux de descripteurs, tampon de descripteurs, sémaphores à compteur, rendu dynamique | crate née en avril 2026, dizaines de versions par mois ; sa couche sûre ne dit rien du tas de descripteurs, des commandes générées ni du mesh, et renvoie au reste par une **échappée non sûre** ; Vulkan seul |
| `vulkan-rust` 0.10.2 (MIT OR Apache-2.0) | https://crates.io/crates/vulkan-rust | enveloppes « presque sûres » sur des liaisons générées | Vulkan seul ; couche dite « presque sûre » par sa propre documentation ; rien sur le tas de descripteurs |
| `objc2-metal` 0.3.2 seule | https://docs.rs/objc2-metal/0.3.2/objc2_metal/ | une bonne part des méthodes de création est marquée **sûre** (environ 230 sur 280 pour l'appareil) | les dessins de Metal 4, l'engagement d'un groupe de command buffers, la liaison d'une table d'arguments, l'exécution d'un tampon indirect, les copies et l'accès à la mémoire d'un tampon restent non sûrs : il faut une frontière, mais **petite** |
| `apple-metal` 0.10.4 (MIT OR Apache-2.0), « liaisons sûres de Metal » | https://docs.rs/crate/apple-metal/latest | pont en Swift, API sûre en partie | Metal 4 absent (types opaques) ; accès à la mémoire d'un tampon, arguments et command buffers non retenus restent non sûrs ; une chaîne Swift exigée à la compilation |
| `mtl-rs` 0.3.0 (MIT) | https://docs.rs/crate/mtl-rs/latest | liaisons sur `objc2`, Metal 4 annoncé | blocs `unsafe` internes sans garanties écrites ; documentation de la version courante non construite : rien de vérifiable sur sa sûreté |
| `ash` et ses dérivées, `vulkanalia`, `windows` | https://crates.io/crates/ash ; https://crates.io/crates/vulkanalia ; https://crates.io/crates/windows ; https://microsoft.github.io/windows-docs-rs/ | liaisons complètes | toutes leurs fonctions de l'API sont non sûres |
| `rusty-d3d12` 0.5.2, `oxidx` 0.12.0 (MIT), Direct3D 12 « sans `unsafe` » | https://docs.rs/crate/rusty-d3d12/latest ; https://crates.io/crates/oxidx | `rusty-d3d12` ne marque **pas** `unsafe` la plupart de ses fonctions « pour ne pas encombrer » et se dit lui-même « sale, avec des bogues » (dernière publication : mars 2022) ; `oxidx` est une enveloppe de bas niveau sur `windows` | une fonction marquée sûre sans garantie n'est pas sûre : elle cache l'`unsafe` au lieu de le prouver ; ni l'une ni l'autre n'écrit d'invariant |
| écrire le moteur sur un seul de ces paquets sûrs | — | — | perd une plateforme ou la voie de tête de chaque API, ce que DEC-148 et DEC-158 refusent |

**Conclusion : trois crates-frontière, une par API, minces, sans logique du moteur.** Leur
surface et l'audit de chaque appel natif sont en annexe de ce paragraphe (dossier DEC-086).

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_metal_bridge` | Metal et QuartzCore, par `objc2-metal` et `objc2-quartz-core` ; sous son option `xr` (visionOS, et macOS 26), les services de composition par `objc2-compositor-services` 0.3.2 (retouches de l'amendement 7 ; dossier sous ce tableau) | 2026-11-27 : `wgpu`, `wgpu-hal`, `objc2-metal` seule, `apple-metal`, `mtl-rs`, `metal` (adresses ci-dessus) | aucune liaison sûre de Metal 4 ; les appels du chemin chaud restent non sûrs dans toutes ; `metal` est déprécié | dessins, lancements, exécution de tampons indirects, engagement de groupes, liaison des tables, copies, lecture et écriture de la mémoire d'un tampon (tranches bornées), création d'une couche à partir d'une poignée de fenêtre, notifications d'événements partagés |
| `t3dd_vulkan_bridge` | Vulkan, par `tracel-ash` 0.39.5 (DEC-241) ; sous son option `xr`, la session d'un casque par `openxr` 0.22.0 (amendement 7, DEC-251 ; le dossier d'`openxr`, ses pistes et ses sources, est sous ce tableau) | 2026-11-27 : `wgpu`, `wgpu-hal`, `vulkano`, `vulkane`, `vulkan-rust`, `ash`, `tracel-ash`, `jay-ash`, `vulkanalia` (adresses ci-dessus) | les couches sûres n'ont pas la tête de chaîne (tas de descripteurs) et suivent les ressources ; toutes les liaisons complètes sont non sûres | toutes les fonctions employées, regroupées par objet |
| `t3dd_d3d12_bridge` | Direct3D 12 et DXGI, par `windows` ; sous son option `xr`, la session d'un casque par `openxr` 0.22.0 (amendement 7 ; même dossier, sous ce tableau) | 2026-11-27 : `wgpu`, `wgpu-hal`, `windows`, `rusty-d3d12`, `oxidx` (adresses ci-dessus) | toutes les méthodes COM sont non sûres ; les enveloppes « sûres » ne le sont que par leur étiquette | idem |

**Le dossier d'`openxr`, et celui des services de composition** (DEC-083, DEC-086 ; retouches de
l'amendement 7). Les trois écrits, recherches faites le 2026-11-29 :

- **Ce qui a été cherché.** (1) Une autre liaison d'OpenXR en Rust : crates.io et docs.rs
  (« openxr », « openxr-sys », « openxrs »), et le web (« Rust OpenXR bindings safe wrapper ») ;
  (2) une autre version de la crate `openxr` qui rendrait la création d'une session sûre ;
  (3) une autre approche : faire créer la session par un code sûr qui reçoive nos objets par un
  type, ou n'employer que des appels sûrs de la crate ; (4) pour le casque d'Apple, une liaison
  des services de composition plus sûre que `objc2-compositor-services`, ou une voie sans eux.
- **Les sources lues**, avec leur adresse :
  - https://crates.io/api/v1/crates/openxr (dernière version 0.22.0, du 2026-09-17) ;
    https://docs.rs/crate/openxr/latest (« High-level, mostly-safe OpenXR bindings ») ;
    https://github.com/Ralith/openxrs (le dépôt suivi) ; https://github.com/servo/openxrs (la
    branche de Servo, archivée le 2024-03-20, en lecture seule) ;
  - https://docs.rs/openxr/0.22.0/openxr/struct.Instance.html : `create_session` et
    `create_session_with_guard` sont `unsafe fn` (« the requirements documented by the graphics
    API extension must be respected ») ; `vulkan_graphics_device`, `create_vulkan_instance`,
    `create_vulkan_device` aussi ; `vulkan_legacy_instance_extensions`,
    `vulkan_legacy_device_extensions` et `graphics_requirements` sont sûres ;
  - https://docs.rs/crate/openxr/0.22.0/source/src/graphics/d3d.rs : sous Direct3D 12, la liaison
    et les images sont des pointeurs bruts (`*mut ID3D12Device`, `*mut ID3D12CommandQueue`,
    `*mut ID3D12Resource`) ;
  - `openxr-sys` (docs.rs) : la couche brute, où chaque appel est non sûr ;
  - https://docs.rs/objc2-compositor-services/0.3.2/objc2_compositor_services/ et la page de
    `cp_drawable` : toutes les fonctions sont `unsafe` (« must be a valid pointer ») ;
    https://crates.io/api/v1/crates/objc2-compositor-services/0.3.2 (Zlib OR Apache-2.0 OR MIT,
    du 2025-10-04) ; son manifeste (`Cargo.toml.orig`, docs.rs) : dépendances `objc2`,
    `objc2-core-foundation`, `objc2-metal`, `bitflags`, toutes déjà au verrou.
- **Pourquoi aucune piste ne convient.** (1) Aucune autre liaison maintenue n'a été trouvée :
  la branche de Servo est archivée, `openxr-sys` est la couche brute (plus d'`unsafe`, pas
  moins), et ce qui se construit au-dessus d'OpenXR en Rust emploie cette même crate ;
  (2) aucune version de `openxr` ne rend la création sûre : elle reçoit des poignées natives,
  dont la crate ne peut pas vérifier la validité, et le dit ; (3) un code sûr ne peut pas
  prouver qu'une poignée native est vivante et faite sur l'adaptateur que le runtime impose :
  c'est ce que la frontière tient (P196, P198) ; ce que la crate offre de sûr est déjà pris
  (les exigences, les noms d'extensions de `XR_KHR_vulkan_enable`, les chaînes d'images, leur
  prise et leur rendu, gardés derrière le jeton, P197) ; (4) sous visionOS, rien d'autre ne
  donne un espace immersif dessiné par Metal ; la liaison d'`objc2` est générée des en-têtes
  d'Apple, comme celles que la crate prend déjà.
- **Ce qui réduit les `unsafe`.** `create_session_with_guard` (la vie de l'appareil tenue par la
  possession, P198, sans contrat) ; `XR_KHR_vulkan_enable` préférée, qui laisse la frontière
  créer seule son instance et son appareil avec des appels sûrs (la voie `XR_KHR_vulkan_enable2`
  coûte P202 et P203, et se verrouille seule) ; la conversion du point d'entrée du chargeur, si
  le lot trouve une fonction de passage de la signature attendue appelable sans conversion, la
  remplace (P202) ; la session ne sort pas telle quelle (P197). Restent, par carte : Vulkan,
  P196, P199 (et P202, P203 sous `enable2`) ; Direct3D 12, P196, P201 ; Metal, P204 à P206.

**Ce que chaque frontière garantit**, le même pour les trois : chaque invariant dit **ce qui
le tient** (un type, un compteur, ou la frontière elle-même). Ce sont des mécanismes de
frontière (possession d'objets natifs, compteurs atomiques), pas de la logique du moteur. La
frontière n'emploie aucune crate du moteur. Ce qu'elle emploie : la bibliothèque standard ; les
liaisons de son API (table ci-dessus) ; `ed25519-compact` et `blake3`, pour le sceau des shaders
et l'en-tête du cache du pilote (§3.14) ; et le système de fichiers, par la bibliothèque
standard, pour une seule chose : le fichier du cache du pilote. Cette gestion du fichier (son
nom, son en-tête, son remplacement d'un coup, les `gpu.pipeline_cache.keep_identities` gardés)
est la plus petite part qui tienne la règle « aucune fonction sûre ne mène à un comportement
indéfini » pour ces octets : la sortir de la frontière, ce serait donner à du code sûr un chemin
pour passer des octets au pilote (§3.14). Elle reste donc un mécanisme de frontière, pas une
logique du moteur. **Rien ne bloque une image** : ces lectures et écritures de fichier, comme la
vérification des signatures et le calcul des empreintes, se font hors de l'image, à l'ouverture
de l'appareil (installation du module) et sur la tâche de fond qui possède le cache (§3.14 : fin
du chargement, sortie), sur un worker de service de l'ordonnanceur ; jamais sur un worker de
frame, ni au point de service.

1. **Durée de vie.** La frontière possède les objets natifs ; aucun ne sort d'elle, on n'en
   manipule que des rangs (`NativeSlot` : rang, génération et étiquette d'appareil, champs
   privés à la frontière). `release(slot)` est la seule façon d'en libérer un, et
   **la frontière refuse** (`Err(NotYet)`) tant que l'époque `r` notée au retrait n'est pas
   close (donc `r − 1` non plus) **et** que le GPU n'a pas atteint les valeurs soumises relevées
   à la clôture de `r` (`K ≥ r`, §3.12 point 3) : la même règle que le §3.12, pas une plus
   faible. Le retrait fait, dans cet ordre, marque, hausse du compteur de retraits, lecture de
   l'époque ; toutes ces opérations atomiques sont séquentiellement cohérentes. L'encodage
   ouvre son jeton puis lit marque et génération, et refuse un objet en retrait ; toute forme
   native gardée (command buffer ou liste resoumis, tampon indirect réexécuté) est vérifiée par
   `KeptObjects::verify`, qui exige un jeton ouvert et lit le compteur de retraits puis, s'il a
   bougé, la génération **et** la marque de chaque objet nommé. **Tenu par** : le type
   (`EpochGuard`, sans copie, refermé à la soumission ou à la destruction du lot ; `verify`
   qui demande `&EpochGuard`) ; les compteurs (`E`, `C[0]`, `C[1]`, `R`, `K`, anneau de
   relevés) ; la frontière (un seul appelant de `service`, ordre des opérations). **Essais** :
   `release_refused_while_batch_open`, `epoch_advances_every_service_point_under_load`,
   `resubmit_crossing_release_never_frees_early`,
   `kept_indirect_buffer_after_destroy_is_not_executed`, `leaked_guard_stalls_and_is_reported`,
   `snapshot_ring_full_delays_but_never_frees_early`.
2. **Mémoire visible du processeur.** *Aucune écriture du GPU par un shader* : la frontière
   refuse toute vue modifiable d'une allocation `Upload` ou `Readback` **ou d'un tampon marqué
   « anneau d'envoi », quel que soit son genre** (la règle tient à la région que le processeur
   écrit, pas au genre de mémoire ; amendement 2, ligne 8), ne met jamais leur
   adresse dans la table, et refuse un pipeline dont la réflexion écrit par une liaison
   d'envoi (§3.13). *Écritures du processeur* : par une tranche `&mut [MaybeUninit<u8>]` (amendement 5, ligne 4) bornée par la
   longueur du tampon et par la région que l'anneau a donnée ; deux tranches données ne se
   recouvrent jamais ; la frontière refuse un dépassement ; une région d'envoi n'est jamais
   destination d'une commande : un tampon marqué « anneau d'envoi » est refusé **à sa création**
   s'il demande un usage d'écriture de la carte (destination de copie, stockage, cible), et
   n'en reçoit donc jamais. Le GPU peut la lire pendant qu'on l'écrit : résultat faux, pas
   de faute de mémoire du processeur, et l'anneau l'empêche en ne rendant une région qu'après
   son compteur. *Lectures du processeur* : l'état de chaque case de lecture (`Free`,
   `Writing`, `Written`, `Borrowed`, `WritingDropped`, `Dropped`), changé par comparaison et
   échange sur un seul mot ; l'écrivain est marqué dès l'encodage ; une case abandonnée ne
   redevient libre que quand la file et la valeur de son écrivain sont atteintes, quelle que
   soit la file du suivant ; un lot gardé n'écrit aucune case ; l'anneau de marqueurs n'est
   jamais emprunté, il est recopié par des lectures volatiles après une perte (§3.13). **Tenu par** : la frontière (création des
   vues, réflexion des pipelines, mot d'état de chaque case) ; le type de l'emprunt
   (`MappedRead<'_>`), qui remet la case à `Free` en mourant et ne survit pas à l'anneau ;
   essais `readback_borrow_blocks_writer`, `readback_writer_blocks_borrow`,
   `dropped_slot_waits_for_its_writer_on_another_queue`, `upload_memory_refuses_writable_view`.
3. **Encodage.** Chaque appel vérifie ses indices et ses plages contre les tailles connues
   (tables, tampons d'arguments, plages indirectes, 16 384 commandes par plage sous Metal 3)
   avant l'appel natif ; un encodeur ouvert à la fois par command buffer. **Tenu par** : la
   frontière, par des comparaisons faites avant chaque appel natif.
4. **Fenêtre.** La surface possède l'objet `SurfaceWindow` qui garde la fenêtre en vie
   (§3.20) ; les poignées natives n'en sont lues que pendant un appel. **Tenu par** : le type
   (possession), vérifié par le compilateur ; aucun contrat écrit d'un autre design n'est
   nécessaire.
5. **Accès concurrents à la table des objets natifs.** La table est un tableau de cases
   **réservé à l'ouverture** (taille : les réglages `gpu.objects.*`), jamais agrandi ; une case
   libre se prend sur une pile sans verrou (un mot atomique de 64 bits : rang et étiquette
   contre la réutilisation) ; une création écrit l'objet dans sa case **avant** de publier le
   rang (écriture « release », lecture « acquire ») ; l'encodage (workers de frame) ne fait que
   lire des cases publiées ; une case n'est rendue à la pile qu'après un `release` accepté,
   donc après la clôture de l'époque de tout lot qui l'a lue (invariant 1). Aucun verrou, ni
   sur le chemin d'une image ni ailleurs. **Tenu par** : les ordres de mémoire atomiques et
   l'invariant 1. Le jeu d'appels de chaque objet natif depuis plusieurs fils est celui que
   l'API permet (Metal : un command buffer et ses encodeurs par worker ; les ensembles de
   résidence, que Metal ne protège pas, ne sont changés qu'au point de service, en série).
   **Ce que contient une case, sans aucun `unsafe` de table** (amendement 1, ligne 25) :
   - **Metal et Direct3D 12**, dont les objets sont comptés par le système : chaque case est un
     `ArcSwapOption<NativeObject>` de la crate `arc-swap`, à API sûre. La création y range
     l'objet (`store`) avant de publier le rang. L'encodage le lit par `load()`, qui « le plus
     souvent ne fait qu'emprunter l'objet » sans toucher au compteur de références partagé :
     lectures « toujours sans verrou, le plus souvent sans attente » (documentation d'`arc-swap`
     1.9.5, page des performances, lue le 2026-11-27). Le rendu accepté le retire
     (`store(None)`) au point de service. Aucun emprunt d'une époque close ne peut encore vivre :
     le dernier compte de l'objet tombe donc dans le point de service, et la destruction native
     s'y fait, jamais sur un worker de frame. L'allocation d'un `Arc` par objet se fait à sa
     création, hors image.
   - **Vulkan**, dont les poignées sont des valeurs (un entier de 64 bits, qui se copie) : chaque
     case est un `AtomicU64`, et lire une case est une lecture « acquire ». C'est la même règle de
     publication, sans `unsafe` ni comptage.
   - La génération et la marque de retrait restent les mots atomiques à côté de la case
     (invariant 1).
   - **Ce qui est rangé dans la table, et ce qui ne l'est pas.** Y sont les objets que les
     workers nomment en encodant : ressources, vues, échantillonneurs, pipelines, états de
     profondeur et de gabarit, fences de Metal 3, structures, tampons indirects. N'y sont pas,
     parce qu'aucun worker ne les nomme et qu'un seul fil les tient : les tas (`HeapCreator`),
     l'ensemble de résidence (`service`), les allocateurs de commandes (`WorkerLocal`), les tables
     d'arguments de Metal 4 (`WorkerLocal`) et les blocs de notification (le fil de veille).
   - **Les règles d'emploi d'`arc-swap` sur le chemin de l'encodage** (amendement 1, ligne 28 ;
     source d'`arc-swap` 1.9.5 lu) :
     - **(a) l'amorçage de chaque fil.** Le premier `load()` d'un fil lui crée un nœud, par une
       allocation (`LocalNode::with`, `Box::leak(Box::<Node>::default())`, `src/debt/list.rs`).
       La frontière fait donc ce premier `load()` sur **chaque worker de frame et de service**
       à l'installation du module, hors image, par une tâche d'amorçage lancée une fois sur
       chacun (demandée à `ordonnanceur.md`, §13.6). Un worker ajouté en marche est amorcé de
       même avant de recevoir un bloc. Les essais « zéro allocation » de C-2 tournent après cet
       amorçage, et le disent. Le nœud n'est jamais rendu : quand un fil finit, son nœud est
       marqué libre et repris par le fil suivant (`LocalNode` et sa destruction, même fichier,
       lu), si bien que leur nombre reste celui des fils vivants au plus haut ;
     - **(b) une lecture tenue le temps d'un appel natif, jamais plus.** Une lecture se prend,
       donne son pointeur à l'appel natif, et se rend aussitôt. Un fil n'a qu'un petit nombre de
       places de lecture rapides : `DEBT_SLOT_CNT`, huit dans `arc-swap` 1.9.5 (`src/debt/fast.rs`),
       plus une place de secours. Au-delà, la lecture incrémente le compteur partagé de l'`Arc`,
       ce qui serait une écriture partagée entre les cœurs. La frontière a ce nombre dans une
       constante nommée, avec sa source (`ARC_SWAP_FAST_SLOTS`, table des constantes, §9), comme
       une constante imposée par une API. Elle ne tient jamais plus de lectures à la fois, et
       n'appelle jamais `load_full` ni ne garde un `Arc` sur ce chemin. **Un appel qui demande
       plusieurs objets à la fois** ne les tient pas tous :
       - un descripteur de passe aux attaches nombreuses se remplit attache par attache, chaque
         lecture rendue après son affectation ;
       - une liaison de plusieurs ressources se coupe en appels d'au plus
         `ARC_SWAP_FAST_SLOTS` objets, que l'API permet de faire en plusieurs fois (une plage
         de liaison, une liste de résidence) : un appel natif de plus par tranche, non mesuré,
         chiffré par `bench/gpu-enregistrement`.

       Ce que l'API Metal retient elle-même, par exemple un descripteur qui garde sa texture,
       est son propre compte, hors de notre table, compté par B-GPU-2. Essai
       `encode_never_touches_the_shared_count` : pendant un encodage chargé, le compteur de
       chaque `Arc` de la table ne bouge pas ;
     - **(c) une lecture ne survit jamais à son jeton, par le type.** La table n'offre pas
       `load()` à son appelant. Elle offre `read(rank, guard: &'g EpochGuard) ->
       Option<NativeRead<'g, T>>`, une enveloppe à nous : elle emprunte le jeton d'époque, n'est
       ni `Clone`, ni `Send`, et ne rend jamais d'`Arc`. Une lecture meurt donc avant la fermeture
       du jeton (la soumission ou la destruction du lot), donc avant la clôture de son époque.
       Le dernier compte d'un objet ne peut tomber que dans le `store(None)` du point de
       service, jamais sur un worker de frame. **Ce qui le prouve** (amendement 2, ligne 13) :
       aucune fonction publique de la frontière ne rend une `NativeRead` (le type est
       `pub(crate)`), et sa durée de vie est liée au jeton par la signature de `read` ;
       l'argument est écrit ici, au lieu d'un essai de compilation refusée, qu'un doctest ne
       peut pas écrire sur un type privé à la crate sans dépendance neuve ni surface élargie.
       Ce qui s'essaie sans dépendance : `native_read_is_neither_send_nor_clone`, une
       vérification à la compilation dans les essais de la crate (deux implantations d'un
       trait à nous qui deviennent ambiguës si le type gagne `Send` ou `Clone`) ;
     - **ce que fait un `load()` dans le cas courant**, d'après le source : un accès au stockage
       du fil, un échange `SeqCst` sur une place du fil, une lecture `SeqCst` de la case, et une
       comparaison-échange à la fin de la lecture. Tout cela porte sur une ligne de mémoire
       propre au fil, sans contention entre les cœurs. Un écrivain (`store`) parcourt la liste
       des fils pour régler leurs dettes : c'est un coût du point de service, hors image ;
   - **Coût par poignée résolue** : sous Metal et Direct3D 12, ce `load()` d'`arc-swap` ; sous
     Vulkan, une lecture atomique. Non mesuré : `bench/gpu-enregistrement` le chiffre, cas
     « résolution des poignées ». La voie à `unsafe` (une case `UnsafeCell` et un `unsafe impl
     Sync` pour la table, lue sans aucune opération atomique de plus) n'est **pas** prise : une
     voie sûre tient l'invariant. Si le banc montre un coût au-delà du bruit, elle ne pourra
     revenir que par un amendement, mesure à l'appui (DEC-086).
6. **Soumission.** Une file native n'est soumise que par le détenteur du jeton (§3.11). Depuis
   l'amendement 8 (ligne 5), le jeton est une boîte d'une place qui tient le tableau de l'appel
   natif de la file : le tenir, c'est l'avoir sorti ; rien d'autre ne le partage.
   **Tenu par** : un drapeau atomique échangé par la frontière à chaque soumission ; un appel
   sans le jeton est refusé.
7. **Appareil d'origine.** Chaque ouverture d'un appareil, réouverture comprise, reçoit un
   `DeviceId` neuf d'un compteur de 64 bits du processus, jamais réutilisé. Tout ce que la
   frontière rend porte cet identifiant : `NativeSlot` (son étiquette de 32 bits ; la frontière
   refuse d'ouvrir un appareil au-delà de 2³² ouvertures dans un processus, pour que
   l'étiquette reste unique), `NativeBatch`, `KeptBatch`, `KeptObjects`, `EpochGuard`,
   `MappedRead`, image de surface. **Chaque appel qui en reçoit un compare d'abord**
   l'identifiant à celui de l'appareil et refuse (`gpu.wrong_device`) : un lot de l'appareil A
   envoyé à la file de B, un rang de A lu dans la table de B, ou un lot gardé d'avant une perte
   présenté à l'appareil rouvert sont refusés, jamais exécutés. **Coût** : une comparaison
   d'entiers par lot soumis, par jeton, par vérification et par poignée résolue à l'encodage
   (sur le mot que la vérification de génération lit déjà). **Tenu par** : la frontière ;
   essais `wrong_device_is_refused` (deux appareils de référence), `kept_batch_after_reopen_is_refused`.

**Les entrelacements de deux fils essayés** (pour chaque règle de sûreté des §3.12 et §3.13 et
chaque invariant ci-dessus). Chaque ligne a été déroulée dans les deux ordres possibles des
opérations atomiques en jeu ; « A avant B » veut dire dans l'ordre total des opérations
séquentiellement cohérentes.

| Fil 1 contre fil 2 | Pourquoi c'est sûr | Tenu par | Essai |
|--------------------|--------------------|----------|-------|
| retrait contre encodage ordinaire | l'encodage ouvre son jeton puis lit la marque ; s'il ne l'a pas vue, il était ouvert avant que le retrait lise `E` : époque `r` ou `r − 1`, que le rendu attend | ordre des opérations (invariant 1) | `release_refused_while_batch_open` |
| retrait contre resoumission d'un lot gardé, le retrait suspendu entre chacune de ses trois étapes | hausse de `R` avant la lecture de `verify` : la marque, posée avant, est lue et la forme jetée ; hausse après : le retrait lit `E` après l'ouverture du jeton, `r ≥ e`, et le rendu attend la clôture de `e`, donc la fin GPU de la resoumission | ordre marque, `R`, `E` ; type `EpochGuard` | `resubmit_crossing_release_never_frees_early` |
| retrait contre exécution d'un tampon indirect gardé (Metal) | même raisonnement : `verify` est appelée dans le jeton du lot de l'image qui encode l'exécution, avant l'exécution | `verify(&EpochGuard)` | `kept_indirect_buffer_after_destroy_is_not_executed` |
| objet retiré longtemps avant contre vérification d'une forme gardée | la hausse de `R` précède soit la vérification courante (elle lit la marque, ou la génération si l'objet est déjà rendu et la case reprise), soit la précédente (qui l'a vu) ; la valeur de `R` d'une forme neuve est lue au début de son encodage, avant les marques | `R`, marques, générations | `kept_tape_after_destroy_is_not_resubmitted` |
| encodage lisant une case de la table contre rendu et reprise de cette case | l'encodage lit la génération, puis la marque : si le retrait est venu avant, la marque refuse ; sinon `r ≥ e` et la case ne peut pas être rendue ni reprise tant que son jeton vit ; une création publie l'objet avant la génération (« release ») | époques ; publication des cases (invariant 5) | `native_table_concurrent_create_encode_release` |
| ouverture d'un jeton contre avance de l'époque | l'ouverture relit `E` après avoir compté ; si `E` a changé, elle décompte et recommence ; un compte fugace ne fait que retarder une avance, jamais la permettre trop tôt | compteurs `C` | `epoch_advances_every_service_point_under_load` |
| clôture d'une époque contre fermeture d'un jeton | la fermeture suit l'écriture de la valeur soumise de son lot ; `service` lit le compteur à zéro **puis** relève les valeurs : le relevé contient chaque soumission de l'époque ; un jeton encore ouvert laisse le compteur non nul et l'époque ouverte | ordre des opérations ; anneau de relevés | `release_refused_while_batch_open` |
| deux appels de `service` | un drapeau atomique ne laisse passer qu'un appelant ; le second rend tout de suite | drapeau | essai unitaire de la frontière |
| anneau de relevés plein contre rendu | `service` n'avance plus : les rendus attendent, rien n'est libéré trop tôt | anneau de relevés | `snapshot_ring_full_delays_but_never_frees_early` |
| emprunt contre écrivain d'une même case | un seul mot d'état : `Written → Borrowed` et `Free → Writing` ne peuvent pas réussir tous les deux | mot d'état (invariant 2) | `readback_borrow_blocks_writer`, `readback_writer_blocks_borrow` |
| abandon d'une case contre écriture par une autre file | la case abandonnée reste `Dropped` jusqu'à ce que la file et la valeur de son ancien écrivain soient atteintes ; aucun nouvel écrivain avant | mot d'état ; compteurs natifs | `dropped_slot_waits_for_its_writer_on_another_queue` |
| emprunt contre abandon | une case `Borrowed` ne s'abandonne pas ; seule la mort de l'emprunt la libère | type `MappedRead` | `readback_borrow_blocks_writer` |
| deux soumissions sur une même file native | une seule tient le jeton de soumission ; l'autre passe par la file sans verrou | jeton (invariant 6) | `folded_queue_keeps_semantics` |
| écriture du processeur dans l'anneau d'envoi contre lecture par le GPU | le GPU ne fait que lire (vues modifiables refusées) : au pire une valeur fausse, que l'anneau empêche en ne rendant une région qu'après son compteur | invariant 2 | `upload_memory_refuses_writable_view` |
| fenêtre retirée par le système (Android) contre appel sur la surface | la surface est détruite avant que la main revienne au système ; un appel sur une poignée indisponible est refusé | possession ; `presentation.md` | `surface_owns_its_window` et l'essai de `presentation.md` |
| perte de l'appareil contre rendu | les valeurs soumises ne sont plus atteintes : `K` n'avance plus, aucun objet n'est libéré, ce qui est sûr ; la mémoire revient à la destruction de l'appareil **si l'API permet de détruire sans attendre le GPU** (non vérifié, voir plus bas), sinon à la fin du processus | `K` | `device_lost_reopens_modules` |
| vue contre sa ressource (et case de table contre sa vue) | la ressource retirée n'est pas rendue tant qu'une vue la nomme (compteur de dépendants) ; la vue rendue l'est en deux temps : nul écrit par la frontière, puis attente du GPU, puis destruction | dépendants ; rendu en deux temps (§3.12 points 5 et 6) | `view_keeps_its_resource`, `null_descriptor_before_destroy` |
| tas contre ressource placée, et contre une correspondance éparse | le tas n'est pas rendu tant qu'une ressource y est placée ou qu'une page y correspond | dépendants | `heap_kept_while_resource_placed` |
| structure de haut niveau contre structure de bas niveau | la case de la structure de bas niveau devient la structure vide ; sa destruction attend le GPU et la reconstruction de chaque structure de haut niveau vivante | table des structures, numéro de construction (§3.18) | `blas_kept_until_tlas_rebuilt` |
| liste de pipelines du niveau 2, ou tampon indirect, contre un pipeline retiré | la liste et le tampon retiennent leurs pipelines ; eux-mêmes sont nommés par les lots, donc protégés par les époques | dépendants ; époques | `pipeline_kept_while_listed` |
| lot de chargement ou de fond en vol sur une autre file contre remise à zéro d'une réserve d'image | le lot de fond est dans une `BackgroundPool` à lui ; aucune réserve d'image ne le porte | type de la réserve (`open_batch`) | `background_batch_survives_frame_pool_reset` |
| lot encore en vol, ou jeté, contre reprise de sa réserve par le worker | la remise à zéro exige un compte de lots vivants nul et les valeurs soumises atteintes ; sinon le worker prend une réserve de secours, sans attendre | compte de la réserve | `busy_pool_is_never_reset` |
| réservation des réserves au début de l'image contre ouverture du lot par le worker | la réservation ne fait que lire le compte et les valeurs ; seul le worker ouvre des lots dans sa réserve d'image, et une valeur atteinte ne recule pas : une réserve vue libre l'est encore à l'ouverture ; une réserve de secours ou empruntée est donnée au worker pour cette image seule, dans un tableau réservé à l'ouverture ; l'image sautée l'est avant tout enregistrement, aucun lot partiel | compte de la réserve ; valeurs atteintes ; refus de `reserve_frame_pools` | `empty_spare_reservoir_skips_one_image_and_grows` |
| forme gardée contre remise à zéro de sa réserve | une forme gardée naît dans une `KeptPool`, qui compte la forme comme un lot vivant tant qu'elle existe | type (`encode_kept`) ; compte | `kept_batch_survives_worker_pool_resets` |
| artefact de shader non scellé contre création d'un pipeline | refusé avant tout appel natif ; aucune clé privée dans le processus du jeu | signature (§3.14) | `unsealed_artifact_is_refused` |
| deux retraits du même objet | le second porte une génération périmée ou trouve la marque : refusé, rien n'est marqué | génération dans `NativeSlot` ; marque | `double_retire_is_refused` |
| deux appareils vivants | tout lot, rang, jeton ou emprunt d'un appareil est refusé par l'autre | `DeviceId` (invariant 7) | `wrong_device_is_refused` |
| réouverture après une perte contre un lot gardé d'avant | l'appareil rouvert a un `DeviceId` neuf ; le lot gardé, son jeton et ses rangs portent l'ancien : refusés à la resoumission, sans dépendre de ce que l'arrêt du module ait jeté le lot | `DeviceId` | `kept_batch_after_reopen_is_refused` |
| perte de l'appareil contre resoumission, encodage ou soumission | toute soumission est refusée dès que la perte est lue ; le lot est jeté et son jeton refermé | jeton de soumission ; `EpochGuard` | `device_lost_reopens_modules` |
| perte de l'appareil contre emprunt | une case dont la valeur n'est pas atteinte n'est jamais empruntée (`try_take` rend `Lost`) ; l'anneau de marqueurs n'est lu que par copie volatile | mot d'état ; copie volatile | `provoked_fault_names_the_pass` |
| perte de l'appareil contre abandon | une case `Dropped` dont la valeur ne sera jamais atteinte reste `Dropped` jusqu'à la destruction de l'appareil : perdue, pas relue | mot d'état | `device_lost_reopens_modules` |

**Ce qui n'est pas fermé, dit tel quel** (voir aussi la table par classes ci-dessous, ses lignes
« non fermé ») : (1) **Détruire les objets d'un appareil perdu.** Ce
design rend tout à la destruction de l'appareil, sans attendre des valeurs qui ne viendront
plus. Que chaque API permette de détruire les objets et l'appareil sans attendre le GPU après
une perte n'a **pas été vérifié** dans sa documentation. Le lot du diagnostic de chaque
réalisation (`metal-L4`, `vulkan-L4`, `d3d12-L4`) le lit avant d'écrire la réouverture ; à
défaut, il garde les objets jusqu'à la fin du processus. (2) **Un shader qui écrit à une adresse
qu'il fabrique** : écriture sauvage du GPU, hors de toute règle de langage (ci-dessous).

**Toute manière dont un appelant en Rust sûr pourrait provoquer un appel natif invalide, et ce
qui la refuse.** Une ligne par classe, pour les trois API. La règle du projet : aucune fonction
sûre d'une crate-frontière ne permet un comportement indéfini. « Toujours actif » veut dire
dans un jeu livré compris. Les coûts sont comptés en opérations, sur le chemin d'une image ;
rien n'est mesuré.

| Classe | Ce qui refuse | Toujours actif ? | Coût sur le chemin d'une image | Essais |
|--------|---------------|:----------------:|--------------------------------|--------|
| **La création des objets** (adaptateur, appareil, tas, ressources, vues, échantillonneurs, pipelines, structures, correspondances éparses, surfaces) | chaque description est comparée, avant l'appel natif, aux limites et capacités lues sur l'appareil (tailles, alignements, formats et usages admis, paliers, genre de tas, nombre de couches et de mips) ; vivant et de cet appareil pour tout objet nommé ; case libre ; artefact scellé, et capacités qu'il exige comparées à celles activées à l'ouverture (§3.14) | oui | **hors de l'image** : quelques comparaisons par création ; une vérification de signature par paquet de shaders une empreinte BLAKE3 et une comparaison d'ensembles de bits par artefact, sur des octets déjà lus | `invalid_descriptions_are_refused` (descriptions tirées au hasard), `unsealed_artifact_is_refused`, `artifact_needing_unsupported_capability_is_refused` |
| **Durée de vie** d'un objet nommé par un lot | les époques (§3.12 point 3) : rendu refusé tant que `K < r` ; encodage qui refuse un objet en retrait ; vérification de toute forme gardée dans un jeton | oui | par lot : une ouverture (un ajout, deux lectures atomiques) et une fermeture (un retrait) ; par poignée résolue : une lecture de génération et une de marque, deux comparaisons ; par réexécution gardée : une lecture de `R`, plus deux lectures par objet si `R` a bougé | `release_refused_while_batch_open`, `resubmit_crossing_release_never_frees_early`, `kept_indirect_buffer_after_destroy_is_not_executed` |
| **Un objet nommé par un autre objet** | compteur de dépendants de chaque case (liste complète au §3.12 point 5) ; rendu en deux temps des objets qui ont une case (nul écrit par la frontière, puis attente du GPU) ; table des structures de bas niveau et règle de reconstruction (§3.18) | oui | rien par image pour les dépendants (créations et rendus seulement) ; structures d'accélération : par instance, trois accès mémoire sur le GPU à chaque construction | `view_keeps_its_resource`, `heap_kept_while_resource_placed`, `null_descriptor_before_destroy`, `blas_kept_until_tlas_rebuilt`, `pipeline_kept_while_listed` |
| **Appareil d'origine** d'un objet, d'un lot, d'un rang, d'un jeton | `DeviceId` dans chaque valeur rendue par la frontière, comparé à chaque appel qui la reçoit (invariant 7) | oui | une comparaison d'entiers par lot, par jeton, par vérification et par poignée résolue | `wrong_device_is_refused`, `kept_batch_after_reopen_is_refused` |
| **Le fil** : objets natifs qui ne supportent pas deux fils à la fois | command buffer et encodeurs en cours (Metal), réserve de command buffers et ses command buffers (Vulkan : « synchronisés de l'extérieur »), allocateur et liste de commandes (Direct3D 12) : portés par `NativeBatch` et les réservoirs par worker, qui sont `Send` mais **pas `Sync`** et possédés par un seul worker (`WorkerLocal`). File native (Vulkan : « l'accès de l'hôte à la file doit être synchronisé de l'extérieur », fiche `vkQueueSubmit`, lue le 2026-11-27) : jeton de soumission (invariant 6). Ensemble de résidence (Metal : « ses méthodes ne sont pas sûres entre fils », A13) : changé seulement dans `service`, à appelant unique. Surface, acquisition et présentation : `GpuSurface` n'est pas `Sync`, ses méthodes prennent `&mut self`. Un fil imposé par le système (couche d'affichage, chaîne d'échange liée au fil de la fenêtre) : **non vérifié** pour les trois API ; `presentation.md` choisit le fil, et le lot de chaque réalisation le vérifie | oui (types ; jeton) | rien pour les types ; un échange atomique par soumission (jeton) | essais de compilation `batch_is_not_sync`, `surface_is_not_sync` ; `concurrent_submit_uses_token` |
| **L'ordre des appels** d'une machine à états | finir une passe avant d'en ouvrir une : `PassRecorder` consommé par `finish` (type) ; ouvrir et fermer les encodeurs, suspendre et reprendre : seulement par l'encodage, d'après le format de la bande, jamais par l'appelant ; les codes interdits dans une passe de rendu (copies, effacements hors passe, lancements de calcul, M6) sont refusés à l'enregistrement (une comparaison par commande, sur son code d'opération) ; une passe suspendue et sa reprise partent dans le même envoi (une comparaison par lot suspendu, à la soumission) ; soumettre deux fois le même lot : `submit` déplace chaque lot hors de la liste (possession) ; resoumettre une forme gardée encore en vol : refusé si la copie n'a pas fini sa soumission précédente (Vulkan : un command buffer sans usage simultané ne doit pas être resoumis en attente, fiche `vkQueueSubmit` ; Direct3D 12 : règle non vérifiée, même refus par prudence), une copie par image en vol ; présenter deux fois ou une image d'une surface recréée : l'image acquise est consommée par `present` et porte la génération de sa surface ; tout appel après une perte : refusé (dernière ligne) | oui | une comparaison par resoumission gardée (valeur atteinte) ; une par présentation (génération de la surface) | essais de compilation `submitted_batch_cannot_be_reused` ; `kept_resubmit_refused_while_pending`, `surface_image_from_old_surface_refused` |
| **Les bornes** : décalage ou taille hors d'un tampon, d'une tranche de texture, d'une table, d'un tampon indirect | invariant 3 : chaque plage d'une commande est comparée à la taille connue (somme vérifiée contre le débordement) ; un indice de table à sa taille ; un lot indirect : `max_count × stride + offset` au tampon d'arguments, et le tampon de compte à sa taille ; le compte écrit par le GPU est borné par `max_count` par l'API (Direct3D 12, Vulkan : M3, K3) et par notre noyau d'encodage sous Metal ; une plage de Metal 3 à 16 384 commandes ; mips et couches d'une sous-ressource ; nombre de groupes d'un lancement ou d'un dessin de mesh aux limites lues de l'appareil et du pipeline ; données poussées au bloc déclaré ; une copie dans une même ressource : source et destination disjointes | oui | par plage : une addition contrôlée et une comparaison ; par indice : une comparaison ; par lot indirect : deux multiplications contrôlées et deux comparaisons ; par lancement ou dessin de mesh : trois comparaisons ; par copie dans une même ressource : une comparaison d'intervalles | `out_of_bounds_ranges_are_refused` (plages tirées au hasard) |
| **Une valeur fournie par l'appelant que l'API contraint** (valeur signalée et valeur attendue d'un compteur de file, taille et alignement d'un tas ou d'un placement, taille des données poussées, nombre maximal et pas d'un lot indirect, alignements d'une copie : P7, P10, P19, P45, P48, P53, P73, P74 de l'audit) | la règle : une valeur que l'API contraint **ne vient pas de l'appelant** quand la frontière peut la tenir elle-même (le signal d'une soumission est rendu par `submit`, §3.9) ; sinon elle est comparée à la contrainte lue sur l'appareil ou à la constante imposée par l'API (table des constantes) avant l'appel natif. La liste complète de ces valeurs sort de l'audit par fonction ci-dessous, colonne « d'où vient la valeur » | oui | signal : rien (la frontière l'incrémente) ; par attente : deux comparaisons ; par autre valeur contrainte : une comparaison | `timeline_values_come_from_the_boundary`, `wait_on_unsubmitted_value_is_refused`, `constrained_values_are_checked` |
| **La sorte** : descripteur, format, usage ou état qui ne correspond pas à l'appel | usage : chaque ressource porte ses usages de création, comparés à chaque usage dans une commande (cible, copie, stockage, indirect) ; format : une copie compare les classes de formats (Metal : le même format et le même nombre d'échantillons, A12) ; pipeline contre passe : l'empreinte des formats d'attachement du pipeline comparée à celle de la passe à chaque pose de pipeline ; descripteur : seule la frontière écrit les tables, à partir du genre connu de la vue ; coupure `Alias` : les deux ressources ont leur placement dans le même tas et des plages qui se recouvrent (deux lectures de placement et une comparaison d'intervalles par coupure) ; **dispositions d'image** (Vulkan, Direct3D 12) : la chaîne vérifiée à la soumission (§3.9), y compris le changement de file par `Handoff` | oui | par usage dans une commande : un « et » de bits et une comparaison (sur l'enregistrement déjà lu) ; par copie : une lecture de table et une comparaison ; par pose de pipeline : une comparaison de 64 bits ; par coupure `Layout` ou `Handoff` : une lecture, une comparaison, une écriture par sous-ressource, en série | `usage_mismatch_is_refused`, `copy_format_mismatch_is_refused`, `pipeline_pass_mismatch_is_refused`, `wrong_layout_is_refused_in_production` |
| ... dont **une image employée sur une autre file sans `Handoff`** (Vulkan en mode exclusif) | **fermé comme valeur fausse, pas comme faute** : la spécification de Vulkan permet de prendre une ressource exclusive par une autre famille de files sans transfert, et rend alors son contenu « poison », des valeurs sans motif défini produites par des opérations « qui n'entraînent pas immédiatement un comportement indéfini » (chapitres des ressources, de la synchronisation et « Fundamentals », lus le 2026-11-27). Ce sont des valeurs fausses dans la mémoire de la carte, de la classe « ce que fait la carte » ; le processeur les lit, s'il les lit, comme des octets par une case de lecture. Le vérificateur strict le signale en développement | oui (aucun appel invalide) | rien | `verifier_refuses_missing_cut_on_every_backend` (développement) |
| ... dont **une barrière d'étages ou d'accès manquante** (coupure `Stages` oubliée ou fausse) | **fermé en production pour tout accès déclaré** par le contrôle des accès déclarés (DEC-241, §3.9), **sauf l'alias sans coupure `Alias`** (deux ressources sur la même mémoire), non tenu et dit (P168) ; un accès non déclaré (par indice, dans un shader) reste dans la classe « ce que fait la carte », limite connue du mainteneur. Ce qui avait décidé la question : sous Vulkan, une dépendance manquante entre deux accès dont l'un écrit « produit une course » (chapitre de la synchronisation), le modèle de mémoire dit « les applications doivent s'assurer qu'aucune course ne se produise » (annexe du modèle de mémoire), et la spécification dit que « le comportement du cœur face à une application qui emploie l'API de façon incorrecte est indéfini, et peut aller jusqu'à l'arrêt du programme » (« Fundamentals », lus le 2026-11-27) ; sous Direct3D 12 (barrières anciennes), « l'application doit s'assurer que les états avant et après de deux barrières qui se suivent concordent », sans dire la conséquence (*Using Resource Barriers…*, lu le 2026-11-27), et la règle équivalente des barrières renforcées n'a pas été relue aujourd'hui (M1, sa fin non lue) ; Metal 4 range les dangers parmi ce que l'application prend en charge (A3). Une coupure manquante ou fausse, écrite par du code sûr (`PassRecorder::cuts` est public), peut donc mener l'API hors de ses règles. Le vérificateur strict le voit en développement, et le contrôle des accès déclarés le refuse en production | oui (pour les accès déclarés ; éteint seulement par l'exception `gpu.validate.declared_accesses`) | par ressource déclarée et par passe : une lecture, au plus quatre comparaisons de masques, une écriture ; par ressource nommée : un test de bit (non mesuré, `bench/gpu-soumission`) | `verifier_refuses_missing_cut_on_every_backend`, `missing_cut_is_refused_in_production`, `cross_queue_access_without_wait_is_refused` |
| **La mémoire vue par le processeur** | invariant 2 : vues modifiables d'envoi et de lecture refusées, pipeline qui écrirait par une liaison d'envoi refusé ; mot d'état de chaque case de lecture ; emprunt typé ; anneau de marqueurs recopié par lectures volatiles | oui | par emprunt et par commande qui écrit une case : une comparaison et échange ; rien par écriture dans l'anneau d'envoi (tranche déjà donnée) | `readback_borrow_blocks_writer`, `readback_writer_blocks_borrow`, `dropped_slot_waits_for_its_writer_on_another_queue`, `upload_memory_refuses_writable_view` |
| **Ce que la carte fait d'elle-même par un shader** : lecture ou écriture hors d'une vue, indice de table périmé, genre de descripteur que le shader n'attend pas, adresse fabriquée | la frontière ne voit pas ce que fait un shader. Ce qui le limite : aucune vue modifiable ni adresse d'une mémoire que le processeur lit ou écrit n'est donnée à un shader ; un indice périmé lit la vue vivante ou une case nulle ; les accès robustes là où l'API les offre ; la validation des shaders sur le GPU en essai (étage 2). Ce que la frontière tient : aucune référence du processeur ne vise une mémoire qu'un shader a le droit d'écrire. Ce qu'elle ne tient pas, dit franchement : sous Vulkan, un accès hors bornes sans les fonctions de robustesse, ou la lecture d'une case pendant qu'elle est mise à jour, sort des règles d'emploi, et le comportement du pilote n'y est plus défini (« Fundamentals ») ; ces accès viennent de données (indices, adresses) que du code sûr peut écrire. L'indice de pipeline du niveau 2 est borné par le noyau commun qui l'écrit (§3.15), mais un autre shader pourrait le récrire après lui (P144). C'est la limite connue du mainteneur à la validation (DEC-241) : le contrôle des accès déclarés ne la voit pas. Le reste est une **écriture sauvage d'un périphérique** (une adresse fabriquée), comme une erreur d'accès direct d'un matériel, hors de toute règle de langage. **Non fermé et dit** : une écriture sauvage qui tomberait sur une région d'envoi que le processeur écrit en même temps ; ce qui la fermerait (écrire par copie, sans tranche `&mut` sur la mémoire visible) coûterait une copie par envoi, dont le coût n'est **pas mesuré** ; elle n'est pas prise, pour la performance (DEC-080), et c'est déclaré ici | — | — | validation des shaders en essai |
| **Les octets que la frontière relit du disque** (le cache du pilote sur la machine du joueur) | la frontière seule écrit et relit le fichier, qu'elle nomme ; elle n'y écrit que ce que l'API vient de rendre ; en-tête à elle (identité de la carte et du pilote, taille, empreinte BLAKE3) ; tronqué, faux ou d'une autre identité : cache vide (§3.14). **Ce qui n'est pas tenu, et dit** : un fichier modifié exprès avec son empreinte refaite, par un programme ou par du code du jeu qui écrirait ce dossier par le système de fichiers ; aucune clé ne le ferme, puisque le cache naît sur la machine du joueur ; c'est la confiance faite au binaire du jeu et aux caches des pilotes sur le même disque. Décidé par le mainteneur : relu, limite déclarée (DEC-241, question 9) | oui | hors de l'image : une empreinte par fichier relu, au lancement | `pipeline_cache_rejects_truncated_or_foreign_file`, `pipeline_cache_written_only_from_api_bytes` |
| **La perte de l'appareil au milieu de chacune** | la frontière passe dans un état final à la première perte lue (un drapeau atomique) : toute soumission, tout encodage neuf, toute resoumission gardée et tout nouvel emprunt sont refusés ; un lot ouvert est jeté et son jeton refermé ; aucun objet n'est rendu (`K` n'avance plus) ; l'anneau de marqueurs est recopié par lectures volatiles. **Non vérifié**, pour les trois API : que la mémoire déjà projetée pour le processeur (cases de lecture empruntées, anneau d'envoi, anneau de marqueurs) reste lisible et inscriptible après une perte, et que l'on puisse détruire les objets sans attendre le GPU. Ce qui les fermera : le lot du diagnostic de chaque réalisation (`metal-L4`, `vulkan-L4`, `d3d12-L4`) lit ces deux points dans la documentation ; d'ici là, la frontière refuse tout nouvel emprunt et toute nouvelle tranche d'envoi après la perte, et garde objets et mémoire jusqu'à la destruction de l'appareil ou la fin du processus | oui | une lecture du drapeau par lot, par soumission et par emprunt | `device_lost_reopens_modules`, `device_lost_refuses_new_borrows`, `kept_batch_after_reopen_is_refused` |

La barrière d'étages manquante est **fermée en production pour les accès déclarés** (DEC-241,
contrôle des accès déclarés, §3.9), sauf l'alias sans coupure `Alias`, non tenu et dit (P168).
Reste ouverte, et connue du mainteneur à la validation, la
classe « ce que fait la carte » : accès non déclaré par indice, accès hors bornes sans
robustesse, case lue pendant sa mise à jour, indice du niveau 2 qu'un autre shader récrirait
après notre noyau. Deux limites
restent déclarées, et une troisième est posée au mainteneur : le cache du pilote relu, qu'un fichier
forgé exprès pourrait tromper (limite déclarée, DEC-241) ; la mémoire projetée après une perte (non vérifiée), et l'écriture sauvage d'un
shader dans une zone d'envoi (sa fermeture, une copie par envoi, n'est pas mesurée). Rien de cela
n'est couvert, et le design ne le prétend pas.

**Ce qu'aucune frontière ne peut garantir, dit honnêtement** : un shader qui lit hors d'une
table ou d'un tampon, ou qui garde un indice de table après la destruction de sa ressource,
fait une faute **du GPU**, hors du modèle de mémoire de Rust ; ce n'est pas une faute de
mémoire du processeur : aucun shader ne reçoit de vue modifiable d'une mémoire que le
processeur lit ou écrit, ses adresses ne sont données qu'à des liaisons en lecture vérifiées
par la réflexion (invariant 2 : la frontière refuse le reste), le processeur ne lit que des
cases écrites par des copies, et un indice périmé lit une case nulle une fois la ressource
rendue (§3.7). Le seul cas qui échappe est un shader qui **fabrique** une adresse et y écrit :
une écriture sauvage du GPU, comme un périphérique fautif, qu'aucune règle de langage ne peut
couvrir. Ces fautes se préviennent par la validation des shaders en essai (étage 2), se limite par les accès robustes là où l'API les offre (Vulkan, Direct3D
12), et se diagnostique par l'étage 3 (§3.21).

**Règles de la frontière** (`07-conventions-rust.md`) : une opération par bloc `unsafe`, un
commentaire `// SAFETY:` qui dit l'invariant ; une table de lints propre, identique à celle du
workspace sauf `unsafe_code` ; essais sous les sanitiseurs de la plateforme quand l'outil le
permet (Miri ne passe pas les appels étrangers), plus des essais de concurrence de la table
et des époques, à fils réels et sur de nombreux tours (essai `native_table_concurrent_create_encode_release`) ; aucune logique du moteur. Les réalisations
`t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12` restent **en Rust sûr**.

**Les bibliothèques tierces qui contiennent de l'`unsafe`** : `objc2` et ses crates (l'équipe
qui maintient les liaisons d'Apple pour Rust, générées depuis les en-têtes, avec la sûreté
annotée méthode par méthode) ; `ash` et ses dérivées (générées depuis le registre de Khronos) ;
`tracel-ash`, la dérivée d'`ash` choisie par DEC-241 (même génération) ; `windows` (Microsoft,
générée depuis les métadonnées de Windows) ; `block2` (les blocs d'Objective-C, de l'équipe
d'`objc2`) ; `libloading` (chargement de
la bibliothèque Vulkan). Leur confiance tient à leur génération depuis la source officielle de
l'API et à leur usage large.


### Les `unsafe` de structure (amendement 1, lignes 25 à 27)

L'audit des appels natifs ne couvre pas tout l'`unsafe` d'une crate-frontière. Il en reste deux
sortes, que l'auteur de `metal-pont-L1` a relevées : **ranger les objets natifs dans une table lue
par plusieurs fils**, et **les marques `Send` et `Sync`** de types que leurs liaisons ne marquent
pas. Chacune a été cherchée sans `unsafe` d'abord (DEC-083).

**La table : la recherche, le 2026-11-27** (fiches docs.rs et crates.io ; requêtes sans nom de
projet).

| Piste | Ce qu'elle garantit | Ce qu'une lecture coûte | Pourquoi elle est retenue ou écartée |
|-------|---------------------|-------------------------|--------------------------------------|
| `arc-swap` 1.9.5 (MIT OR Apache-2.0), https://docs.rs/arc-swap/latest/arc_swap/ et sa page des performances | une case qui tient un `Arc`, remplaçable sans verrou ; lectures « toujours sans verrou, le plus souvent sans attente » | dans le cas courant, un emprunt sans toucher au compteur de références partagé ; au-delà d'un nombre d'emprunts simultanés par fil, une copie de l'`Arc` (le compteur) | **retenue** pour Metal et Direct3D 12 : ranger, lire, retirer, reprendre la case, tout par une API sûre ; la génération et l'époque restent les nôtres |
| `sharded-slab` 0.1.7 (MIT), https://docs.rs/sharded-slab/latest/sharded_slab/ | une table concurrente à générations dans les clés | une entrée tenue pendant la lecture (le mécanisme n'est pas décrit sur la page lue) | écartée : elle refait ce que nos générations et nos époques font déjà ; le coût d'une lecture et la règle de retrait ne sont pas établis par la page lue |
| `boxcar` (fiche non ouverte aujourd'hui : ce qui suit est sa description courante, non vérifiée) | un vecteur concurrent où l'on ajoute | une lecture | écartée : on n'y retire rien ; une case ne serait jamais reprise |
| `crossbeam-epoch` (MIT OR Apache-2.0), https://docs.rs/crossbeam-epoch/latest/crossbeam_epoch/struct.Shared.html | des pointeurs atomiques à récupération par époques | une entrée dans l'époque, puis la lecture | écartée : lire l'objet (`Shared::deref`, `Shared::as_ref`) est `unsafe fn` (fiche lue) ; l'`unsafe` resterait chez nous |
| `once_cell` et `std::sync::OnceLock` (documentation de la bibliothèque standard : vider la case demande `&mut`) | une case écrite une fois | une lecture « acquire » | écartée : une case ne se vide qu'avec un accès exclusif ; on ne peut pas la reprendre sous des lecteurs |
| `papaya`, table de hachage concurrente (fiche non ouverte aujourd'hui : licence et coût non vérifiés) | lectures sans verrou, avec garde | un hachage et une garde par lecture | écartée : plus coûteuse qu'une case d'un tableau, pour rien de plus |
| `std::sync::RwLock`, `Mutex` | sûrs | un verrou | écartés : aucun verrou sur le chemin d'une image (règle du projet) |

Pour Vulkan, rien n'est à chercher : une poignée est une valeur, rangée dans un `AtomicU64`.

**Les marques `Send` et `Sync` : ce que disent les sources.**
- **Le guide de programmation de Metal** (archive d'Apple, « Command Organization and Execution
  Model », lu le 2026-11-27) :
  - « en général, les files de commandes sont sûres entre fils » ;
  - « un seul fil du processeur peut accéder à un command buffer à la fois » ;
  - « un seul encodeur peut être actif » sur un command buffer, sauf l'encodeur parallèle.
- **Les ensembles de résidence** : « leurs méthodes ne sont pas sûres entre fils » (A13).
- **Les ressources, les tas, les allocateurs de commandes de Metal 4, la couche d'affichage** :
  aucune page lue ne dit leur règle. C'est **non vérifié**, et chaque ligne ci-dessous dit son
  lot.
- **Relu le 2026-11-27 (amendement 2, ligne 17)**, fiches d'Apple : `MTLResource`, `MTLBuffer`,
  `MTLHeap`, `MTL4CommandAllocator` et `MTL4ArgumentTable` ne disent rien des fils, et aucun
  n'est déclaré `Sendable` dans l'interface Swift d'Apple ; `MTLCommandQueue`,
  `MTL4CommandQueue` et `MTLFence` le sont, et `CAMetalLayer` aussi ; `NSView` et `UIView` sont
  déclarés `@MainActor` (le fil principal), `CAMetalLayer` ne l'est pas ; `CAMetalDrawable` ne
  dit rien. Une recherche (forums des développeurs d'Apple compris) ne trouve aucune table des
  règles de fils par classe. L'allocateur de Metal 4 ne se remet à zéro que quand ses command
  buffers sont finis (fiche `reset()`), et Metal 4 permet d'encoder chaque command buffer sur
  son propre fil et de valider depuis n'importe quel fil (*Understanding the Metal 4 core
  API*). Ce qui reste non vérifié est dit ligne par ligne (P171, P174, P177, P179).
- **`block2` 0.6.2** : « les blocs sûrs entre fils ne sont pas encore représentables », et
  `RcBlock` n'est ni `Send` ni `Sync` (docs.rs, lu).
- **Les types que `objc2-metal` 0.3.2 marque déjà**, d'après le relevé de l'auteur de
  `metal-pont-L1` : l'appareil, les files, les événements partagés et l'écouteur. À revérifier
  dans la fiche de chaque type par ce lot.

**Les marques posées, une ligne d'audit chacune** (P171 à P179). Chaque `unsafe impl` est sur un
type enveloppe à nous, le plus petit possible, avec son `// SAFETY:`. Essais : ceux de la table
(`native_table_concurrent_create_encode_release`) sous le sanitiseur de fils de la plateforme
quand l'outil le permet, et un modèle d'entrelacements (`loom`, ou l'équivalent que le lot
choisit) des époques et des cases.

| Type enveloppé | Marque | Ce qui tient la règle dans notre code |
|----------------|--------|---------------------------------------|
| ressources et objets de création rangés dans la table (tampons, textures, échantillonneurs, pipelines, états de profondeur et de gabarit, fences de Metal 3, structures d'accélération, tampons de commandes indirectes, bibliothèques ; pour `metal-pont-L2` : tas de compteurs, compilateur de Metal 4, archives), **et les tampons et textures que la frontière tient hors de la table** sous la même enveloppe (le tampon de la table de liaison, l'anneau des cases de lecture, la texture neutre, les vues de texture, et, depuis l'amendement 7, le tampon que tient un anneau d'envoi) : par lot, la liste de P171 | `Send` et `Sync` (P171) | depuis les workers, rien que des messages qui ne changent pas l'objet (le passer en argument, lire son adresse ou sa longueur). **Un message qui le change part seulement quand l'objet n'est pas partagé**, et le type le prouve : avant sa publication, par `Arc::get_mut` sur l'`Arc` neuf (l'étiquette se pose dans la description de création) ; après son retrait, par `Arc::try_unwrap`. Après la publication, un tel message est refusé par son nom (`gpu.object_shared`) tant que la règle d'Apple n'est pas lue |
| tas (`HeapCreator`) | `Send` seul (P172) | **un seul fil à la fois, par passage de main**. Le tas n'est pas dans la table : aucun worker ne le nomme en encodant, puisque la résidence se pose par ensemble (plancher d'Apple, DEC-241). Créé sur un worker de service, il passe au point de service, qui l'ajoute à l'ensemble de résidence ; il passe ensuite à son seul `HeapCreator`, qui y crée les ressources placées (`&mut`) ; il revient au point de service pour son retrait. Chaque passage est un déplacement (`Send`) : deux fils ne le tiennent jamais en même temps |
| lot natif (command buffer de Metal 4 et de Metal 3, ses encodeurs, ses descripteurs de passe et d'attache, et le command buffer d'attente de Metal 3) | `Send` seul (P173) | possession : un lot appartient à un worker, puis passe à `SubmitTask` (règle du guide : un fil à la fois) |
| allocateur de commandes de Metal 4 | `Send` seul (P174) | `WorkerLocal` et réservoirs : un fil à la fois, par possession |
| ensemble de résidence | `Send` seul (P175) | changé seulement par `service`, à appelant unique (A13 : non sûr entre fils) |
| bloc de notification (`RcBlock`) | `Send` seul (P176) | **le fil de veille le possède seul** : il le reçoit à l'ouverture, arme lui-même les notifications (`SubmitTask` lui passe les valeurs par `arm_wake`, §3.11), et le détruit après l'arrêt de l'écouteur et la dernière notification. Rien ne le partage par référence entre fils, donc `Sync` n'est pas demandé ; la fermeture est bornée `Send + Sync + 'static` à sa construction, parce que Metal l'appelle sur la file de distribution de l'écouteur |
| couche d'affichage et images de la couche | `Send` seul (P177) | la surface n'est pas `Sync` ; les appels de la couche sur le fil principal par le marqueur (P154), le reste sur le fil de présentation ; la couche est déclarée `Sendable` par Apple (lu), l'image à présenter n'a pas de règle écrite |
| tables d'arguments de Metal 4 | `Send` seul (P179) | une table par genre d'encodeur et par worker, dans `WorkerLocal` : un fil à la fois, par possession ; règle d'Apple non écrite dans la fiche (lue) ; lot `metal-pont-L2`, qui crée les tables |
| Direct3D 12 : interfaces de `windows` que la crate ne marquerait pas | selon la même règle : ressources et pipelines `Send` et `Sync` ; listes et allocateurs `Send` seul (P178) | même discipline ; les marques de `windows` : non vérifiées, lot `d3d12-pont-L1` |

**La voie sans aucune marque, écartée par écrit** : garder tout objet Metal sur un seul fil, et
lui envoyer l'encodage par messages. L'encodage sur tous les cœurs (§3.10) disparaîtrait : une
image se traduirait en série, sur un fil, ce qui est le défaut que ce design corrige (RHI-F3). Et
il resterait de toute façon une marque `Send` pour passer les lots à la soumission.

**Le contrôle du lien d'affichage, sans marque** (amendement 3, ligne 1 ; §3.20 demande 2).
`presentation.md` demande un contrôle `Send + Sync` qui tient le lien pendant que la surface est
sur un autre fil. Une marque posée par nous n'est pas prise : **la recherche, le 2026-11-28**
(fiches d'Apple et de docs.rs ; requêtes sans nom de projet) :

| Piste | Ce qu'elle garantit | Pourquoi elle est retenue ou écartée |
|-------|---------------------|--------------------------------------|
| le contrôle tient le lien (`Retained<CAMetalDisplayLink>`) et porte `unsafe impl Send` et `Sync` | le lien sur tout fil | écartée : `objc2-quartz-core` 0.3.2 marque `CAMetalDisplayLink` ni `Send` ni `Sync` (https://docs.rs/objc2-quartz-core/latest/objc2_quartz_core/struct.CAMetalDisplayLink.html, lue), et Apple ne déclare la classe ni `Sendable` ni `@MainActor` (fiche `CAMetalDisplayLink`, lue) : la marque ne reposerait sur aucune règle écrite |
| `MainThreadBound<T>` de `dispatch2` 0.3.1 (Zlib OR Apache-2.0 OR MIT), https://docs.rs/dispatch2/latest/dispatch2/struct.MainThreadBound.html | une enveloppe `Send + Sync` dont la valeur ne s'atteint qu'avec un `MainThreadMarker` ; l'`unsafe` est dans la bibliothèque | écartée : à sa destruction, « la valeur est envoyée à la boucle du fil principal et détruite là », ce qui « peut mener à des blocages si la boucle principale ne tourne pas » (fiche lue) : une destruction pourrait bloquer le fil qui la fait ; et une dépendance de plus (absente du `Cargo.lock` de la branche du lot, lu) |
| le contrôle n'existe que sur le fil principal et tient le lien, sans marque | le lien sur le fil principal | écartée : le lien finirait avec le contrôle, pas avec la surface, que le contrôle ne voit pas ; la surface ne pourrait pas le finir |
| **le contrôle tient le rang et la génération d'une entrée d'une table du fil principal** (`thread_local!` de la bibliothèque standard, https://doc.rust-lang.org/std/thread/struct.LocalKey.html, lue : la valeur d'un fil « ne peut pas survivre au fil courant ni sortir de la fermeture » ; `with_borrow_mut` depuis Rust 1.73) | `Send` et `Sync` par ses deux entiers ; le lien n'est atteint que sur le fil principal, après `MainThreadMarker::new()` | **retenue** : aucun `unsafe`, aucune dépendance ; la surface et le contrôle nomment la même entrée, et la destruction de la surface la finit |

Le délégué du lien est une classe à nous, réservée au fil principal : il n'a besoin d'aucune
marque `Send` ou `Sync`, puisqu'il ne quitte jamais ce fil. La vue fille d'AppKit est tenue par la
même table, sans marque (§3.20 demande 1, « qui tient la vue fille »).

**Le délégué du lien d'affichage : la recherche d'une voie sans `unsafe`, le 2026-11-28**
(amendement 3, ligne 6 ; fiches d'Apple et de docs.rs, `Cargo.lock` de la branche du lot ;
requêtes sans nom de projet). Déclarer une classe Objective-C en Rust par `define_class!`
d'`objc2` 0.6.5 demande des marqueurs `unsafe` (« utiliser cette macro demande d'écrire beaucoup
de marqueurs `unsafe` », https://docs.rs/objc2/0.6.5/objc2/macro.define_class.html, lue). Les
pistes pour être rappelé à chaque image sans en déclarer une :

| Piste | Ce qu'elle offre | Verdict et raison |
|-------|------------------|-------------------|
| un rappel par bloc offert par `CAMetalDisplayLink` | — | **n'existe pas** : la classe ne livre que par son délégué, `metalDisplayLink(_:needsUpdate:)`, méthode « requise » du protocole, et n'a aucune méthode à bloc (fiche `CAMetalDisplayLink` et ses sujets, lus) |
| un rappel par image offert par `CAMetalLayer` | — | **n'existe pas** dans `objc2-quartz-core` 0.3.2 (fiche docs.rs de `CAMetalLayer`, lue en partie : `nextDrawable` y est sûr, aucun rappel par image n'y est vu ; la fin de la page n'est pas lue) ; l'image s'y prend par `nextDrawable`, qui attend |
| `CADisplayLink`, cible et sélecteur (sous macOS par `NSView.displayLink(target:selector:)`, nommé par Apple comme remplaçant, fiche `CVDisplayLinkSetOutputHandler` lue) | un rappel par rafraîchissement | écartée : la cible est un objet Objective-C dont une méthode reçoit le sélecteur, donc **la même déclaration de classe**, avec ses marqueurs ; et le lien n'y donne ni l'image de la couche ni la latence d'images (fiche `CADisplayLink`, lue) : pas de gain |
| `CVDisplayLink` et son rappel par bloc (`CVDisplayLinkSetOutputHandler`) | un rappel sur un fil à lui | écartée : **déprécié dans macOS 15.0**, le plancher du moteur (fiche lue : « macOS 10.4–15.0 », remplacé par `displayLink(target:selector:)`), absent d'iOS (non vérifié), et sa liaison (`objc2-core-video`) n'est pas dans le `Cargo.lock` de la branche |
| une crate déjà dans le `Cargo.lock` de la branche qui offre ce délégué de façon sûre | — | **aucune** : le fichier ne compte que `objc2`, `block2`, `objc2-encode`, `objc2-foundation`, `objc2-core-foundation`, `objc2-io-kit` et `objc2-metal` (lu) ; `objc2-quartz-core` 0.3.2 déclare le protocole `pub unsafe trait CAMetalDisplayLinkDelegate` (fiche docs.rs, lue) : le réaliser reste `unsafe` |
| se passer du lien : cadencer par `nextDrawable`, la présentation à une heure et les heures de présentation (§3.20, « sans lien ») | les mêmes images, sans délégué | écartée comme voie principale : le système ne donne plus l'heure visée de l'image ni l'heure d'affichage estimée, ni l'appel « au bon moment » selon la plage de cadences et la latence voulues (fiche `CAMetalDisplayLink` : « le système fait de son mieux pour appeler aux moments appropriés », d'après `preferredFrameRateRange` et `preferredFrameLatency`, lue) ; le moteur devrait deviner la phase de l'écran sur les heures passées, d'où plus de latence (une marge prise sur une estimation) et moins de régularité sur un écran à fréquence variable, où la couche seule n'offre aucun réglage lu de la plage de cadences ; `nextDrawable` attend jusqu'à une seconde quand les images sont prises (P177). Elle reste le **repli** déjà écrit au §3.20 |

**Aucune voie sans `unsafe` ne tient les objectifs du design** (le rythme donné par le système,
plus de régularité et moins de latence que le moteur étudié, DEC-069) : le délégué est déclaré par
`define_class!`, avec **le plus petit `unsafe` possible**, cinq marqueurs, un `// SAFETY:` chacun,
chacun avec sa ligne d'audit (P186 à P189 ; sa durée de vie face au lien est P156) :
1. `#[unsafe(super(NSObject))]` : la classe mère (P186) ;
2. l'initialisation de la classe mère, `msg_send![super(this), init]`, seule méthode héritée qu'on
   appelle (les ivars posées avant, comme la fiche le demande quand on emploie `init`) (P186) ;
3. `unsafe impl NSObjectProtocol` (sans méthode, comme l'exemple de la fiche) et
4. `unsafe impl CAMetalDisplayLinkDelegate` : les protocoles (P187) ;
5. `#[unsafe(method(metalDisplayLink:needsUpdate:))]` : la signature de la seule méthode (P188).

La classe est `MainThreadOnly`, sans `Drop` (aucune des règles de `Drop` de la fiche ne s'applique),
sans méthode de la classe mère redéfinie, sous le nom par défaut de la macro (module, type et
version de la crate : unique dans le processus, comme la fiche le demande). Ses ivars ne sont que
des valeurs `Sync` : le drapeau « fini » (atomique partagé), l'envoi du puits (`SyncSender`), le
compte des images refusées (atomique) et, depuis l'amendement 4, la poignée du fil de présentation
à réveiller (`std::thread::Thread`, reçue par `DisplayLinkSink`). Le corps de la méthode (§3.20, « le délégué ») n'écrit que
dans le puits, puis réveille le fil de présentation : aucune allocation, aucun verrou, aucun
accès à la table (P189).

**Le rendu en deux temps, sans relevé par case** (choix de l'auteur de `metal-pont-L1`, jugé
exact ; amendement 1, ligne 27). Au §3.12 point 6, au lieu de garder dans chaque case les valeurs
soumises de chaque file au moment du nul (objets × files × huit octets), la frontière note
l'époque `n` lue juste après l'écriture du nul. Elle accepte le rendu quand `K ≥ n`. C'est exact :
- un lot soumis avant l'écriture du nul a ouvert son jeton avant elle, donc dans une époque
  `e ≤ n` ;
- sa valeur est dans le relevé fait à la clôture de `e` ;
- `K ≥ n ≥ e` dit que la carte l'a atteinte.

C'est la même garantie que le relevé par case. Un lot qui n'est pas ordonné avant l'écriture ne
lirait la case que par un indice périmé, ce qui est la classe « ce que fait la carte » (P16) :
inchangé. Coût : aucune mémoire par case ; le rendu peut attendre jusqu'à deux points de service
de plus, hors image.

### Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif et de chaque `unsafe` de structure (dossier DEC-086)

**La surface est dérivée du design, puis arrêtée.** Chaque crate-frontière offre à sa
réalisation (`t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12`) le même jeu de fonctions
sûres, sous les mêmes noms ; c'est la réalisation qui les appelle pour remplir `DeviceBackend`
(§4). Une fonction qu'une API n'a pas (les graphes de travail hors de Direct3D 12) est écrite
dans les trois crates-frontière et rend « bloquée, raison » là où l'API manque : elle n'est pas
absente. **Deux exceptions, dites ici** (amendement 7 et ses retouches) : F33, la liaison
d'OpenXR, n'est que dans les frontières de Vulkan et de Direct3D 12 (DEC-251 : OpenXR ne sert pas
sous Apple) ; F34, les services de composition, n'est que dans celle de Metal (ils n'existent que
sous visionOS et macOS) ; les deux sont sous l'option `xr`, et la ligne `[xr_session]` de la table
des chemins (§3.5) se lit, sur chaque carte, par la fonction qui y existe, ou bloquée par son nom
là où le casque n'a pas de voie (§13.1). **Chaque message natif existe sur chacun des systèmes
où la ligne qui l'envoie est compilée** (retouches de l'amendement 7, P207) : un message, une
classe ou une fonction propre à un système (selon la disponibilité que donne l'en-tête du SDK
de chaque système : `API_AVAILABLE`, `API_UNAVAILABLE`) est derrière la condition de compilation
de ce système (`cfg(target_os = …)`), avec la valeur que le design donne ailleurs, dite ; un
message plus récent que le plancher d'un système est derrière une lecture de disponibilité
(`objc2::available!`). **Comment c'est tenu** : la liaison `objc2-metal` 0.3.2 ne porte pas
cette disponibilité dans ses types (sa source générée, lue dans le cache le 2026-11-29 :
`isHeadless` n'y a aucune condition, alors que l'en-tête le dit indisponible sous iOS) ; le
compilateur ne peut donc pas la tenir, et compiler pour iOS ne la vérifie pas. Elle est tenue
par l'écriture de la frontière et **vérifiée par une relecture message par message** : chaque
lot d'une frontière d'Apple liste, dans son rapport, les messages natifs qu'il envoie avec les
systèmes où chacun est compilé et sa disponibilité lue dans les en-têtes du SDK de chacun ; la
relecture de conformité du lot contrôle cette liste contre les en-têtes et contre les `cfg` du
code. Si une liaison vient à porter la disponibilité dans ses types (une condition par système,
ou un attribut que le compilateur lit), elle est préférée, et la relecture se réduit à ce
qu'elle ne couvre pas. Rien d'autre n'est public dans une crate-frontière ; une fonction nouvelle n'y entre
qu'avec sa ligne dans la table de recoupement et ses lignes dans l'audit. **Une seule façade**
(amendement 2, ligne 9) : `src/lib.rs` réexporte les fonctions F1 à F32 et leurs types d'entrée
et de sortie (et F33 sous l'option `xr` des frontières de Vulkan et de Direct3D 12, amendement 7 ; F34 sous l'option `xr` de la frontière Metal, ses retouches) ; chaque module est `pub(crate)`, et les mécanismes internes (époques et jeton
d'époque hors de son emprunt, compteurs de file, jeton de soumission, cases de lecture et leurs
marques, étapes de rendu, constructeur d'identité d'appareil) ne se voient pas du dehors. Un
essai ou un doctest qui aurait besoin d'un type interne s'écrit dans la crate.

**La table de recoupement : chaque section du design, ce qu'elle demande à la carte, la
fonction qui le porte.** C'est elle qui prouve que la surface est complète : je l'ai faite en
relisant le design section par section, lots du §14 compris.

| Section | Ce qu'elle demande à la carte | Fonction de la frontière |
|---------|-------------------------------|--------------------------|
| §3.3 module | ouvrir et fermer l'appareil à l'installation et à l'arrêt du module | F2, F3 |
| §3.4, §3.5, §3.6 | lister les adaptateurs, leurs capacités, leur identité, le plancher ; lire chaque ligne de la table des chemins ; forcer un chemin (options d'ouverture) | F1, F2 |
| §3.6 | l'avis de changement d'adaptateurs (DXGI, observateur de Metal) | F26 |
| §3.7 | créer les tables (à l'ouverture), écrire une case (vue, échantillonneur), données poussées, résidence par tas, tables d'arguments de Metal 4 ; liaison des tables au début de chaque liste ou encodeur | F2, F7, F16c, F16, F20 |
| §3.8 | tas, ressources placées ou propres, mémoire transitoire, anneau d'envoi, `RangeBuffer`, alias ; réécrire une région de l'anneau avant la soumission, boîte aux lettres | F5, F6, F12, F16h, F16j |
| §3.8 | lire le budget mémoire, son avis (Direct3D 12) ; éviction et résidence (Direct3D 12), priorité de mémoire (Vulkan) | F25, F20 |
| §3.9 | files à l'ouverture, priorité basse à la création (Vulkan), priorité dynamique (Direct3D 12) ; compteurs ; coupures ; chaîne des dispositions ; fences et barrières de Metal ; paire d'un transfert de propriété | F2, F30, F18, F19, F16j |
| §3.10 | ouvrir un lot dans une réserve ; rendre un lot soumis à sa réserve (amendement 2) ; réservoir de secours ou de fond vide : refus, puis croissance au point de service ; encoder un bloc ; suspension et reprise ; formes gardées et leur vérification ; tampon indirect gardé (Metal) ; réserves prises au début de l'image, emprunt au réservoir de fond ; encodeur parallèle (Metal 3) ; création du tampon indirect gardé | F15, F11, F16, F16a, F17, F16n |
| §3.11 | soumettre, valeur signalée rendue ; fil de veille, attente de plusieurs valeurs, notifications (Metal) | F18, F19 |
| §3.12 | retrait, rendu, point de service, case nulle, dépendants | F11, F7 |
| §3.13 | cases de lecture, copie vers une case, dépendance vers l'hôte, emprunt, abandon ; anneau de marqueurs après une perte ; une case de l'anneau de l'ouverture ou d'un anneau nommé, le rang propre d'un anneau, le rendu d'un anneau dont une case abandonnée est finie (amendement 8, ligne 6) | F6, F16o, F13, F14 |
| §3.14 | vérifier la signature d'un paquet ; créer un pipeline à partir d'un artefact scellé, capacités exigées comparées à celles activées (compilateur de Metal 4 compris), pipelines en morceaux ; relire une archive préparée et scellée ; écrire et relire le cache du pilote, que la frontière tient seule | F8, F27 |
| §3.15 | lot indirect et son compte ; remise à zéro d'une plage d'un tampon indirect et sa liaison au noyau d'encodage (Metal) ; mesh ; lancement indirect ; noyaux communs ; exécution du niveau 2, indices bornés par le noyau qui les écrit | F16e, F16q, F16f, F16g, F16u, F8 |
| §3.15, §3.3 | graphes de travail (niveau 3, Direct3D 12 seulement ; écrit et bloqué ailleurs) | F28 |
| §3.16 | lire la capacité `tile_based` ; créer des cibles sans mémoire ou paresseuses (usages restreints) ; actions de chargement et de stockage, refusées si elles gardent le contenu d'une cible transitoire ; phases d'une passe ; pipelines de tuile (Metal) | F1, F6, F16a, F16p, F8 |
| §3.17 | lire les paliers et capacités ; créer une ressource réservée ; poser ou retirer des correspondances éparses (sur la file sous Metal 4) ; vue de retour d'échantillonnage (Direct3D 12) ; lecture directe d'un fichier vers la carte | F1, F6, F10, F7, F29 |
| §3.18 | créer une structure ; créer la destination d'une compaction ou d'un clonage à la taille relevée ; construire, mettre à jour ; traduire les indices d'instances en adresses (noyau commun) ; demander la taille compactée ; la relever au point de service ; copier en compactant ou en clonant ; écrire la case de la table des structures de bas niveau | F9, F16m, F16g, F16s, F11, F16r, F7 |
| §3.19 | allocations exportables et leur import ; exporter le compteur d'une file ; ouvrir le compteur de l'autre côté et l'attendre par le fil de veille, jamais par le GPU ; passage de la surface partagée d'un processus à l'autre (transferts de propriété) ; surfaces partagées entre processus | F23, F19, F16j |
| §3.20 | créer la surface (fenêtre, images d'un runtime, hors écran), la configurer (formats, espaces de couleur, nombre d'images, `framebufferOnly`), métadonnées HDR, acquérir, présenter (copie ou passe finale), recréer, heures de présentation ; image acquise tenue et reprise ; fil principal sous Apple, lien d'affichage de Metal et ses réglages sans prêt de la surface (`DisplayLinkControl`, amendement 3), le réveil du fil de présentation par le lien et la lecture de ses heures (`DisplayLinkSink`, `link_update`), le refus d'une heure visée tant qu'un lien sert (amendement 4), attente de latence et chaîne de composition de DXGI, attente et heures de présentation de Vulkan, changement de mode, heure visée ; statistiques et luminances des sorties | F21, F16h, F16a, F1 |
| §3.21 | portées de temps, étalonnage des horloges ; marqueurs ; étiquettes et groupes de débogage dans l'encodage ; DRED, validation et crochets des fabricants avant l'ouverture ; faute de l'appareil ; état par encodeur ; captures ; pannes provoquées et pause d'essai, anneau relu pendant la pause | F16k, F24, F16l, F16t, F2, F4, F15, F22, F32, F14 |
| §3.22 | travaux de fond sur la file de fond, dans une réserve de fond | F15, F16, F18, F30 |
| §3.23 | toute l'interface d'un backend | toutes |
| §10 invariant 5, les `unsafe` de structure | ranger et lire les objets natifs depuis plusieurs fils (`arc-swap`, `AtomicU64`) ; marques `Send` et `Sync` des types enveloppés ; déclaration du délégué du lien d'affichage (amendement 3) | structure (P171 à P179, P186 à P189), F11 ; amendement 5 : F12 (P190), F21 (P191) |
| §3.8, §3.11 (amendement 2) | sous Metal, la résidence avant de nommer une ressource ou d'écrire sa case ; la réserve de libération autour des appels qui rendent un objet à libérer plus tard ; le command buffer d'attente de Metal 3 | F7, F11, F16, F20 (P180) ; F1, F2, F8, F15, F16, F18, F21, F27 (P181) ; F18 (P74 ; l'événement nommé par une attente ou un signal, P184, amendement 3) ; F5, F6, F11, F20 (P182, P183, tas et point de service lâchés en vol) |
| §3.24 | aucune (pas de crate-frontière WebGPU en P2) | — |
| §3.20, « la session d'un casque » (amendement 7) | l'adaptateur que le runtime impose ; créer la session, sa liaison graphique et les chaînes d'images du runtime ; commencer et finir une image du runtime, prendre et rendre une image de ses chaînes, sous le jeton de la file principale ; Vulkan et Direct3D 12 seulement | F33, F21 |
| §3.20, « la session d'un casque », point 7 (retouches de l'amendement 7) | l'appareil et la file que la couche des services de composition impose ; la surface de la couche, la boucle d'une image, ses textures inscrites et sa présentation ; Metal seulement (visionOS, macOS 26) | F34, F21 |
| §8, T-LAT-5 | marqueurs de faible latence des pilotes (extensions Vulkan, bibliothèque de Direct3D 12) ; sommeil, mode, rapport des outils des fabricants | F31 |
| §9 | `gpu.resource.read`, `gpu.texture.export`, `gpu.surface.export` (copie puis lecture) ; `gpu.memory.trim` ; `gpu.adapter.reread` ; `gpu.device.*` ; `gpu.queue.wait` ; `gpu.crash.simulate` ; `gpu.capture.export` | F16h, F13 ; F11 ; F1, F26 ; F2, F3 ; F19 ; F32 ; F22 |
| §12 | essais de conformité, pannes provoquées, profils simulés | toutes ; F32 |
| §14 | chaque lot des frontières (`*-pont-L1`, `*-pont-L2`, `vulkan-pont-xr`, `d3d12-pont-xr`, `metal-pont-xr`), `travaux-L1` | F1 à F34, selon le contenu du lot |

**Les fonctions.** 34 fonctions (F1 à F34 ; F33 par l'amendement 7, dans les seules frontières de Vulkan et de Direct3D 12, sous leur option `xr` ; F34 par ses retouches, dans la seule frontière Metal, sous la sienne), F16 détaillée commande par commande (F16a à F16u).

| # | Fonction sûre de la frontière | Ce qu'elle fait |
|---|-------------------------------|-----------------|
| F1 | `adapters()` | liste les adaptateurs et leurs capacités |
| F2 | `open(adapter, options) -> BridgeDevice` | ouvre l'appareil, ses files (priorités de création comprises), ses tables, sa table d'objets, ses réservoirs ; options posées avant la création (validation, DRED, état par encodeur) ; les options portent les valeurs des réglages, dont les cinq limites `gpu.objects.*` séparées et `gpu.device.close_wait_ms` (amendement 2, ligne 15) ; sous Apple, refuse par son nom un système sous sa version (`gpu.adapter_below_floor`, P2 ; macOS 15, iOS et iPadOS 18, tvOS 18, visionOS 2, amendement 7, DEC-252) ; sous Vulkan et Direct3D 12, les contraintes d'un runtime d'OpenXR (`RuntimeConstraints` : extensions, version, adaptateur imposé ; amendement 7) entrent dans les options ; donne le `DeviceId` |
| F3 | destruction de `BridgeDevice` | détruit tout, après les rendus possibles : attend au plus `gpu.device.close_wait_ms` que chaque file atteigne sa dernière valeur soumise, sinon garde les objets jusqu'à la fin du processus (amendement 2, ligne 1) |
| F4 | `lost()`, `read_fault()` | lit la perte et la faute |
| F5 | `create_heap(desc)` | crée un tas |
| F6 | `create_buffer(desc, at)`, `create_texture(desc, at)` | crée une ressource, placée ou propre, sans mémoire ou paresseuse ; la description de tampon porte la marque « anneau d'envoi », que seul l'anneau de `t3dd_gpu` pose, et un tampon marqué qui demande un usage d'écriture de la carte est refusé (`gpu.usage_mismatch`, amendement 2, ligne 8) |
| F7 | `create_view(resource, desc, case)`, `create_sampler(desc, case)` | crée une vue (dont retour d'échantillonnage et structure de bas niveau en table) ou un échantillonneur et écrit sa case |
| F8 | `verify_package(table, signature) -> VerifiedPackage`, `create_pipeline(artifacts: &[SealedArtifact], desc)`, `create_pipeline_list(pipelines)` | vérifie la signature d'un paquet, une fois ; crée un pipeline (empreinte et capacités exigées de chaque artefact comparées), une liste de pipelines du niveau 2 |
| F9 | `create_accel(desc)`, `create_compacted_accel(source)`, `create_query_heap(desc)` | crée une structure d'accélération ; crée la destination d'une compaction ou d'un clonage, à la taille que la frontière a relevée ; crée un tas de requêtes |
| F10 | `map_sparse(resource, pages, heap)` | pose ou retire des correspondances éparses (hors image) |
| F11 | `retire(slot)`, `release(slot)`, `service()`, `is_ready(slot)`, `take_service_point() -> Option<ServicePoint>` (amendement 5, ligne 3 : le point de service, et ce qu'un point de service lâché a rendu à l'appareil) | le protocole du §3.12 ; `is_ready` lit le bit « prête » du mot d'état (P180 ; amendement 2, ligne 11) |
| F12 | `begin_region(&mut ring, device, region, after: Option<NativeWait>) -> Result<RegionOutcome, BridgeError>` (`Opened`, ou `NotYet` sans attente ni changement), `upload_slice(&ring, region, bytes) -> Result<UploadSlice<'_>, UploadFull>` (`UploadSlice::bytes(&mut self) -> &mut [MaybeUninit<u8>]`, `UploadSlice::offset(&self) -> u64` ; amendement 6), `rewrite_before_submit(region, bytes)`, `mailbox(slot) -> MailboxWriter` | ouvre une région de l'anneau d'envoi de la frontière (`UploadRing`) quand sa valeur est atteinte ; donne une tranche de la région, prise par une comparaison-échange qui n'avance la position que si elle tient (amendement 6), d'octets **non initialisés** (amendement 5, ligne 4) ; réécrit une région de l'image en cours avant sa soumission ; donne la boîte aux lettres écrite après la soumission (§3.20, demande 7) |
| F13 | `create_readback_ring(slots, slot_bytes) -> ReadRingId` (hors image ; amendement 5, ligne 5), `release_readback_ring(ring)`, `readback_slot(index) -> ReadSlot`, `readback_slot_in(ring, index) -> ReadSlot`, `try_take(slot) -> ReadOutcome` (`Ready(MappedRead)`, `NotYet`, `Lost` ; le nom de `t3dd_gpu`, amendement 8, ligne 6, au lieu de `try_borrow`), `abandon(slot)` | crée un anneau de lecture, objet de la table, au rang d'anneau qui est le sien (`gpu.readback.max_rings`), et le rend ; donne une case de l'anneau de l'ouverture ou d'un anneau nommé (refus : autre appareil, anneau périmé, indice hors de l'anneau) ; lit une case de lecture, l'abandonne |
| F14 | `copy_markers(out)` | recopie l'anneau de marqueurs par lectures volatiles, après une perte ou pendant une pause d'essai (§3.21) |
| F15 | `reserve_frame_pools(&self, pools: &mut [FramePool]) -> Result<(), PoolExhausted>` (amendement 5, ligne 3 : pose une réserve libre dans chaque case du tableau réservé que l'appelant tient, sans allocation), `open_batch(queue, pool: FramePool or BackgroundPool) -> Result<NativeBatch, PoolRefused>` (`gpu.pool_busy`, `gpu.pool_exhausted`), `recycle(pool, batch: SpentBatch) -> Result<(), PoolRefused>` et `discard(pool, batch: NativeBatch) -> Result<(), PoolRefused>` (`gpu.pool_mismatch`) | prend les réserves d'une image à son début (secours, puis emprunt au réservoir de fond de la même famille, sinon refus) ; ouvre un lot dans une réserve d'image ou de fond (jeton d'époque, compte de la réserve), **sans attente** : les attentes se donnent à F18 ; rend à sa réserve un lot soumis (`recycle`) ou un lot encodé qu'on ne soumet pas (`discard`, §3.11 : il est jeté dans la même image), chacun portant l'identité de sa réserve et ne se rendant qu'à elle (`gpu.pool_mismatch`, P38) ; réservoir de fond vide : refus nommé (§3.10 ; amendement 2, lignes 2, 3 et 10) |
| F16 | `encode(block, handles, batch)` | encode un bloc de bandes : toutes les commandes du format des bandes (lignes F16a à F16u) |
| F17 | `encode_kept(tape, pool: KeptPool) -> KeptBatch`, `encode_kept_icb(tape)` (Metal), `verify(kept, guard)` | fait naître une forme gardée dans une réserve gardée, la vérifie |
| F18 | `submit(queue, batches, waits) -> u64`, `resubmit_kept(queue, kept, waits) -> u64` | soumet un ou plusieurs lots dans l'ordre, avec les attentes de l'envoi (comparées ici aux valeurs déjà soumises ; Metal 3 : un command buffer d'attente validé juste avant, §3.11), note la valeur soumise de chaque réserve, rend la valeur signalée (amendement 2, ligne 3) ; sous Metal 4, un seul `commit(_:count:)` par suite de lots sans image à présenter, le tableau dans la boîte du jeton de la file (amendement 8, ligne 5) |
| F19 | `completed(queue)`, `wait_any(armed, timeout)`, `arm_notify(queue, value)` (Metal), `arm_shared(counter, value)` | lit et attend les compteurs (fil de veille) |
| F20 | `residency_update()` | met à jour la résidence (point de service) |
| F21 | `create_surface(target, desc)` (sous Metal, `create_surface(device, window, desc, extent, times: SurfaceTimes, main)` : la taille de l'historique des heures, `gpu.timing.history_images`, passée par `t3dd_gpu`, vient dans `SurfaceTimes`, à part de la description, qui ne décrit que la couche ; amendement 5, ligne 13, et amendement 7, qui écrit la forme du code), sous Vulkan et Direct3D 12 la surface d'un runtime faite par F33 (`acquire` : prendre puis attendre l'image du runtime ; `present` : la rendre au runtime, sous le jeton de la file principale ; amendement 7), `configure(desc)`, `set_hdr_metadata(meta)`, `acquire(timeout)` (Metal : sans délai, la borne est celle de la couche, amendement 5, ligne 8), `present(batch, image, output, compose, target)` (Metal : sur un lot ouvert, `NativeBatch::present(&mut self, device: &BridgeDevice, surface: &mut BridgeSurface, output: NativeSlot, image: SurfaceImage, at: Option<f64>) -> Result<(), BridgeError>`, présentée à la soumission ; amendement 5, ligne 8 ; la surface prise en modification, parce que `present` lit les images gardées, amendement 6), `recreate(extent)` (Metal : sans taille, il relit celle que `resize_layer` a posée), `resize_layer(extent, main)` (Apple), `display_link(desc, sink, main) -> DisplayLinkControl` (Metal), `link_update()` (Metal, fil de présentation, amendement 4) et les réglages du contrôle, `set_paused(paused, main)`, `set_latency(frames, main)`, `set_rate_range(range, main)` (Metal, fil principal, amendement 3), `wait_frame_latency(timeout)` (DXGI), `set_present_mode(mode)` (Vulkan), `release_unpresented(image)` (Vulkan, bloquée jusqu'à `vulkan-L4`), `presented_times()` (Metal : `presented_times(&self) -> [&[PresentedTime]; HISTORY_PARTS]`, l'historique circulaire en deux morceaux, le plus ancien d'abord, sans copie, `HISTORY_PARTS = 2`, constante de structure ; amendement 6) | la surface (demandes 1 à 5 de `presentation.md`, §3.20 ; le contrôle du lien tient le rang et la génération d'une entrée de la table du fil principal, pas la surface) |
| F22 | `set_label(slot, name)`, `capture_begin()`, `capture_end()` | étiquettes et captures |
| F23 | `export_allocation(slot)`, `import_allocation(handle)`, `export_event(queue)`, `import_event(handle) -> SharedCounter` | partage entre appareils et processus ; un compteur importé se lit et s'attend par le processeur, il ne se signale pas |
| F24 | `calibrate_clocks()` | relève ensemble l'horloge du GPU et l'horloge monotone (point de service) |
| F25 | `memory_budget()`, `watch_budget(waker)` | lit le budget mémoire ; inscrit l'avis de changement (Direct3D 12) |
| F26 | `watch_adapters(waker)` | inscrit l'avis de changement d'adaptateurs (Direct3D 12, Metal ; Vulkan : bloquée, relecture par commande) |
| F27 | `load_pipeline_cache(identity)`, `store_pipeline_cache()`, `load_sealed_archive(sealed)` | relit le cache du pilote d'un fichier que la frontière nomme et tient seule, l'écrit de même ; relit une archive préparée et scellée |
| F28 | `create_work_graph(program: SealedArtifact)`, `dispatch_graph(graph, input)` | graphes de travail : Direct3D 12 ; bloquée ailleurs (`module_not_chosen` ou `gpu.path_blocked`) |
| F29 | `file_to_gpu(request)` | lecture directe d'un fichier vers une ressource (DirectStorage, file d'entrée-sortie de Metal) ; chemins en P4, contrat écrit en P2 |
| F30 | `set_queue_priority(queue, priority)` | priorité dynamique de la file de fond (Direct3D 12) ; bloquée ailleurs (la priorité se pose à la création, F2) |
| F31 | `latency_marker(frame, kind)`, `vendor_sleep()`, `vendor_mode(mode)`, `vendor_report()` | marqueurs de faible latence du pilote, sommeil, mode et rapport des outils des fabricants, branchés par `presentation.md` ; le sommeil est refusé sur un worker de frame |
| F32 | `simulate_fault(kind)` | panne provoquée ou pause dans une passe, par ce que l'API offre seulement (marque `test`) |
| F33 | `xr_adapter(instance: &openxr::Instance, system: openxr::SystemId) -> Result<AdapterId, BridgeError>` (sur l'instance de F1), `create_xr_session(&BridgeDevice, instance, system, desc: &XrSessionDesc) -> Result<BridgeXrSession, BridgeError>` (hors image) ; `XrFrameGate::begin`, `XrFrameGate::end(display_time, views, blend)` ; Vulkan et Direct3D 12 seulement, sous l'option `xr` (amendement 7, DEC-251) | lit l'adaptateur que le runtime impose ; crée la session d'un casque, sa liaison graphique sur la file principale, ses chaînes d'images, inscrites comme une surface de runtime (F21) ; rend l'enveloppe de la session, l'attente d'image, le flot d'images gardé derrière le jeton de soumission et la surface ; bloquée par `gpu.path_blocked`, carte par carte, tant que la liste des lignes qu'elle engage et qui ne sont pas lues n'est pas vide (Vulkan : P113, P196, P197, P199, et P202, P203 sous `XR_KHR_vulkan_enable2` ; Direct3D 12 : P113, P196, P197, P200, P201 ; `xr_audit_gate`, §3.20 point 6, retouches de l'amendement 7) ; absente sous Metal, où F34 tient la voie du casque (exception dite à la règle de l'annexe) |
| F34 | `compositor_adapter(renderer: &CompositorRenderer) -> Result<AdapterId, BridgeError>`, `create_compositor_session(&BridgeDevice, renderer: CompositorRenderer, desc: &CompositorSessionDesc) -> Result<BridgeCompositorSession, BridgeError>` (hors image) ; `CompositorFrameGate` (image suivante, mise à jour, soumission, images de l'image) ; Metal seulement (visionOS, et macOS 26), sous l'option `xr` (retouches de l'amendement 7, DEC-251 appliquée par analogie) | lit l'appareil et, sous Metal 4, la file que la couche des services de composition impose ; crée la surface de runtime de la couche, dont `acquire` inscrit les textures de l'image dans la table et `present` encode la présentation ; rend à `presentation.md` les heures prédites et les vues comme de simples valeurs ; bloquée par `gpu.path_blocked` tant que P204, P205 et P206 ne sont pas lues (`xr_audit_gate`, §3.20 points 6 et 7) ; absente sous Vulkan et Direct3D 12 |

**La passe ligne à ligne des §3.16, §3.17 et §3.18** (refaite le
2026-11-27) : chaque verbe adressé à la carte y a sa ligne. §3.16 : lire `tile_based` (F1, sans
précondition d'appel), créer une cible transitoire (P9, P120), ses actions de chargement et de
stockage (P40, P121), les phases (P95), un pipeline de tuile (P18, P119). §3.17 : créer une
ressource réservée (P9, P122), poser une correspondance (P25, P26), la vue de retour
d'échantillonnage (P13, P123), la lecture directe d'un fichier (P107). §3.18 : créer (P24) et
créer la destination compactée (P125), construire (P65) et mettre à jour (P126), traduire les
indices (P52, P65), demander la taille (P127, P128), copier (P129 à P131), écrire la case de la
table (P124). Les étiquettes posées dans l'encodage (§3.21) ont leurs lignes P132 et P133.

**Le parcours complet, section par section** (fait le 2026-11-27) : chaque verbe adressé
à la carte, ou à un objet partagé avec un autre processus, a sa ligne. Ce que le parcours a
ajouté : §3.6, la liste des adaptateurs (P135, F1 n'en avait aucune) ; §3.7, la liaison des
tables à chaque liste ou encodeur (P138) ; §3.8, éviction, résidence et priorité de mémoire
(P151) ; §3.9, fences et barrières de Metal (P139), paire d'un transfert de propriété (P140) ;
§3.10, encodeur parallèle de Metal 3 (P141), création des formes gardées (P142), famille d'une
réserve (P152) ; §3.11, repli `slices` de Metal (P80 complétée) ; §3.14, pipelines en morceaux
(P137) ; §3.15, exécution du niveau 2 (F16u, P143, P144) ; §3.19, compteur importé (P145 à
P147) et passage de la surface partagée (P148) ; §3.20, heures de présentation (P149), image
tenue (P150) et image que l'API a reçue (P153) ; §3.21, crochets des fabricants (P136) et points d'échantillonnage de Metal 3
(P63 complétée). Rien de neuf aux §3.1 à §3.5, §3.13, §3.22 à §3.24, ni dans les commandes du
§9, qui passent toutes par des fonctions déjà auditées.

**La relecture de l'annexe contre la table de recoupement** (faite le 2026-11-27) : chaque
fonction citée dans le design (§3.6 à §3.22, §4, §8, §9, §12, §14) a sa ligne F ; chaque ligne
F est employée par au moins une section de la table de recoupement ; chaque ligne F a au moins
une précondition ci-dessous.

**L'audit.** Une ligne par **précondition de l'appel natif** que fait la fonction et, depuis
l'amendement 1, une ligne par **`unsafe` de structure** (une marque `Send` ou `Sync` posée à la
main : P171 à P179 ; depuis l'amendement 3, les marqueurs de la déclaration du délégué du lien
d'affichage : P186 à P189 ; la fonction y est « structure »), sur les trois
API (« D », « V », « M » : Direct3D 12, Vulkan, Metal), avec sa source ou « non vérifiée » et le
lot qui la lira. **Statut** dit ce qui la tient, d'un seul mot : `type` (le compilateur),
`possession` (une valeur déplacée ou possédée), `frontière` (la valeur n'est pas fournie par
l'appelant : la frontière la calcule), `contrôle` (vérifiée par la frontière, toujours active),
`développement` (vérifiée seulement en développement), `non tenue` (rien ne la tient en
production : limite connue du mainteneur, DEC-241), `retirée` (une ligne qui ne vaut plus, gardée pour sa numérotation). « Valeur de » dit d'où vient ce que l'API contraint.

| # | Fonction | Précondition de l'appel natif (API ; source) | Statut | Valeur de | Classe | Écrit au corps |
|---|----------|-----------------------------------------------|--------|-----------|--------|----------------|
| P1 | F2 | l'adaptateur existe et n'a pas été retiré (D, V, M ; non vérifiée pour le retrait à chaud, lot `*-L1`) | `contrôle` — contrôle | appelant (identifiant), relu à l'ouverture | appareil d'origine | §3.6 ; §10 classes « création » |
| P2 | F2 | les extensions et fonctions demandées sont portées (V : règles de création de l'appareil ; D, M : niveaux et familles) ; sous Apple, le système est à son plancher (amendement 2, ligne 12 ; amendement 7 : les cinq systèmes ont le leur, DEC-252) | `contrôle` — contrôle ; la version du système, lue au démarrage comme le §3.6 le dit (`objc2::available!` : pour un binaire d'iOS, la version d'iOS que l'hôte porte, sur un iPhone, un iPad, un Mac ou le casque ; retouches de l'amendement 7), est comparée à l'entrée de son système dans `APPLE_SYSTEM_FLOOR` (macOS 15, iOS et iPadOS 18, tvOS 18, visionOS 2 ; quatre entrées, iPadOS étant iOS pour le compilateur) ; sous elle, ouverture refusée par son nom (`BridgeError::BelowFloor`, sans champ, code `gpu.adapter_below_floor` ; le `missing: "system.version"` est celui du verdict `FloorVerdict::Below` de la liste des adaptateurs) **avant tout appel à Metal** (ni liste des appareils, ni question de famille) ; le refus se voit comme celui d'un adaptateur sous le plancher : verdict de chaque adaptateur dans `gpu.adapter.list`, module `gpu` bloqué avec sa raison (`module.blocked`, §3.3) ; plus aucun système de Metal n'est « non décidé » (`gpu.system_floor_undecided` retiré, amendement 7) ; essai `apple_system_below_its_floor_is_refused_by_name` (la fonction qui décide, essayée sur toute machine avec le nom et la version du système en entrée : chacun des quatre systèmes du compilateur à sa version plancher passe, à la version d'avant est refusé ; sous tvOS et visionOS mêmes, conçu sans être mesuré ; que visionOS rende sa propre numérotation : non vérifié, §13.3) | frontière (demande ce qu'elle a lu) | sorte | §3.6 ; « création » |
| P3 | F2 | moins de 2³² ouvertures dans le processus (étiquette d'appareil unique) | `contrôle` — contrôle | frontière | appareil d'origine | §10 invariant 7 |
| P4 | F3 | aucun travail du GPU en vol au moment de détruire les objets et l'appareil (V : règles de destruction ; D, M : non vérifiée ; M3 : la fiche `MTLCommandBuffer`, lue le 2026-11-27, ne dit pas qu'une file retient un command buffer validé, et la garde des pièces d'un lot en vol reste, amendement 2, ligne 22) ; après une perte : non vérifiée (lots `*-L4`) | `contrôle` — contrôle (attente bornée de la fin, au plus `gpu.device.close_wait_ms`, sinon objets gardés jusqu'à la fin du processus) ; un lot ou une réserve lâchés en vol reviennent à la place que leur origine leur réserve (réserve, réservoir), sans attente ni allocation, et ne sont redonnés ou remis à zéro qu'une fois leur valeur atteinte ; après une perte, aucune attente, objets gardés jusqu'à la fin du processus (§3.10) (M4 : un command buffer se rend pendant l'encodage ou une fois fini, *Understanding the Metal 4 core API*, lu ; amendement 2, ligne 1) ; M3 : la dernière valeur atteinte précède la fin du dernier command buffer ; la fence et les événements des files que F3 rend sont tenus jusqu'à cette fin par les command buffers à références retenues (« les objets dont il a besoin pour s'exécuter », en-tête lu ; interprété pour la fence et l'événement, amendement 6, §13.3) ; essai `device_dropped_with_work_in_flight_frees_nothing_early`, et `surface_outlives_its_device_without_waiting` sous la validation de Metal (amendement 6) | frontière | durée de vie ; perte | §3.10 « un lot connaît sa réserve » ; §3.21 appareil perdu ; §10 « ce qui n'est pas fermé » |
| P5 | F3 | aucun objet de l'appareil encore emprunté (`MappedRead`, tranche d'envoi) | `type` — type (les emprunts empruntent l'appareil) | — | mémoire vue par le processeur | §4 (`MappedRead`) ; invariant 2 |
| P6 | F4 | lire la faute seulement après la perte (V : `VK_EXT_device_fault` ; D : DRED ; M : état par encodeur) | `contrôle` — contrôle | frontière | perte | §3.21 étage 3 |
| P7 | F5 | taille et alignement du tas dans les limites de l'appareil (D, V ; M : la fiche `MTLHeap`, lue le 2026-11-27, ne donne aucune limite de taille ; la frontière refuse la taille nulle et le genre non admis ; **non vérifiée sous Metal** : ce que fait la création d'un tas plus grand que ce que l'appareil peut donner (objet nul, ou autre) n'est écrit dans aucune page lue, lot `metal-pont-L2` ; un objet nul rendu est refusé par `gpu.native_refused` ; amendement 2, ligne 15) | `contrôle` — contrôle (D, V ; M : taille non nulle et genre seulement) | appelant, comparé aux limites lues (D, V) ; M : rien de lu à comparer | bornes ; valeur contrainte | §3.8 tas ; « création » |
| P8 | F5 | genre de tas admis par le palier (D : paliers de tas) | `contrôle` — contrôle | appelant | sorte | §3.8 classes de tas ; « création » |
| P9 | F6 | description valide : taille non nulle, format admis pour l'usage, mips et couches dans les limites (D, V, M) | `contrôle` — contrôle | appelant | sorte ; bornes | « création » |
| P10 | F6 | placement : décalage aligné et ressource tenant dans le tas (D : ressources placées ; V : liaison à un décalage ; M : tas de placement) | `contrôle` — contrôle | appelant, comparé à l'alignement et à la taille lus | bornes | §3.8 placement ; « création » |
| P11 | F6 | le tas de placement vit et appartient à cet appareil | `contrôle` — contrôle (génération, `DeviceId`) | appelant | durée de vie ; appareil | §3.12 point 5 ; invariant 7 |
| P12 | F6 | mémoire d'envoi et de lecture créées dans leur état imposé (D : « les tas d'envoi commencent en lecture générique, les tas de lecture en destination de copie », *Using Resource Barriers…*, lu) | `frontière` — frontière | frontière | sorte | §3.8 genres de mémoire |
| P13 | F7 | la ressource vit, appartient à l'appareil, et a l'usage de la vue (D, V, M) | `contrôle` — contrôle | appelant | durée de vie ; sorte | §3.12 point 5 ; « création » |
| P14 | F7 | format et plage de la vue compatibles avec la ressource (D, V, M) | `contrôle` — contrôle | appelant | sorte ; bornes | « création » |
| P15 | F7 | la case est dans la table et libre (aucune autre vue ne l'occupe) | `contrôle` — contrôle | appelant (indice), comparé à la table | bornes | §3.7 écriture d'une case ; « création » |
| P16 | F7 | écrire la case pendant que du travail est en vol : seulement si aucun travail ne l'emploie (V : `UPDATE_UNUSED_WHILE_PENDING`, chapitre des jeux de descripteurs, lu ; D : *Descriptor Heaps Overview*, lu ; M : non vérifiée, lot `metal-L1`) | `non tenue` — contrôle pour le travail correct (une case libre n'est employée par aucun lot correct) ; **non tenue** pour un shader qui lit un indice périmé | frontière (case libre) | ce que fait la carte | §3.12 point 6 ; classe « ce que fait la carte » |
| P17 | F7 | vue modifiable interdite sur la mémoire de lecture, sur la mémoire d'envoi et sur tout tampon marqué « anneau d'envoi », quel que soit son genre (règle à nous, invariant 2, posée sur la région ; amendement 2, ligne 8) | `contrôle` — contrôle | appelant | mémoire vue par le processeur | §3.13 ; invariant 2 ; « création » |
| P18 | F8 | artefacts du shader valides pour l'API ; ce qu'ils exigent de l'appareil : P119 (V : « du SPIR-V valide », « respecter les règles de validation d'un module », VUID-VkShaderModuleCreateInfo-pCode-08736 et -08737, lus ; D : l'empreinte du validateur n'est pas une protection, contournable ; M : non vérifié, lot `metal-L2`) | `contrôle` — seuls des `SealedArtifact` sont acceptés : une signature Ed25519 par paquet, faite hors du processus du jeu après validation par le validateur de l'API, vérifiée une fois par paquet (l'état vérifié est la valeur `VerifiedPackage`, rangée sous l'empreinte des octets de la table, jamais sous un nom) ; une empreinte BLAKE3 par artefact, calculée sur les octets lus | appelant (artefact), vérifié | création ; sorte | §3.14 artefacts scellés |
| P19 | F8 | données poussées et liaisons dans les limites (taille du bloc, 256 octets au plus sous D, 128 au moins sous V) | `contrôle` — contrôle | appelant | valeur contrainte | §3.7 ; classe « valeur contrainte » |
| P20 | F8 | formats des attachements du pipeline déclarés (empreinte gardée pour la comparaison à la pose) | `frontière` — frontière | frontière | sorte | classe « sorte » (empreinte) |
| P21 | F8 | pipeline créé avec la permission des tampons indirects quand il y entre (M : `supportIndirectCommandBuffers`, non relu aujourd'hui, lot `metal-L2`) | `frontière` — frontière (toujours demandée) | frontière | sorte | §3.10 « Garder » |
| P22 | F8 | les objets de création restent vivants tant que le pipeline en a besoin (D : signature racine, non vérifiée ; V : disposition de pipeline, non vérifiée) | `contrôle` — contrôle (compteur de dépendants, par prudence) | — | objet nommé par un autre | §3.12 point 5, table des liens ; « création » |
| P23 | F8 | liste de pipelines : chaque pipeline vit et est compatible avec la signature ou la disposition de la liste (D : signature de commandes ; V : ensemble d'exécution indirecte ; non relus, lots `*-L2`) | `contrôle` — contrôle | appelant | objet nommé ; sorte | §3.12 point 5, table des liens ; « création » |
| P24 | F9 | tailles de construction lues sur l'appareil avant de créer la structure (D, V : requête des tailles ; M : idem) | `frontière` — frontière | frontière | bornes | §3.18 |
| P25 | F10 | pages et tas compatibles (taille de page, genre de tas) et tas vivant (D : tuiles ; V : liaison éparse ; M : éparse à placement) | `contrôle` — contrôle | appelant | bornes ; objet nommé | §3.12 point 5 (éparse) ; « création » |
| P26 | F10 | pas de correspondance changée pendant qu'un travail en vol lit ces pages (D, V, M : non vérifiée, lots `*-L4`) | `contrôle` — contrôle (la correspondance passe par une soumission sur la file, dans l'ordre, et le retrait d'une page suit le rendu en deux temps) | frontière | durée de vie | §3.17 ; §3.12 point 5 |
| P27 | F11 | `release` : aucun travail du GPU ne nomme encore l'objet, directement ou par un autre objet ; M3 : et aucun command buffer qui l'a nommé n'est encore tenu pour non fini par Metal (« relâcher une ressource avant que les commandes d'un command buffer soient finies peut provoquer une erreur », fiches `retainedReferences` et `makeCommandBufferWithUnretainedReferences()`, lues le 2026-11-29 ; la valeur atteinte précède l'état `completed`, fiches `encodeSignalEvent(_:value:)` et `status`, lues) | `contrôle` — contrôle (époques, dépendants, rendu en deux temps) ; M3 : command buffers à références retenues (`commandBuffer()`), Metal tient ce qu'il nomme jusqu'à `completed` ; ce qu'il ne voit pas (table, tas d'une ressource placée) reste au contrôle des époques, interprété (amendement 6, §13.3) ; essais `metal3_command_buffers_retain_what_they_name`, `metal3_release_at_value_passes_validation` | frontière | durée de vie ; objet nommé | §3.12 points 3, 5, 6 ; §3.12 « sous Metal 3, la valeur atteinte n'est pas la fin du command buffer » |
| P28 | F11 | `retire` : rang de cet appareil, génération à jour, pas déjà en retrait | `contrôle` — contrôle | appelant | appareil ; durée de vie | §3.12 point 7 |
| P29 | F11 | ensemble de résidence : méthodes appelées d'un seul fil (M : « pas sûres entre fils », A13) | `type` — type (`service` à appelant unique, drapeau) | — | fil | classe « fil » |
| P30 | F12 | la tranche reste dans la région et dans le tampon ; deux tranches ne se recouvrent pas ; aucune région qu'une tranche peut écrire n'est destination d'une écriture de la carte, quel que soit le genre de mémoire de l'anneau (amendement 2, ligne 8) | `contrôle` — contrôle : la marque « anneau d'envoi » se pose par F6, et un tampon marqué qui demande un usage d'écriture de la carte est refusé à sa création (`gpu.usage_mismatch`) ; une tranche ne se donne que dans un tampon marqué ; toute écriture de la carte vers lui est refusée par la comparaison d'usage déjà faite (P17, P56) ; essai `device_visible_upload_ring_refuses_gpu_writes` ; lot : seconde partie de `metal-pont-L1` | frontière (l'anneau donne la région) | bornes ; mémoire vue | §3.8 anneau d'envoi ; invariant 2 |
| P31 | F12 | la mémoire est projetée et reste projetée tant que la tranche vit (D : `Map` ; V : `vkMapMemory` ; M : `contents`) | `type` — type (la tranche emprunte l'anneau, qui emprunte l'appareil) | — | durée de vie ; mémoire vue | invariant 2 |
| P32 | F12 | écrire une région que le GPU ne lit plus (sinon valeurs fausses, pas d'appel invalide) | `contrôle` — contrôle (région rendue après son compteur) | frontière | mémoire vue | §3.8 anneau d'envoi |
| P33 | F13 | lire seulement des octets que le GPU a fini d'écrire et rendus visibles (V : dépendance vers l'hôte et invalidation, chapitre de la synchronisation, lu ; plage invalidée alignée sur `nonCoherentAtomSize` ou jusqu'à la fin de la mémoire, VUID-VkMappedMemoryRange-offset-00687, -size-01390, lus ; M : mémoire partagée, « assurez-vous que tous les changements que vous programmez sur le CPU ou le GPU sont finis avant d'accéder à la ressource sur l'autre processeur », fiche `MTLStorageMode.shared`, lue le 2026-11-27 : la valeur atteinte suffit, sans autre geste ; D : non vérifiée, lot `d3d12-L1`) | `contrôle` — contrôle (mot d'état, compteur atteint, barrière vers l'hôte) ; alignement, compté depuis le début de l'objet mémoire : la frontière place l'anneau dans son tas à un décalage multiple de `nonCoherentAtomSize` lu, et chaque case à un décalage et une taille arrondis à ce multiple | frontière | mémoire vue | §3.13 transition 3 ; classe « mémoire vue par le processeur » |
| P34 | F13 | aucune écriture du GPU pendant l'emprunt | `contrôle` — contrôle (mot d'état) | frontière | mémoire vue | §3.13 transitions 1 à 3 ; classe « mémoire vue par le processeur » |
| P35 | F13 | abandon : la case ne redevient libre qu'à la fin de son écrivain | `contrôle` — contrôle (`Dropped`) | frontière | mémoire vue | §3.13 transitions 4 et 5 ; classe « mémoire vue par le processeur » |
| P36 | F14 | lire après une perte une mémoire peut-être encore écrite : par lectures volatiles seulement ; la mémoire reste projetée après une perte : **non vérifiée** (lots `*-L4`) | `non vérifiée` — contrôle (lectures volatiles) ; projection : non vérifiée | — | perte | §3.13 anneau de marqueurs |
| P37 | F15 | la réserve du worker n'est employée que par ce worker (V : réserve « synchronisée de l'extérieur » ; D : allocateur d'un seul fil, fiche `Reset`, lue) | `type` — type (`WorkerLocal`, lot `Send` sans `Sync`) | — | fil | §3.10 (`WorkerLocal`) ; classe « fil » |
| P38 | F15 | une réserve n'est remise à zéro que si aucun lot pris chez elle n'est ouvert, gardé ou en vol (D : « comportement indéfini » sinon, fiche `ID3D12CommandAllocator::Reset`, lue ; V : `vkResetCommandPool` remet tous ses command buffers à l'état initial, chapitre des command buffers, lu) | `contrôle` — compte de lots vivants par réserve et plus haute valeur soumise par file, **notée à la soumission** ; chaque lot porte l'identité de sa réserve et ne se rend qu'à elle, par `recycle` ou `discard` (`gpu.pool_mismatch`) ; remise à zéro seulement à compte nul et valeurs atteintes (M4 : « tous les command buffers dont la mémoire vient de cet allocateur sont finis », fiche `MTL4CommandAllocator.reset()`, lue le 2026-11-27 ; amendement 2, ligne 2) ; essai `batch_returned_to_another_pool_is_refused` | frontière | durée de vie | §3.10 règle des réserves |
| P39 | F15 | une forme gardée n'est jamais dans une réserve remise à zéro (V-1) | `contrôle` — contrôle (réserve propre, compteur de dépendants) | frontière | objet nommé | §3.10 « Garder » et règle des réserves |
| P40 | F16a passe de rendu | cibles vivantes, de cet appareil, avec l'usage de cible, formats et tailles compatibles entre elles (D : passes de rendu, M6 ; V : rendu dynamique ; M : descripteur de passe) ; l'indice d'une attache de couleur est inférieur à `APPLE_COLOR_TARGETS_PER_PASS` (M : *Metal Feature Set Tables*, lue ; amendement 2, ligne 20) | `contrôle` — contrôle | appelant | durée de vie ; sorte ; bornes | classes « durée de vie », « sorte », « bornes » |
| P41 | F16a | pas de passe imbriquée ; une passe ne s'étend pas sur deux listes sauf suspension et reprise dans le même envoi (D : M6, lu) | `possession` — possession (l'ordre vient du format de la bande, écrit par `PassRecorder`) ; même envoi : contrôle à la soumission | frontière | ordre des appels | §3.10 ; classe « ordre des appels » |
| P42 | F16a | dans une passe de rendu, pas de copie, d'effacement hors passe, de lancement de calcul (D : liste des appels interdits, M6, lu ; V, M : règles équivalentes, non relues aujourd'hui) | `contrôle` — contrôle (le format des bandes refuse ces codes dans une passe de rendu, à l'enregistrement) | frontière | ordre des appels | classe « ordre des appels » |
| P43 | F16a | dispositions des cibles conformes (V, D) | `contrôle` — contrôle (chaîne des dispositions, §3.9) | appelant (coupures), vérifié | sorte | §3.9 chaîne des dispositions |
| P44 | F16b pose de pipeline | pipeline prêt, vivant, de cet appareil, compatible avec la passe (formats d'attachement) | `contrôle` — contrôle (état, génération, `DeviceId`, empreinte) | appelant | durée de vie ; sorte | classes « sorte », « durée de vie » |
| P45 | F16c données poussées | taille dans le bloc du pipeline | `contrôle` — contrôle | appelant | bornes ; valeur contrainte | classe « bornes » |
| P46 | F16d dessin, dessin indexé | tampons de sommets et d'indices vivants, avec leur usage, plages dans le tampon ; format d'indice admis | `contrôle` — contrôle | appelant | bornes ; sorte | classes « bornes », « sorte » |
| P47 | F16d | les sommets et indices lus par le GPU restent dans les tampons (indices hors bornes : D, V avec robustesse ; sinon non défini) | `non tenue` — **non tenue** sans les fonctions de robustesse (contenu des tampons écrit par l'appelant ou le GPU) ; robustesse demandée partout où elle existe | appelant (données) | ce que fait la carte | classe « ce que fait la carte » |
| P48 | F16e dessin indirect, à compte | tampons d'arguments et de compte vivants, usage indirect, `max_count × stride + offset` dans le tampon, pas aligné (D : exécution indirecte, M3 ; V : K3 et règles de `vkCmdDrawIndirectCount`, non relues mot à mot aujourd'hui) | `contrôle` — contrôle | appelant | bornes ; valeur contrainte | classe « bornes » |
| P49 | F16e | le compte écrit par le GPU ne dépasse pas `max_count` | `frontière` — frontière (D, V : l'API prend le plus petit des deux, M3, K3 ; M : notre noyau borne la plage, 16 384 au plus sous Metal 3, A11) | frontière | bornes | classe « bornes » |
| P50 | F16e | les arguments écrits par le GPU sont valides (sommets dans les tampons) | `non tenue` — **non tenue** (données du GPU) ; robustesse | GPU | ce que fait la carte | classe « ce que fait la carte » |
| P51 | F16f mesh | groupes dans les limites lues de l'appareil et du pipeline (D, V, M : A1) | `contrôle` — contrôle (arguments directs) ; indirects : comme P50 | appelant | bornes | classe « bornes » |
| P52 | F16g lancement de calcul | groupes dans les limites ; arguments indirects : comme P48 et P50 | `contrôle` — contrôle ; indirects : non tenue pour le contenu | appelant | bornes | classe « bornes » |
| P53 | F16h copies | plages dans les tampons et sous-ressources dans les textures, alignements de rangées et de décalages (D : `CopyTextureRegion` et empreintes ; V : règles des copies ; M, lues le 2026-11-27 : tampon à tampon, décalages et taille multiples de `APPLE_BUFFER_COPY_ALIGNMENT` ; entre tampon et texture, décalage, octets par rangée et par image multiples de la taille du pixel de la texture, octets par rangée au plus la taille du pixel fois le plus grand côté, octets par image nuls pour une texture 2D, fiches des deux copies ; texture vers tampon, décalage multiple de `APPLE_TEXTURE_TO_BUFFER_ALIGNMENT` en plus ; les cases de lecture sont espacées d'un pas `READBACK_SLOT_ALIGNMENT`, calculé à l'ouverture : le plus grand de `APPLE_TEXTURE_TO_BUFFER_ALIGNMENT` (16), de la plus grande taille de pixel des formats admis (16 octets, quatre composantes de 32 bits) et, sous Vulkan, de `nonCoherentAtomSize` lu (P33), si bien que tout format admis s'y copie ; amendement 2, ligne 16) | `contrôle` — contrôle | appelant | bornes ; valeur contrainte | classes « bornes », « valeur contrainte » |
| P54 | F16h | formats compatibles (M : « même format de pixels et même nombre d'échantillons », A12 ; D, V : classes de compatibilité, non relues aujourd'hui) | `contrôle` — contrôle | appelant | sorte | classe « sorte » |
| P55 | F16h | source et destination ne se recouvrent pas dans une même ressource (D, V, M : non relue aujourd'hui) | `contrôle` — contrôle | appelant | bornes | classe « bornes » |
| P56 | F16h | usages de copie (source, destination) présents | `contrôle` — contrôle | appelant | sorte | classe « sorte » |
| P57 | F16i effacements | cible vivante avec l'usage, plage dans la ressource | `contrôle` — contrôle | appelant | sorte ; bornes | classes « sorte », « bornes » |
| P58 | F16j coupure `Stages` | les dépendances couvrent toutes les courses entre passes (V : « une dépendance manquante produit une course », « les applications doivent éviter toute course », « Fundamentals », lus ; D : états qui concordent, lu ; M : A3) | `contrôle` — **contrôle des accès déclarés** à la soumission (DEC-241) : par accès déclaré et par passe, l'enregistrement de la ressource (dernier écrivain, lectrices par file) comparé aux coupures de la frontière de la passe et aux attentes de l'envoi (§3.9) ; refus `gpu.cut_missing` ; un accès non déclaré (par indice, dans un shader) n'est pas vu : classe « ce que fait la carte », limite connue du mainteneur ; l'alias sans coupure : P168 | appelant (coupures, accès déclarés), vérifié | sorte (barrières) | §3.9 contrôle des accès déclarés |
| P59 | F16j coupure `Layout` | `from` est la disposition courante (V, D) | `contrôle` — contrôle (chaîne, §3.9) | appelant, vérifié | sorte | §3.9 chaîne |
| P60 | F16j coupure `Alias` | les deux ressources partagent la même plage d'un tas (D : barrière d'alias, lu ; V : non relue) | `contrôle` — contrôle (placements comparés) | appelant | sorte ; bornes | classe « sorte » |
| P61 | F16j coupure `Handoff` | transfert de propriété entre familles (V) : en mode exclusif, sauter le transfert est permis et rend le contenu « poison » (chapitres des ressources et de la synchronisation, lus) | `sans objet` — aucun appel invalide possible : valeurs fausses seulement ; vérificateur en développement | appelant | ce que fait la carte | §3.9 (image sur une autre file) |
| P62 | F16j coupure `Discard` | cible dans l'état ou la disposition que le rejet exige (D : « cible de rendu ou écriture de profondeur », *Using Resource Barriers…*, lu) | `contrôle` — contrôle (chaîne des dispositions) | appelant | sorte | §3.9 chaîne |
| P63 | F16k portées de temps | requête dans le tas, réinitialisée avant usage (V : réinitialisation des requêtes, non relue aujourd'hui ; D, M : non relues) ; Metal 3 : échantillonnage seulement aux points que l'appareil porte (non relu, lot `metal-L2`) | `frontière` — frontière (la frontière choisit l'indice et réinitialise) | frontière | bornes ; ordre des appels | §3.21 temps GPU |
| P64 | F16l marqueurs | écriture dans l'anneau de marqueurs, plage dans l'anneau | `frontière` — frontière | frontière | bornes | §3.21 étage 1 |
| P65 | F16m construction d'une structure | tampon de travail assez grand, entrées vivantes, instances de bas niveau valides | `contrôle` — contrôle (tailles lues, P24) ; instances : indices traduits par notre noyau, table tenue par la frontière (§3.18) | frontière | bornes ; objet nommé | §3.18 |
| P66 | F16n exécution d'un tampon indirect gardé (M) | tampon et plage vivants, plage résidente, pipelines nommés résidents (A8) ; 16 384 commandes au plus par plage sous Metal 3 (A11) | `contrôle` — contrôle (`verify`, résidence par tas, constante) | frontière | durée de vie ; bornes | §3.10 « Garder » ; §3.12 point 3 |
| P67 | F16o copie vers une case de lecture | case `Free → Writing` ; dépendance vers l'hôte après la copie (V) | `contrôle` — contrôle | frontière | mémoire vue | §3.13 transition 1 ; classe « mémoire vue par le processeur » |
| P68 | F16 (toutes) | chaque poignée résolue est vivante, à jour et de cet appareil | `contrôle` — contrôle (génération, marque, `DeviceId`) | appelant (bandes) | durée de vie ; appareil | §3.10 encodage ; §3.12 point 1 ; invariant 7 ; classe « durée de vie » |
| P69 | F16 | un command buffer et ses encodeurs ne sont employés que par un fil à la fois (V : synchronisés de l'extérieur ; D : liste d'un seul fil ; M : encodeur d'un seul fil, non relu aujourd'hui) | `type` — type (le lot n'est pas `Sync`, possédé par un worker) | — | fil | classe « fil » |
| P70 | F17 | une forme gardée n'écrit aucune case de lecture, et ne naît que dans une `KeptPool` (`encode_kept`) | `contrôle` — contrôle | appelant | mémoire vue | §3.13 lots gardés ; classe « mémoire vue par le processeur » |
| P71 | F17 `verify` | appelée dans un jeton ouvert de cet appareil | `type` — type (`&EpochGuard`) ; `DeviceId` : contrôle | — | durée de vie ; appareil | §3.12 point 3 |
| P72 | F18 `submit` | chaque lot est fermé, de cet appareil, et soumis une seule fois (V : command buffer exécutable ou en attente, VUID-vkQueueSubmit-pCommandBuffers-00070, lu) | `possession` — possession (le lot est déplacé hors de la liste) ; `DeviceId` : contrôle ; **amendement 8, ligne 5** : sous Metal 4, le tableau passé à `commit(_:count:)` tient les adresses des command buffers des lots d'une suite (`usize`, provenance exposée par la bibliothèque standard), écrites sous le jeton de la file juste avant l'appel, vidées juste après ; les lots, empruntés par `submit`, tiennent chaque command buffer en vie pendant l'appel ; le compte passé est la longueur écrite ; aucune marque, aucun `unsafe` de plus (le même bloc) | — | ordre des appels ; appareil | §4 `submit` ; §3.11 « un appel natif par envoi » ; classe « ordre des appels » |
| P73 | F18 | valeur signalée plus grande que la valeur courante, à moins de la limite de l'appareil (V : VUID-VkSubmitInfo2-semaphore-03882, -03883, lus ; D : fences, non contraintes d'après ce qui a été lu ; M : événement partagé, non vérifiée, lot `metal-L1`) | `frontière` — frontière (la valeur est rendue, jamais fournie) | frontière | valeur contrainte | §3.9 |
| P74 | F18 | valeur attendue déjà soumise et à moins de la limite (V : VUID-VkSubmitInfo2-semaphore-03884, lu ; M : une attente retient les commandes qui la suivent sur la file, *About synchronization events* et fiche `encodeWaitForEvent(_:value:)`, lues le 2026-11-27) | `contrôle` — contrôle **à `submit`**, jamais à l'ouverture d'un lot (amendement 2, ligne 3) ; Metal 3 : les attentes dans un command buffer d'attente validé juste avant les lots, sous le même jeton ; Metal 4 : attente de la file ; refus `gpu.wait_not_submitted` ; essai `metal3_wait_buffer_holds_the_next_batch` | appelant | valeur contrainte | §3.9 |
| P75 | F18 | accès de l'hôte à la file synchronisé (V : « l'accès de l'hôte à la file doit être synchronisé de l'extérieur », fiche `vkQueueSubmit`, lue ; D : non vérifiée ; M : non vérifiée) | `contrôle` — contrôle (jeton de soumission) | — | fil | §3.11 jeton ; invariant 6 |
| P76 | F18 | une suspension de passe et sa reprise sont dans le même envoi (D : M6, lu) | `contrôle` — contrôle | frontière (l'encodage marque les lots liés) | ordre des appels | classe « ordre des appels » |
| P77 | F18 `resubmit_kept` | la copie gardée n'est pas encore en vol (V : sans usage simultané, pas en attente, VUID-vkQueueSubmit-pCommandBuffers-00071, lu ; D : non vérifiée, même règle par prudence) | `contrôle` — contrôle (valeur de sa soumission précédente atteinte) | frontière | ordre des appels | classe « ordre des appels » |
| P78 | F18 `resubmit_kept` | tout ce qu'elle nomme vit, sa réserve aussi | `contrôle` — contrôle (`verify`, dépendants) | frontière | durée de vie ; objet nommé | §3.10 vérification des formes gardées |
| P79 | F18 | appareil non perdu | `contrôle` — contrôle (drapeau de perte) | frontière | perte | classe « perte » |
| P80 | F19 `wait_any` | sémaphores et fences de cet appareil, délai borné (V : `vkWaitSemaphores` ; D : événement sur plusieurs fences ; M, repli `slices` : attente bornée de l'événement de la file armée la plus ancienne, A13) | `contrôle` — contrôle | frontière | appareil | §3.11 fil de veille (hors image) |
| P81 | F19 `arm_notify` (M) | écouteur et bloc vivants tant que la notification peut partir | `possession` — possession (bloc et écouteur faits à l'ouverture, possédés par le veilleur ; à la destruction de l'appareil, il n'arme plus, et l'attente unique de F3 couvre ses valeurs armées ; atteinte, il les rend ; sinon, ou après une perte, il les garde jusqu'à la fin du processus). La fiche `notify(_:atValue:block:)` (lue le 2026-11-27) ne dit ni la copie du bloc ni la retenue de l'écouteur : rien n'en dépend (amendement 2, ligne 6) ; essai `watcher_outlives_its_armed_notifications` | frontière | durée de vie | §3.11 notifications |
| P82 | F20 | un tas, ou une ressource de son allocation propre, sort de l'ensemble de résidence avant d'être rendu, et le retrait n'a d'effet qu'à la validation de l'ensemble (M : « les ajouts et retraits ne prennent effet qu'à l'appel de `commit()` », fiche `MTLResidencySet`, lue le 2026-11-27 ; la fiche ne dit pas si l'ensemble retient ses allocations, rien n'en dépend) ; aucun ensemble avec une ressource éparse (M : « les ensembles de résidence ne portent ni tas ni textures éparses », A13) | `contrôle` — contrôle : au point de service, **tous les retraits, une seule validation, puis le rendu** des objets retirés (amendement 2, ligne 5) ; essai `released_object_leaves_the_committed_set_first` | frontière | objet nommé ; sorte | §3.12 point 5, table des liens |
| P83 | F21 `create_surface` | la fenêtre native vit pendant toute la vie de la surface | `possession` — possession (`SurfaceWindow`) ; fenêtre retirée par le système : surface détruite d'abord (§3.20) | appelant (fenêtre), possédée | durée de vie | §3.20 |
| P84 | F21 `create_surface`, `present` (copie) | couche Metal : copie seulement avec `framebufferOnly` faux, au même format (A12) ; l'image de la couche copiée a la taille et le format de la chaîne courante | `contrôle` — la frontière règle la couche selon le chemin, et `present` compare taille et format ; **amendement 5, ligne 15** : `present` lit la taille et le format de la texture de l'image (la texture, `width`, `height`, `pixelFormat` : quatre messages, un de plus qu'avant ; une image sans texture est refusée par le même code) et les compare à ceux de la chaîne ; une image qui ne correspond plus (déposée par le lien avant un `recreate` ou un `configure`) est **lâchée**, jamais tenue ni copiée, refus `gpu.surface.image_stale` ; `recreate` et `configure` vident aussi le puits ; essais `image_of_a_resized_layer_is_presented`, `image_of_a_reformatted_layer_is_presented` (les deux chemins) | frontière | sorte | §3.20 chemins `compose`, `copy` |
| P85 | F21 | usages de la chaîne d'images dans ceux que la surface permet (V : usages permis de la surface ; D : non relue) | `contrôle` — contrôle | frontière (demande ce qu'elle a lu) | sorte | §3.20 chemin `copy` |
| P86 | F21 `acquire` | une image à la fois par acquisition, pas plus d'images acquises que la chaîne n'en permet (V, D, M : non relues aujourd'hui, lots `*-L1`) | `possession` — possession (l'image acquise est une valeur unique, consommée par `present`) ; compte : contrôle ; une image acquise non présentée est tenue et reprise, et comptée (P150) | frontière | ordre des appels | §3.20 ; classe « ordre des appels » |
| P87 | F21 `present` | image acquise de cette surface, de sa génération courante, dans la disposition de présentation (V, D) | `possession` — possession ; génération : contrôle ; disposition : chaîne (§3.9) | appelant (image), vérifié | ordre des appels ; sorte | classe « ordre des appels » ; §3.9 |
| P88 | F21 | le fil qu'impose le système pour la couche et la chaîne d'échange (M, lu le 2026-11-27 : la vue sur le fil principal, la couche de Metal libre de passer d'un fil à l'autre, P170 et P177) | `non vérifiée` — **non vérifiée** pour Vulkan et Direct3D 12 (lots `*-L1` et `presentation.md`) ; `GpuSurface` n'est pas `Sync` | — | fil | classe « fil » |
| P89 | F21 `recreate` | recréer est permis quand des images de l'ancienne chaîne sont prises (V : l'ancienne chaîne est retirée, fiche `VkSwapchainCreateInfoKHR`, lue) ; l'ancienne chaîne n'est détruite qu'une fois finis tous les usages soumis de ses images (VUID-vkDestroySwapchainKHR-swapchain-01282, lue) et ses sémaphores vidés par un envoi vide, choisis au rendu de la chaîne, une fois chaque lot qui la nomme soumis ou jeté : ceux dont le signal est en attente et l'attente non soumise, chacun une fois (VUID-vkDestroySemaphore-semaphore-05149, lue ; le signal en attente d'une acquisition : non vérifié, voie prudente) ; après une perte, rendue à la destruction de l'appareil ; D, M : non relues, lots `d3d12-L1`, `metal-L1` | `contrôle` — les images tenues et perdues sortent du compte à la recréation ; l'ancienne chaîne passe à la file de retrait, rendue par le point de service quand la valeur de la dernière soumission de chaque image et celle de l'envoi vide sont atteintes | frontière | durée de vie | §3.20 cycle de vie d'une image de la chaîne |
| P90 | F22 | étiquette et capture : chaînes valides, capture permise au lancement (M : gestionnaire de captures) | `contrôle` — contrôle | appelant (texte borné) | sorte | §3.21 captures (hors image) |
| P91 | F23 | allocation exportable créée comme telle, poignée valide pour l'autre appareil ou processus (D : tas partagés ; V : mémoire externe ; M : surface partagée ; non relues aujourd'hui, lot `gpu-L9` et `*-L4`) | `non vérifiée` — contrôle (genre de création) ; validité de la poignée importée : **non vérifiée** | appelant (poignée importée) | sorte ; appareil | §3.19 ; « création » |
| P92 | F2 | les options qui doivent précéder la création de l'appareil sont posées avant (D : DRED ; V : couches de validation présentes ; M : variable de validation posée au lancement par l'outil) ; règles non relues mot à mot aujourd'hui, lots `*-L1` | `frontière` — la frontière les pose dans l'ordre, à partir des réglages | frontière | création | §3.21 étages 2 et 3 |
| P93 | F2 | priorité de file demandée à la création admise (V : priorité globale, peut être refusée sans privilège ; règle non relue, lot `vulkan-L4`) | `contrôle` — refus lu, repli en tranches | frontière | valeur contrainte | §3.9 priorité de la file de fond |
| P94 | F8 | la clé publique de confiance ne peut pas être changée à l'exécution | `frontière` — réglage de build `gpu.shader.trust_key`, lu à la compilation (`option_env!`) ; aucune fonction ne la reçoit | build | création | §3.14 artefacts scellés |
| P95 | F16p phases | passer à la phase suivante seulement dans une passe à phases déclarée ; V : relecture locale portée et emplacements d'attachements dans le nombre d'attachements (non relue, lot `vulkan-L3`) ; M : lancement par tuile dans une passe de tuile (non relue, lot `metal-L3`) ; D : fin de passe gardée puis passe suivante (M6, lu) | `contrôle` — le format de la bande refuse `next_phase` hors d'une passe à phases ; une comparaison par phase | appelant | ordre des appels ; sorte | §3.16 |
| P96 | F16q tampon indirect encodé par le GPU (M) | la plage que le noyau va écrire est remise à zéro et dans le tampon ; tampon et plage résidents (A8) ; tampon lié au noyau | `contrôle` — plage comparée à la longueur du tampon ; résidence par tas | frontière | bornes ; durée de vie | §3.15 table des niveaux |
| P97 | F16q | le noyau écrit au plus la capacité du tampon et une plage valide | `frontière` — noyau commun à nous, scellé, borné par la capacité | frontière | bornes | §3.15 |
| P98 | F24 | domaines d'horloge portés (V : horodatages étalonnés ; D : étalonnage de la file ; M : échantillonnage des horloges ; non relus mot à mot, lots `*-L2`) | `contrôle` — capacité lue à l'ouverture, sinon bloquée | frontière | sorte | §3.21 temps GPU |
| P99 | F25 | interface du budget portée (V : extension du budget mémoire ; D : interface d'adaptateur qui la donne ; M : propriétés de l'appareil) | `contrôle` — capacité lue, sinon budget dérivé de la taille annoncée | frontière | sorte | §3.8 budget |
| P100 | F25 | l'avis de budget est désinscrit avant la destruction de l'appareil ou de l'adaptateur (D : inscription et désinscription, non relues, lot `d3d12-L3`) | `possession` — l'inscription est un objet de la frontière, désinscrit à sa destruction, possédé par l'appareil | frontière | durée de vie | §3.8 budget |
| P101 | F26 | l'avis d'adaptateurs est désinscrit avant la destruction de la fabrique (D) ou l'observateur retiré (M) ; non relus, lots `*-L1` | `possession` — même forme que P100 | frontière | durée de vie | §3.6 |
| P102 | F27 lecture du cache du pilote | les données relues « doivent avoir été obtenues d'un appel précédent » de lecture du cache et être de la même taille (V : VUID-VkPipelineCacheCreateInfo-initialDataSize-00769 et -00768 ; des données incompatibles donnent un cache vide, un en-tête invalide est ignoré ; chapitre des pipelines, lu) ; D : sérialisation du même pilote et du même adaptateur (non relue, lot `d3d12-L2`) ; M : archive (non vérifiée, lot `metal-L2`) | `contrôle` — la frontière seule écrit et relit le fichier, qu'elle nomme ; elle n'écrit que ce que l'API vient de rendre ; en-tête à elle (identité, taille, empreinte BLAKE3) ; tronqué, faux ou d'une autre identité : cache vide. Un fichier forgé exprès avec son empreinte refaite n'est pas tenu : limite déclarée par le mainteneur (DEC-241, question 9) | frontière (fichier qu'elle nomme) | création ; sorte | §3.14 cache natif |
| P103 | F27 écriture | pas de création de pipeline sur le cache pendant qu'on l'écrit (règles de fil des caches : non relues, lots `*-L2`) | `possession` — le cache est possédé par une seule tâche, `&mut` pendant l'écriture | — | fil | §3.14 cache natif |
| P104 | F28 (D) | programme du graphe scellé et valide | `contrôle` — `SealedArtifact` ; capacités exigées comparées comme P119 | appelant, vérifié | création | §3.14 ; §3.3 |
| P105 | F28 (D) | mémoire de travail au moins de la taille demandée par l'appareil, initialisée au premier lancement (règles non relues, lot `travaux-L1`) | `frontière` — taille lue et mémoire réservée par la frontière | frontière | bornes | §3.3 ; §3.15 |
| P106 | F28 (V, M) | sans graphes de travail : aucun appel natif | `sans objet` — la fonction rend « bloquée » | — | — | §3.3 |
| P107 | F29 | ressource de destination vivante, plages dans la ressource et dans le fichier, poignée de fichier vivante jusqu'à la fin (DirectStorage, file d'entrée-sortie de Metal : non vérifiées, chemins en P4) | `contrôle` — la demande possède sa poignée ; plages comparées | appelant | durée de vie ; bornes | §3.17 |
| P108 | F30 (D) | priorité dynamique seulement sur une file créée avec le drapeau qui la permet ; réponses « ignorée » et « accès refusé » possibles (M7, lu) | `contrôle` — la frontière note le drapeau à la création et lit la réponse | frontière | valeur contrainte | §3.9 priorité |
| P109 | F31 | extension ou bibliothèque de faible latence présente ; identifiants d'image croissants (V : extensions des fabricants ; D : bibliothèque chargée, licence à lire, DEC-156 ; non relues) ; sommeil, mode et rapport des outils de NVIDIA et d'AMD (non relus) | `non vérifiée` — lot de `presentation.md` qui la branche ; le sommeil est refusé sur un worker de frame (`gpu.wait_in_frame`) | frontière | sorte | §8 T-LAT-5 |
| P110 | F32 | ne provoquer une panne que par ce que l'API offre pour l'essai (D : retrait volontaire de l'appareil, non relu, lot `d3d12-L4`) ; jamais un accès invalide ; une pause seulement entre deux envois (V, D) ou entre deux encodeurs (M), jamais dans une passe de rendu native, par une attente que l'API permet (M : attente d'un événement dans le command buffer ; V : attente d'un sémaphore à compteur soumise avant son signal ; D : attente d'une fence par la file ; sources au §3.21, relues par les lots `*-L4`) | `contrôle` — `hang` et `page_fault` refusés hors du backend de référence, `device_removed` hors de l'API qui l'offre | appelant (genre) | ordre des appels | §3.21 pannes provoquées |
| P111 | F21 `configure` | format, espace de couleur, nombre d'images et options parmi ceux que la surface annonce (D, V, M ; valeurs admises par la couche Metal : non vérifiées, lot `metal-L1`) ; **amendement 5, ligne 11** : M, lu le 2026-11-28 (fiche `CAMetalLayer.pixelFormat`) : `bgra8Unorm` (défaut), `bgra8Unorm_srgb`, `rgba16Float`, `rgb10a2Unorm`, `bgr10a2Unorm`, `bgra10_xr`, `bgra10_xr_srgb`, `bgr10_xr`, `bgr10_xr_srgb` | `contrôle` — comparés à la liste lue | appelant (`presentation.md`) | valeur contrainte ; sorte | §3.20 |
| P112 | F21 `set_hdr_metadata` | métadonnées seulement avec un espace de couleur à grande plage (V : extension des métadonnées HDR ; D : métadonnées de la chaîne d'échange ; non relues, lots `*-L4`) | `contrôle` — espace courant comparé ; **amendement 5, ligne 14** : sous Metal, l'espace courant de la couche (`colorspace`, `objc2-core-graphics`) ; tant que l'espace n'est pas écrit, les métadonnées HDR10 et HLG sont refusées (`gpu.path_blocked`) ; **amendement 8, ligne 11** : `configure` qui change l'espace ou la plage retire d'abord les métadonnées posées (`setEDRMetadata(None)`, sûre), si bien qu'aucune ne reste sur un espace qu'elle ne décrit pas ; `set_hdr_metadata` refuse aussi une luminance maximale ou une échelle de sortie nulle (`gpu.invalid_description`) | appelant | sorte | §3.20 |
| P113 | F21 images d'un runtime (V, D ; amendement 7) | les images vivent tant que la chaîne d'images du runtime vit ; aucun lot en vol ne les nomme quand la chaîne est détruite | `possession` — **amendement 7** : la surface du runtime (F33) possède ses chaînes d'images ; à sa fin, ses images sortent de la table à leur époque, par la file de retrait, **puis** ses chaînes sont détruites ; chaque chaîne tient une copie de la session (`Swapchain::from_raw(self.clone(), …)`, `openxr` 0.22.0, `session.rs`, lu le 2026-11-29), qui vit donc au moins autant qu'elle ; ce que la spécification dit des images après la destruction de leur chaîne n'est pas relu mot à mot (non vérifié sur ce point, lots `vulkan-pont-xr` et `d3d12-pont-xr`) ; visionOS n'est pas un runtime d'OpenXR : ses images (services de composition) sont à F34 et à P206 (retouches de l'amendement 7), pas à cette ligne ; la part non vérifiée de cette ligne la garde dans la liste du verrou de Vulkan et de Direct3D 12 (§3.20, point 6) ; essai `xr_runtime_images_leave_before_their_chain` | frontière | durée de vie | §3.20 « la session d'un casque », point 5 |
| P114 | F15 | un lot de chargement ou de fond prend une `BackgroundPool`, jamais la réserve d'un worker ; réservoir de fond vide : refus nommé, le travail repart au point de service suivant | `type` — `open_batch` ne prend une réserve que par son type | — | durée de vie | §3.10 règle des réserves |
| P115 | F15 | une réserve occupée n'est jamais reprise : le worker en prend une de secours, sans attente ; réservoir vide : aucun lot ouvert | `frontière` — réservoir de secours `gpu.pools.spare`, compté ; vide : emprunt d'une réserve libre du réservoir de fond de la même famille (P152) ; tout vide : refus `gpu.pool_exhausted` au début de l'image, avant l'enregistrement et toute acquisition, croissance au point de service suivant (borne `gpu.pools.max_growth_factor`) | frontière | durée de vie | §3.10 règle des réserves, réservoir vide |
| P116 | F17 | une forme gardée ne naît que dans une `KeptPool` ; aucun lot ordinaire ne se convertit | `type` — `encode_kept(tape, KeptPool)` est la seule fonction | — | durée de vie ; objet nommé | §3.10 règle des réserves |
| P117 | F27 | la frontière ne relit qu'un fichier qu'elle a nommé elle-même, sous le dossier de cache de l'utilisateur reçu à l'ouverture, un par identité ; l'écriture se fait par un fichier temporaire remplacé d'un coup | `frontière` — aucune fonction ne lui donne un chemin ou des octets de cache | frontière | création | §3.14 cache natif |
| P118 | F27 `load_sealed_archive` | archive préparée hors du jeu : même règle que P18 (signature du paquet, empreinte de l'archive) | `contrôle` — signature et empreinte | appelant (archive), vérifiée | création | §3.14 cache natif |
| P119 | F8 | l'appareil porte, et a **activé à l'ouverture**, chaque capacité et extension que l'artefact déclare (V : VUID-VkShaderModuleCreateInfo-pCode-08739, -08740, -08741, -08742, lus ; D : modèle de shader et fonctions optionnelles, ce que rend la création : non relu, lot `d3d12-L2` ; M : famille et version du langage, non relu, lot `metal-L2`) | `contrôle` — la table signée porte les capacités exigées par artefact ; une comparaison d'ensembles de bits avec l'ensemble activé, à la création, hors image ; refus `gpu.artifact_needs_unsupported`, qui nomme ce qui manque | appelant (artefact), vérifié | création ; sorte | §3.14 ce que chaque artefact exige |
| P120 | F6 cible transitoire | une cible sans mémoire ou paresseuse n'a que des usages d'attachement (M : mode de stockage sans mémoire ; V : mémoire allouée paresseusement seulement pour une image d'usage « attachement transitoire » ; D : ressource ordinaire, sans règle propre ; règles non relues mot à mot aujourd'hui, lots `metal-L3`, `vulkan-L3`) | `contrôle` — usages de la description comparés à ceux qu'admet le genre transitoire, à la création | appelant | sorte | §3.16 ; classe « création » |
| P121 | F16a sur une cible transitoire | ni chargement du contenu ni stockage : actions « rien », « effacer » ou « rejeter » seulement (M : le contenu d'une cible sans mémoire n'existe pas hors de la passe ; V : idem pour la mémoire paresseuse ; non relues mot à mot, lots `metal-L3`, `vulkan-L3`) | `contrôle` — une comparaison par attachement à l'ouverture de la passe (le genre transitoire est noté sur la ressource) | appelant | sorte | §3.16 |
| P122 | F6 ressource réservée (éparse) | créée seulement si le palier ou la capacité est porté (D : paliers des ressources réservées ; V : fonctions de liaison éparse ; M : textures éparses dès Apple6, éparse à placement dès Apple8) ; taille de page lue | `contrôle` — capacité lue au §3.6, sinon `gpu.path_blocked` | appelant | sorte | §3.17 ; classe « création » |
| P123 | F7 vue de retour d'échantillonnage (D) | ressource suivie vivante et de cet appareil, palier lu, format du retour admis (règles non relues aujourd'hui, lot `d3d12-L4`) ; V, M : capacité absente, aucun appel | `contrôle` — palier, genre et vie de la ressource suivie (compteur de dépendants) | appelant | sorte ; objet nommé | §3.17 ; §3.12 point 5 |
| P124 | F7 case de la table des structures de bas niveau | la case porte l'adresse (ou l'identifiant, Metal 4) d'une structure vivante de cet appareil, ou celle de la structure vide | `frontière` — seule la frontière écrit cette table, à partir de ses propres objets | frontière | objet nommé ; appareil | §3.18 |
| P125 | F9 `create_compacted_accel` | la destination est au moins de la taille compactée rapportée par la requête (V : VUID-VkCopyAccelerationStructureInfoKHR-mode-12419, lu) ; clonage : au moins la taille de la source (-mode-12418, lu) ; D, M : non relues, lots `d3d12-L4`, `metal-L4` | `frontière` — taille relevée par la frontière pour le numéro de construction courant de la source, jamais donnée par l'appelant ; sinon `gpu.accel_size_not_ready` | frontière | bornes ; valeur contrainte | §3.18 étape 4 |
| P126 | F16m mise à jour d'une structure | la structure a été construite avec « mise à jour permise » et la géométrie a la même forme : nombre, genre, primitives (V, D, M : règles de la mise à jour, non relues mot à mot aujourd'hui, lots `*-L4`) | `contrôle` — drapeaux et empreinte de géométrie notés à la construction, une comparaison | appelant | sorte | §3.18 étape 1 |
| P127 | F16s requête de la taille compactée | tas de requêtes du genre « taille compactée », requêtes non disponibles (remises à zéro), indices dans le tas (V : fiche `vkCmdWriteAccelerationStructuresPropertiesKHR`, règles 02493, 02494, 04880, lues ; D : tampon de destination des informations après construction, non relu, lot `d3d12-L4` ; M : tampon et décalage de destination, non relus, lot `metal-L4`) | `frontière` — tas et région à la frontière, indice choisi et remis à zéro par elle (comme P63) | frontière | bornes ; ordre des appels | §3.18 étape 2 |
| P128 | F16s | la structure a été construite avec la compaction permise, construite avant l'exécution de la requête, et adossée à de la mémoire (V : règles 03431, 11684, 03736 de la même fiche, lues) | `contrôle` — drapeau noté à la construction ; la frontière encode la requête après la construction, avec sa propre barrière, dans le même lot | appelant (drapeau), vérifié | sorte ; ordre des appels | §3.18 étape 2 |
| P129 | F16r copie d'une structure (compaction ou clonage) | en compaction, la source a été construite avec la compaction permise (V : VUID-VkCopyAccelerationStructureInfoKHR-src-03411, lu ; D, M : non relues, lots `*-L4`) | `contrôle` — drapeau noté à la construction | appelant | sorte | §3.18 étape 5 |
| P130 | F16r | destination à la taille relevée pour cette construction de la source ; construction de la source finie avant la copie (V : -mode-12419, -mode-12418, lus) | `frontière` — destination faite par `create_compacted_accel` pour ce numéro de construction, comparé à l'encodage ; la taille n'est relevée qu'une fois le lot de la construction atteint | frontière | bornes ; ordre des appels | §3.18 étapes 3 à 5 |
| P131 | F16r | mémoires de la source et de la destination disjointes, toutes deux adossées à de la mémoire, du même appareil (V : -dst-07791, -buffer-03718, -buffer-03719, règle de parenté commune, lus) | `contrôle` — deux objets distincts ; placés dans un même tas : intervalles comparés ; vie et `DeviceId` comme P68 | appelant | bornes ; appareil | §3.18 étape 5 |
| P132 | F16t étiquettes et groupes de débogage dans l'encodage (groupes de la bande, étiquette de chaque encodeur sous Metal) | chaîne UTF-8 terminée par un nul (V : VUID-VkDebugUtilsLabelEXT-pLabelName-parameter, lu ; D : événements de PIX, non relus, lot `d3d12-L1` ; M : étiquettes et groupes de débogage, non relus, lot `metal-L1`) | `frontière` — la frontière copie la chaîne de la bande (texte borné, UTF-8 vérifié à l'enregistrement) dans une zone à elle, terminée par un nul, coupée au premier nul intérieur | frontière | sorte | §3.21 étage 1 |
| P133 | F16t | chaque fin de groupe a un début ouvert (V : VUID-vkCmdEndDebugUtilsLabelEXT-commandBuffer-01912, lu ; M : groupes poussés et retirés en paire, non relu, lot `metal-L1` ; D : non relu, lot `d3d12-L1`) | `contrôle` — le format de la bande refuse une fin sans début ; la frontière referme les groupes encore ouverts à la fin de chaque command buffer (équilibre par command buffer, plus strict que par file) | appelant | ordre des appels | §3.21 étage 1 ; classe « ordre des appels » |
| P134 | F32 `pause_after_pass_begin` | la valeur attendue sera signalée, et reste dans la limite d'écart des valeurs d'un sémaphore à compteur (V : VUID-VkSubmitInfo2-semaphore-03884, lu ; M, D : non relues, lots `*-L4`) | `frontière` — la valeur est choisie et signalée par la frontière ; l'attente est posée entre deux envois ou deux encodeurs, jamais dans une passe native (P41) ; le fil de veille la signale au plus tard après `gpu.crash.pause_ms`, borné sous le délai de détection d'un blocage, et la destruction de l'appareil aussi | frontière | valeur contrainte ; durée de vie | §3.21 pannes provoquées |
| P135 | F1 | l'instance (V), la fabrique (D) ou la liste des appareils (M) vit pendant la liste et les requêtes de capacités ; chaque adaptateur interrogé vient de cette instance (règles non relues mot à mot aujourd'hui, lots `*-L1`) | `possession` — `GpuSystem` possède l'instance, F1 l'emprunte ; les adaptateurs rendus sont des valeurs de la frontière, pas des objets natifs | frontière | durée de vie | §3.6 |
| P136 | F2 crochets des fabricants | une bibliothèque de diagnostic d'un fabricant n'est appelée que si elle est présente, et s'initialise avant la création de l'appareil (règles non relues, licences à lire, lots `*-L4`, DEC-156) | `frontière` — la frontière la charge, l'initialise dans l'ordre, ou s'en passe | frontière | création ; ordre des appels | §3.21 étage 3 |
| P137 | F8 pipelines en morceaux | les morceaux sont vivants, de cet appareil et compatibles entre eux (V : bibliothèques de pipelines, règles de liaison non relues, lot `vulkan-L2` ; M : pipeline non spécialisé puis spécialisé, non relu, lot `metal-L2` ; D : non établi, bloqué) | `contrôle` — vie, `DeviceId` et empreinte de compatibilité notée à la création de chaque morceau ; compteur de dépendants | appelant | objet nommé ; sorte | §3.14 pipelines en morceaux |
| P138 | F16 (toutes) liaison des tables | le tas visible des shaders (D), le tas ou le tampon de descripteurs (V), la table d'arguments (M4) ou les tas déclarés (M3) sont liés au début de chaque liste ou encodeur, avant tout dessin ou lancement qui lit une table (règles non relues mot à mot aujourd'hui, lots `*-L1`) | `frontière` — la frontière les pose elle-même à l'ouverture de chaque liste ou encodeur | frontière | ordre des appels | §3.7 coût d'une liaison |
| P139 | F16j coupures sous Metal | Metal 3 : la passe qui met à jour une fence est encodée, ou son command buffer validé, avant celle qui l'attend ; dans une même passe, l'attente avant la mise à jour (fiche `MTLFence`, lue le 2026-11-27) ; Metal 4 : une barrière ordonne le travail, pas les autres barrières, donc chaque dépendance tient dans une seule barrière qui nomme ses deux étages ; une fence ne vaut que dans une file (fiche `barrier(afterQueueStages:beforeStages:visibilityOptions:)` et *Synchronizing passes with a fence*, lues) ; **non vérifiée** : l'étage auquel compte l'écriture des attaches d'une passe de rendu (chargement, stockage) pour une barrière ou une fence qui suit, qu'aucune page lue n'écrit ; la frontière prend d'ici là l'étage le plus large de la passe, voie prudente, lot `metal-pont-L1` | `frontière` — mise à jour et attente, ou la barrière, sont écrites par la frontière à partir d'une même coupure (§3.9 ; amendement 2, ligne 7) ; lot : seconde partie de `metal-pont-L1` ; essai `clear_then_copy_is_ordered_by_its_cut` **Amendement 5, ligne 1** : Metal 3, une fence **par file native**, possédée par l'appareil, mise à jour par **chaque passe en se fermant** ; une coupure la fait attendre à la passe suivante, du même lot ou du lot suivant de la file (une attente attend « toutes les mises à jour encodées pour la même fence », *Synchronizing passes with a fence*, lue le 2026-11-28) ; aucune fence par lot ; lu, interprété (« relevant »), voie prudente écrite au §3.9 ; Metal 4 : dans une passe, la barrière de file puis la barrière d'encodeur, la passe restant ouverte (la barrière d'encodeur seule n'attend pas les passes d'avant) ; essais `cut_orders_every_pass_before_it` (les deux chemins : effacement dans une passe de rendu, copie et lecture dans une même passe de copie) et `cut_at_batch_start_orders_the_previous_batch` | frontière | ordre des appels | §3.9 coupures |
| P140 | F16j coupure `Handoff` (V) | la libération sur la file source et l'acquisition sur la file cible portent les mêmes familles, la même plage et les mêmes dispositions (chapitre de la synchronisation, « Queue Family Ownership Transfer », lu pour le contenu « poison » ; règles de la paire non relues mot à mot, lot `vulkan-L1`) | `frontière` — les deux moitiés sont écrites par la frontière à partir d'une même coupure | frontière | sorte ; ordre des appels | §3.9 coupures |
| P141 | F16a encodeur parallèle (M3) | chaque sous-encodeur est fini avant la fin de l'encodeur parallèle ; un sous-encodeur n'est employé que par un fil (non relu, lot `metal-L1`) | `frontière` — la frontière ouvre et ferme l'encodeur parallèle, et donne un sous-encodeur par bloc, possédé par le worker du bloc | frontière | ordre des appels ; fil | §3.10 |
| P142 | F17 `encode_kept`, `encode_kept_icb` | V : command buffer gardé enregistré sans le drapeau d'usage unique ; D : liste fermée ; M : tampon indirect créé pour les genres de commandes et le nombre de liaisons qu'on y encode, ses commandes dans sa capacité (A8 ; genres et liaisons non relus mot à mot, lot `metal-L2`) | `frontière` — la frontière crée la forme gardée à partir de la bande qu'elle encode, à sa taille | frontière | sorte ; bornes | §3.10 « Garder » |
| P143 | F16u exécution du niveau 2 | signature de commandes (D) ou disposition des commandes générées et ensemble d'exécution (V) compatibles avec le pipeline ou la liste ; liste non vide (refus `gpu.pipeline_list_empty`) ; tampons d'arguments et de compte dans leurs bornes ; mémoire de prétraitement à la taille que l'appareil demande (V) ; règles non relues mot à mot, lots `d3d12-L3`, `vulkan-L3`, `metal-L3` | `contrôle` — empreinte de compatibilité, bornes comme P48 ; mémoire de prétraitement demandée et réservée par la frontière | appelant | sorte ; bornes | §3.15 exécuter le niveau 2 |
| P144 | F16u | les indices de pipeline ou d'ensemble d'exécution que le GPU écrit sont dans la liste, de 0 à n − 1 (V, M ; D : sans objet, pas de changement de pipeline) | `non tenue` — **non tenue** en production : l'indice est borné par le noyau commun qui l'écrit déjà (compaction d'arguments sous Vulkan, encodage du tampon indirect sous Metal ; indice ≥ n : séquence vide ou aucune commande), sans passe de plus ; l'ordre entre le noyau et l'exécution est tenu par le contrôle des accès déclarés (P58, DEC-241) ; qu'aucun autre shader n'écrive le tampon des séquences n'est tenu qu'en développement (vérificateur) | GPU, borné par notre noyau | ce que fait la carte | §3.15 exécuter le niveau 2 ; question 8 |
| P145 | F19 `arm_shared` | un compteur importé n'est attendu que par l'hôte, délai borné ; aucune soumission ne l'attend (V : la valeur d'une attente soumise doit rester dans l'écart permis, VUID-VkSubmitInfo2-semaphore-03884, lu ; l'attente par l'hôte d'un sémaphore importé : non relue mot à mot, lot `gpu-L9`) | `type` — `NativeWait` ne se fait que d'une file de l'appareil ; `SharedCounter` ne s'arme que sur le fil de veille | — | valeur contrainte ; appareil | §3.19 |
| P146 | F23 `import_event` | la poignée désigne un compteur exporté du genre attendu (V : sémaphore externe importé en sémaphore à compteur ; D : fence partagée ; M : événement partagé), valide pour cet appareil | `non vérifiée` — genre demandé à l'import ; validité de la poignée : **non vérifiée**, comme P91 (lots `gpu-L9`, `*-L4`) | appelant (poignée importée) | sorte ; appareil | §3.19 |
| P147 | F23 | un compteur importé n'est jamais signalé par ce côté ; seul son propriétaire l'avance | `type` — `SharedCounter` n'a aucune fonction de signal ; le compteur exporté est celui d'une file, signalé par `submit` (P73) | — | valeur contrainte | §3.19 |
| P148 | F23 surface partagée | passage d'un processus à l'autre : transfert de propriété vers et depuis la famille « externe » (V), état commun (D), rien de plus que l'attente (M) ; une surface n'est récrite qu'une fois **rendue par l'éditeur** (sa valeur atteinte) ; règles non relues aujourd'hui, lots `gpu-L9`, `vulkan-L4` | `non vérifiée` — la frontière pose le passage à chaque changement de côté ; l'ordre « rendue avant d'être récrite » est tenu par le compteur de l'éditeur, attendu par le fil de veille du jeu (P145), et par les contrôles de chaque message (numéro dans l'anneau, valeur qui ne recule pas, surface prêtée) ; que la valeur reçue soit la bonne repose sur la confiance entre deux processus du moteur (DEC-207) ; les règles des transferts : **non vérifiées** | autre processus, vérifié en partie | sorte ; ordre des appels | §3.19 anneau de surfaces partagées |
| P149 | F21 `presented_times` | extension ou interface lue (V : synchronisation de la présentation ; D : statistiques d'images ; M : heure de présentation), pour une image présentée de cette surface (non relues mot à mot, lots `*-L1`) | `contrôle` — capacité lue à la création de la surface, sinon bloquée ; génération de la surface comparée ; **amendement 5, ligne 13, après son second contrôle (la voie sûre, DEC-083, DEC-086)** : sous Metal, une image présentée reste à son lot jusqu'à la valeur de celui-ci, puis revient à sa surface, une possession à la fois comme en P177, par une file sans verrou de `maximumDrawableCount` places (lu sur la couche), réservée à `create_surface` ; le fil de présentation la garde jusqu'à ce que `presentedTime()` (sûre dans `objc2-metal` 0.3.2, `MTLDrawable.rs`, lue) ne soit plus nulle, ou qu'une image plus tardive en ait une (elle est alors dite sautée, `Replaced`, et comptée) ; il lit les images gardées à chaque `acquire`, avant `nextDrawable`, à chaque `link_update` et à chaque `present`, un message par image gardée (`presentedTime`) et, à son retour, un message par image revenue (`drawableID`, son identité, lue une fois ; amendement 7, après la quatrième conformité courte de `metal-pont-L1`), et lâche d'abord celles qui ont leur heure : quand `nextDrawable` est appelé, la garde ne tient que des images présentées et pas encore affichées, que la couche tient de toute façon ; au plus `maximumDrawableCount` images sont gardées, et, au-delà, la plus ancienne est lâchée sans heure, dite `Estimated` et comptée ; `presented_times()` ne lit rien de natif et rend l'historique déjà écrit (`&self`, §4) ; Apple écrit : « As of iOS 10 and tvOS 10, drawables can be safely held for post-presentation property queries, such as drawableID and presentedTime » (*Metal Best Practices Guide*, « Drawables », lu le 2026-11-28) ; qu'une image gardée après son affichage ne manque pas à `nextDrawable`, ni au lien, n'y est pas écrit : non vérifié, `bench/pacing` ; les heures lues entrent dans l'historique de la surface (sa taille : `gpu.timing.history_images`, passée par `t3dd_gpu` dans la description de la surface ; plein, la plus ancienne est remplacée et comptée), en secondes de Core Animation, que `metal-L1` convertit à l'horloge monotone. **Ce qu'on y perd** : la garde des images présentées jusqu'à leur heure, un message par image gardée et par lecture, un par image revenue, et une image sautée sue une image plus tard. **Le bloc d'`addPresentedHandler:` ne revient que si `bench/pacing` montre que cette garde coûte une image à la couche** (le cas du banc : au plus grand nombre d'images de la couche, acquisitions qui attendent ou qui expirent, garde contre sans garde), par un amendement, la mesure à l'appui ; il faudrait alors écrire comment une entrée de l'anneau (identifiant et heure, deux mots) se publie sans lecture déchirée ; `gpu.metal.presented_times` (`keep` ou `estimate`, §9) permet cette mesure ; essais `presented_image_is_kept_until_its_time` (une image gardée jusqu'à son heure, puis lâchée ; une image sautée dite `Replaced` et comptée quand une plus tardive a une heure ; l'historique plein remplace la plus ancienne et la compte ; deux chemins) et `acquire_allocates_nothing` étendu à la lecture des images gardées | frontière | sorte | §3.20 horodatages |
| P150 | F21 image acquise non présentée, refusée **avant** l'appel natif | V : le sémaphore d'acquisition n'est pas réemployé tant que son signal est en attente, ni attendu deux fois (VUID-vkAcquireNextImageKHR-semaphore-01286, -01779, lus) ; D : le tampon arrière courant reste courant (non relu, lot `d3d12-L1`) ; M : non vérifié, lot `metal-L1` | `possession` — l'abandon d'un `SurfaceImage` sans `present`, ou un refus de la frontière avant l'appel, le remet dans la case « tenue » de sa surface, avec son sémaphore et la note « attente soumise » ; l'image suivante le reprend au lieu d'acquérir ; à la recréation, elle sort du compte et son sémaphore est vidé (P89) ; **exception, amendement 5, ligne 15** : une image dont la taille ou le format ne correspondent plus à la couche est lâchée, jamais tenue (P84, `gpu.surface.image_stale`) | frontière | ordre des appels ; durée de vie | §3.20 image tenue |
| P151 | F20 éviction, résidence, priorité | D : un tas n'est évincé qu'une fois atteinte la dernière valeur qui l'emploie, et rendu résident avant toute soumission qui le nomme ; V : priorité de mémoire dans les bornes de l'extension, extension activée (règles non relues, lots `d3d12-L3`, `vulkan-L3`) | `contrôle` — dernière valeur notée par tas, comparée ; résidence demandée au point de service avant la soumission ; extension lue | frontière | durée de vie ; valeur contrainte | §3.8 budget et pression |
| P152 | F15 | une réserve sert une file de la famille, ou du genre, pour lequel elle a été créée (V : VUID-vkQueueSubmit2-commandBuffer-03878, lu ; D : genre de l'allocateur, de la liste et de la file, non relu, lot `d3d12-L1` ; M4 : non vérifié, lot `metal-L1`) | `contrôle` — famille et genre notés sur chaque réserve, une comparaison à la prise (emprunt compris) ; **amendement 5, ligne 3** : sous Metal, la famille d'une réserve est le rang de sa file native (Metal 3 : un command buffer naît de sa file ; Metal 4 : règle prudente, non vérifiée) | frontière | sorte | §3.10 réserves d'une image |
| P153 | F21 `present` rejeté par l'API, **après** l'appel natif | une image présentée n'est plus employée avant d'être réacquise, même rejetée (V : fiche `vkQueuePresentKHR`, lue ; VUID-VkPresentInfoKHR-pImageIndices-01430, lu) ; manque de mémoire : image **perdue**, sortie du compte à l'appel, jamais présentée de nouveau, aucune acquisition neuve sur cette chaîne ; son sémaphore de fin de rendu vidé à la recréation (P89) ; D, M : non vérifiés, lots `d3d12-L1`, `metal-L1`, voie prudente | `possession` — `present` consomme l'image ; après l'appel natif, aucune voie ne la remet dans la case « tenue » ; chaîne marquée à recréer | frontière | ordre des appels ; durée de vie | §3.20 image que l'API a reçue |
| P154 | F21 appels de la couche sous Apple | création de la couche attachée à la vue, sa taille, son échelle, le lien d'affichage et ses réglages par `DisplayLinkControl` (amendement 3), sur le fil principal (quels appels l'exigent vraiment : non vérifié, lot `metal-L1` ; pour le lien, ses fiches relues le 2026-11-28 ne disent rien des fils ; voie prudente : tous ceux-là) | `type` — ces fonctions prennent un `MainThreadMarker` d'`objc2` (« rend `None` si le fil courant n'est pas le fil principal », docs.rs d'`objc2` 0.6.5, lu), qui n'est ni `Send` ni `Sync` | — | fil | §3.20 demande 1 |
| P155 | F21 `display_link` et `DisplayLinkControl` (M) | lien créé sur la couche de cette surface, posé sur la boucle du fil principal ; latence et plage de cadences dans les bornes de la fiche : latence 1.0 ou 2.0, « les seules valeurs admises » (fiche `preferredFrameLatency`, lue le 2026-11-28) ; plage : aucune borne écrite (fiches `preferredFrameRateRange`, `CAFrameRateRange` et son initialiseur, lues : **non vérifiée** sur ce point) | `contrôle` — latence comparée à `APPLE_LINK_LATENCY_FRAMES` ; plage refusée si une valeur n'est pas finie et positive, si le minimum dépasse le maximum, ou si la cadence préférée en sort (voie prudente) ; à la création comme à chaque réglage ; refus `gpu.surface.link_out_of_bounds` (amendement 3, ligne 1) ; essai `display_link_control_refuses_values_out_of_bounds` ; **amendement 5, ligne 11** : la lecture de la constante `NSRunLoopCommonModes` (un `static` extérieur de Foundation, `unsafe` par le langage sans appel natif, `objc2-foundation` `NSRunLoop.rs`, lu) est rangée ici : Foundation la définit dès son chargement, lu sur le fil principal ; écrire la chaîne à la main reposerait sur une valeur qu'Apple n'écrit pas, écarté | appelant (`presentation.md`) | valeur contrainte ; fil | §3.20 demande 2 |
| P156 | F21 mise à jour du lien (M) | le délégué et le puits vivent tant que le lien peut livrer (le lien livre par un délégué qu'il ne retient pas : propriété `delegate` faible, fiche lue le 2026-11-28 ; amendement 3, ligne 1, qui corrige « bloc ») | `possession` — délégué créé une fois avec le lien et possédé avec lui par l'entrée de la table du fil principal ; puits : un canal borné dont le délégué tient l'envoi et la surface la réception, chaque moitié rendue avec qui la tient ; le fil à réveiller (`DisplayLinkSink`, amendement 4) est une poignée `std::thread::Thread` que le délégué possède, valable même après la fin de ce fil (un réveil s'y perd sans effet) ; le lien est invalidé (`invalidate()`, retiré de toutes les boucles, fiche lue) avant que l'entrée lâche son délégué, et, sa référence au délégué étant faible, il ne le retient jamais au-delà | frontière | durée de vie | §3.20 demande 2 |
| P157 | F21 image donnée par le lien et non présentée (M) | ce que Metal exige d'une telle image | `non vérifiée` — voie prudente : tenue et reprise (table du cycle de vie) ; lot `metal-L1` | frontière | ordre des appels | §3.20 demande 2 |
| P158 | F21 `present` à une heure (M) | présentation à une heure, ou après une durée minimale, offerte au command buffer (non relue, lot `metal-L1`) ; **jamais avec un lien d'affichage** : « employer, à la place de `present()`, des méthodes qui visent la présentation à une heure donnée provoque une assertion quand on les emploie avec un `CAMetalDisplayLink` » (fiche `metalDisplayLink(_:needsUpdate:)`, https://developer.apple.com/documentation/quartzcore/cametaldisplaylinkdelegate/metaldisplaylink(_:needsupdate:), lue le 2026-11-28) ; que la règle vaille aussi pour une image prise par `nextDrawable` sur une couche qui a un lien, et pour la durée minimale : non vérifié | `contrôle` — heure ramenée à l'horloge de Metal et comparée à l'heure courante ; passée : présentation immédiate, comptée ; **amendement 4, ligne 2** : tant que la surface a un lien vivant (un booléen de la surface, posé par `display_link`, baissé à la fin du lien), toute heure visée ou durée minimale est refusée avant l'appel natif, quelle que soit l'origine de l'image (voie prudente), par `gpu.surface.target_time_with_link`, l'image tenue ; une comparaison ; essai `display_link_image_is_never_presented_at_a_time` ; **amendement 5, ligne 7** : l'heure courante est lue par `CACurrentMediaTime()`, fonction **sûre** d'`objc2-quartz-core` 0.3.2 (option `CABase`, `src/generated/CABase.rs`, lu le 2026-11-28), dans la même horloge que l'heure visée donnée à Metal : une lecture par présentation à une heure, rien sans heure visée ; passée, présentation immédiate et comptée (`SurfaceCounters`) ; essai `past_target_time_presents_at_once_and_is_counted` ; **amendement 5, ligne 15** : le lien et la présentation à une heure s'excluent par deux mots atomiques de la surface (« lié », « à une heure »), en cohérence séquentielle : « à une heure » est un compte : un de plus par image acceptée à une heure, un de moins à sa mort ; `present` avec une heure l'incrémente, puis relit « lié » et refuse s'il est levé (refusé, il le décrémente aussitôt : une opération de plus) ; `display_link` lève « lié », puis relit « à une heure » et refuse par `gpu.surface.target_time_with_link` tant qu'une présentation à une heure est acceptée et pas encore donnée à l'API ; le compte baisse à la mort de l'image (après l'appel natif, ou son lot jeté) ; l'un des deux voit toujours l'autre ; coût : rien sans heure visée, deux opérations atomiques avec une heure, deux à `display_link` ; essai `no_link_while_a_presentation_at_a_time_waits` | appelant (heure visée) | valeur contrainte ; ordre des appels | §3.20 demandes 2 et 5 |
| P159 | F21 `wait_frame_latency`, latence maximale (D) | chaîne créée avec l'objet d'attente de latence ; latence k dans les bornes de l'API ; attente bornée (non relues, lot `d3d12-L1`) | `contrôle` — drapeau noté à la création ; k comparée ; délai borné ; refus sur un worker de frame | appelant (k, délai) | valeur contrainte ; fil | §3.20 demande 3 |
| P160 | F21 déchirure permise (D) | chaîne créée avec la permission de déchirure, portée par le système, et intervalle nul (non relues, lot `d3d12-L1`) | `contrôle` — capacité lue, drapeau noté à la création, intervalle comparé | appelant | sorte ; valeur contrainte | §3.20 demande 3 |
| P161 | F21 chaîne d'échange de composition (D) | règles de l'API de composition de Windows 11 | `non vérifiée` — écrite, bloquée là où le système ne la porte pas ; lot `d3d12-L4` | — | sorte | §3.20 demande 3 |
| P162 | F21 identifiant et attente de présentation (V) | extensions activées ; identifiants croissants par chaîne ; attente bornée (non relues, lot `vulkan-L4`) | `frontière` — la frontière tient l'identifiant suivant de chaque chaîne ; l'attente se fait sur le fil de présentation, délai borné | frontière | valeur contrainte ; ordre des appels | §3.20 demande 4 |
| P163 | F21 heures de présentation (V) | extension activée ; heure cible dans ce que l'extension admet (non relue, lot `vulkan-L4`) | `contrôle` — capacité lue ; heure comparée aux bornes lues | appelant (heure visée) | valeur contrainte | §3.20 demandes 4 et 5 |
| P164 | F21 `set_present_mode` (V) | mode parmi ceux déclarés à la création de la chaîne (maintenance des chaînes, non relue, lot `vulkan-L4`) | `contrôle` — liste des modes déclarés notée à la création, comparée | appelant | valeur contrainte | §3.20 demande 4 |
| P165 | F21 `release_unpresented` (V) | règles de la libération d'images prises sans présentation (maintenance des chaînes) | `non vérifiée` — bloquée jusqu'à la lecture par `vulkan-L4` ; d'ici là, l'état « tenue » | — | durée de vie ; ordre des appels | §3.20 demande 4 |
| P166 | F12 `rewrite_before_submit` | région de l'image en cours, lot non soumis, octets dans la région ; mémoire non cohérente : plage vidée avant la soumission, alignée sur `nonCoherentAtomSize` (VUID-VkMappedMemoryRange-offset-00687, -size-01390, lus ; D, M : non vérifiés, lots `*-L1`) | `contrôle` — état de la région et du lot comparés, longueur comparée ; vidage aligné par la frontière | appelant (octets), vérifié | bornes ; mémoire vue | §3.20 demande 7 (a) |
| P167 | F12 `mailbox` | écriture de l'hôte pendant que la carte lit, et capacité garantie (V, D, M : non vérifiées, lots `*-L2`) | `non vérifiée` — tranche bornée et écritures volatiles ; au pire une valeur fausse (invariant 2), jamais une faute de la mémoire du processeur | appelant (octets) | mémoire vue | §3.20 demande 7 (b) |
| P168 | F16j alias sans coupure | une ressource placée sur la plage d'une autre n'est accédée qu'après une coupure `Alias` qui les nomme (D : barrière d'alias, lu ; V : non relue) | `non tenue` — **non tenue** en production : chaque ressource a son enregistrement, et l'oubli de la coupure n'est pas vu (le vérificateur strict le voit en développement) ; une coupure donnée est vérifiée (P60) ; limite dite (§3.9) ; **DEC-253, retouches de l'amendement 7** : reste `non tenue` aujourd'hui ; le lot `metal-pont-L2` (et `vulkan-pont-L2`, `d3d12-pont-L2`) écrit la recherche des ressources de la même plage derrière `gpu.validate.aliases` et la mesure par `bench/gpu-alias-controle`, profil du jeu livré, avec contre sans ; dans le bruit, la ligne passe à `contrôle` par un amendement ; sinon elle reste, et le chiffre est publié ; essais `alias_without_cut_is_refused_when_checked`, `alias_check_allocates_nothing` | appelant | sorte (barrières) | §3.9 contrôle des accès déclarés, les alias |
| P169 | F21 `create_surface` (M), poignée de la vue | la vue reçue est un objet vivant pendant l'appel, d'une sorte que la frontière sait attacher | `type` — la frontière ne prend qu'une `WindowHandle<'_>` de `raw-window-handle` 0.6.2, dont la construction depuis une valeur brute est `unsafe` et dont les pointeurs sont garantis valides pour sa durée de vie (docs.rs, lu) ; sortes autres qu'AppKit (macOS) et UIKit (iOS, iPadOS, tvOS, visionOS ; les deux derniers par l'amendement 7) refusées par leur nom (`gpu.surface.window_kind_unsupported`) ; **amendement 5, ligne 9** : reste `unsafe` la seule conversion du pointeur de la poignée en référence (`as_ref`), liée à l'emprunt | appelant (fenêtre), emprunté | durée de vie ; sorte | §3.20 demande 1, poignée de fenêtre |
| P170 | F21 attache de la couche à la vue (M) | la vue est un `NSView` (AppKit) ou un `UIView` (UIKit), messages sur le fil principal (les deux classes sont déclarées `@MainActor`, fiches lues le 2026-11-27 ; P154). **AppKit** : une vue fille créée par la frontière au cadre de la vue reçue héberge la couche ; sur elle, `layer` posé **d'abord**, puis `wantsLayer` à vrai, « l'ordre est crucial », sur une vue neuve dont `wantsLayer` vaut faux par défaut ; masque de redimensionnement ; ajoutée par `addSubview(_:positioned:relativeTo:)` **sous toutes les sous-vues** (autre vue nulle), ce qui fait de la vue reçue son répondeur suivant ; `removeFromSuperview()` à la destruction (fiches `NSView.wantsLayer`, `NSView.layer`, `addSubview(_:positioned:relativeTo:)`, `hitTest(_:)`, `autoresizingMask`, lues). **UIKit** : `layer` en lecture seule et jamais nul ; la couche de Metal s'y ajoute par `addSublayer(_:)`, sans toucher au délégué (fiches `UIView.layer`, `CALayer.addSublayer(_:)`, lues) | `contrôle` — classe vérifiée avant tout autre message ; la couche de la vue reçue n'est jamais touchée, ce qui couvre une vue déjà adossée à une couche (`winit` 0.30.13, code lu) ou qui a des sous-vues ; la vue fille, sous ses sœurs, ne cache rien et ne prend aucun clic qui leur est destiné ; ordre des deux messages fixé par le code sur une vue neuve ; fil principal par le marqueur (P154) ; la vue fille (ou, sous UIKit, la sous-couche à retirer) est tenue par l'entrée de la surface dans la table du fil principal de la frontière, sans marque, créée, recadrée et retirée sur ce fil ; lâchée hors du fil principal, la surface lève son drapeau « fini » (écriture `Release`) et demande sa fin à la file principale (`DispatchQueue::main().exec_async`, `dispatch2` 0.3.1, sûr et sans attente, sa fermeture de taille nulle mise en boîte sans allocation) ; le délégué qui voit le drapeau met son lien en pause ; la vue fille (ou la sous-couche), sa dernière image visible et le lien en pause vivent jusqu'au tour suivant de la file principale, qui finit l'entrée sans attendre un autre appel ; si la table du fil principal n'existe plus (la fin du processus), il n'y a plus rien à finir (amendement 5, ligne 10 ; écrit tel que le code le fait par l'amendement 7, qui remplace « jusqu'au premier appel de la frontière sur ce fil » de l'amendement 3, ligne 7) ; **ce que ses fiches ne couvrent pas** : une vue reçue qui héberge déjà une couche posée par son propriétaire (non détectable, question 11 du §13.4) ; essais `apple_layer_calls_need_the_main_thread`, `metal_child_view_hosts_the_layer`, `child_view_passes_events_to_its_parent`, `child_view_stays_under_existing_subviews` (amendement 2, ligne 17) ; **amendement 5, ligne 9** : sous AppKit, les messages à `NSView` passent par `objc2-app-kit` 0.3.2, en Rust sûr (`initWithFrame`, `bounds`, `setFrame`, `setLayer`, `setWantsLayer`, `wantsLayer`, `layer`, `setAutoresizingMask`, `addSubview_positioned_relativeTo`, `removeFromSuperview`, `subviews`, `hitTest`, et les constantes typées `NSAutoresizingMaskOptions` et `NSWindowOrderingMode`, source générée des en-têtes d'Apple lue dans le cache le 2026-11-28) ; `superview` (`unsafe fn` dans `objc2-app-kit`, propriété « assign », `NSView.rs`) est remplacé par une référence faible sûre à la vue reçue (`objc2::rc::Weak<NSView>`, `Weak::new` et `load`, sûrs, `objc2` 0.6.5, `rc/weak.rs`, lu le 2026-11-28), gardée par l'entrée de la table du fil principal et chargée par `resize_layer` (si la vue reçue n'existe plus, `Weak::load` rend rien et `resize_layer` refuse par `gpu.surface.window_unavailable`, sans aucun message) ; reste `unsafe` le seul `nextResponder` (essai `child_view_passes_events_to_its_parent`), qu'aucune liaison sûre ne donne dans `objc2-app-kit` 0.3.2 ; **amendement 7** : sous UIKit (iOS, iPadOS, tvOS, visionOS), les messages passent par `objc2-ui-kit` 0.3.2, en Rust sûr : la classe vérifiée par `downcast_ref::<UIView>()` (sûr, `objc2` 0.6.5, comme `NSView` sous AppKit), `layer` (méthode sûre de `UIView`, classe réservée au fil principal, `UIView.rs` généré, lu sur docs.rs le 2026-11-29), puis `setFrame`, `addSublayer`, `superlayer`, `setContentsScale` et `removeFromSuperlayer` de la couche (sûres, `objc2-quartz-core` 0.3.2, déjà prises) ; le seul `unsafe` du chemin UIKit à cette ligne, le message `layer`, disparaît, avec la recherche de la classe par son nom (`AnyClass::get`) ; les `unsafe` du binaire d'essai aux mêmes vues sont sous cette ligne (et P169), aux mêmes conditions | frontière | sorte ; fil | §3.20 demande 1, poignée de fenêtre |
| P171 | structure : ressources et objets de création rangés dans la table (M) `Send` et `Sync` (liste fermée à la table des marques, §10, accordée au §14 par l'amendement 2, ligne 15 ; pour `metal-pont-L1` : tampons, textures et leurs vues, et ceux que la frontière tient hors de la table sous la même enveloppe — tampon de la table de liaison, anneau des cases de lecture, texture neutre, et le tampon que tient un anneau d'envoi (`UploadRing`, qui le garde en vie pour que le pointeur de P190 reste valide même si l'appelant rend sa case ; amendement 7, après la quatrième conformité courte de `metal-pont-L1`, écart M4) —, et les fences de Metal 3 de sa seconde partie ; pour `metal-pont-L2` : échantillonneurs, pipelines, états de profondeur et de gabarit, structures, tampons indirects, bibliothèques, tas de compteurs, compilateur et archives de Metal 4) | Metal permet d'employer ces objets depuis plusieurs fils **sans les changer**. Lu le 2026-11-27 : `MTLFence` est déclaré `Sendable` par Apple ; les fiches `MTLResource`, `MTLBuffer` et `MTLTexture` ne disent rien des fils et ne sont pas `Sendable` ; aucune page d'Apple ne donne de règle par classe. **Ce qui manque** : une phrase d'Apple sur l'emploi concurrent d'une ressource sans la changer (non vérifiée ; lots `metal-pont-L1`, `metal-pont-L2`) | `non vérifiée` — depuis les workers, seulement des messages qui ne changent pas l'objet ; un message qui le change part avant la publication (`Arc::get_mut`) ou après le retrait (`Arc::try_unwrap`), sinon il est refusé (`gpu.object_shared`) : le type prouve qu'il n'est pas partagé à ce moment ; ce que le lot lit chez Apple : l'emploi concurrent sans changement, et si un message qui change l'objet pendant qu'un encodeur d'un autre fil l'emploie est permis (tant que ce n'est pas lu, il est refusé) ; sanitiseur de fils et modèle d'entrelacements | frontière | fil | §10, les `unsafe` de structure ; invariant 5 |
| P172 | structure : tas (`HeapCreator`) (M) `Send` | un tas employé par un fil à la fois (la fiche `MTLHeap`, lue le 2026-11-27, ne dit rien des fils et le tas n'est pas `Sendable` ; ce design ne le partage jamais, il le passe de main en main, ce qui ne demande que `Send`) | `possession` — le tas n'est pas dans la table et aucun worker ne le nomme ; il passe de main en main (création, résidence au point de service, `HeapCreator` pour les placements, retrait), chaque passage un déplacement : deux fils ne le tiennent jamais en même temps | frontière | fil | §10, les `unsafe` de structure |
| P173 | structure : lot natif (M) `Send` — command buffer, encodeur ouvert, descripteurs de passe et d'attache du lot, command buffer d'attente de Metal 3 (amendement 2, ligne 15) | « un seul fil du processeur peut accéder à un command buffer à la fois » (guide de programmation de Metal, lu) ; Metal 4 : chaque command buffer s'encode sur son propre fil (*Understanding the Metal 4 core API*, lu le 2026-11-27) | `possession` — le lot est possédé par un worker, puis par `SubmitTask` ; il n'est pas `Sync` | frontière | fil | §10, les `unsafe` de structure ; P69 |
| P174 | structure : allocateur de commandes de Metal 4 `Send` | un allocateur employé par un fil à la fois. Lu le 2026-11-27 : un allocateur sert « un command buffer à la fois », et ne se remet à zéro que ses command buffers finis (*Understanding the Metal 4 core API*, fiche `reset()`) ; **ce qui manque** : une règle d'Apple sur le passage d'un fil à l'autre (la fiche n'en dit rien, et l'allocateur n'est pas `Sendable`) | `non vérifiée` — `WorkerLocal` et réservoirs, par possession, un fil à la fois | frontière | fil | §10, les `unsafe` de structure ; P37 |
| P175 | structure : ensemble de résidence (M) `Send` | « méthodes pas sûres entre fils » (A13, lu) | `possession` — changé seulement par `service`, à appelant unique (P29) | frontière | fil | §10, les `unsafe` de structure ; P29 |
| P176 | structure : bloc de notification (`RcBlock`) `Send` | « les blocs sûrs entre fils ne sont pas encore représentables » dans `block2` (docs.rs, lu) ; le bloc est appelé sur la file de distribution de l'écouteur | `possession` — possédé par le seul fil de veille, qui arme les notifications (§3.11) ; rien ne le partage par référence, donc pas de `Sync` ; fermeture bornée `Send + Sync + 'static` à la construction ; détruit une fois, après l'arrêt de l'écouteur et la dernière notification (P81) ; **amendement 8, ligne 4** : le bloc se déplace **deux fois**, chaque fois par possession, un fil à la fois : de l'ouverture au fil de veille, puis, à la mort du veilleur, du fil de veille au fil qui détruit l'appareil (par la case de retour du veilleur, sous son verrou, hors image), qui le rend après l'attente unique de F3 ou le garde ; pendant que le veilleur le tient, Metal appelle le bloc sur la file de l'écouteur par **sa propre référence** (la copie que `notifyListener` en garde : le compte d'un bloc est atomique), jamais par la nôtre ; la fermeture est `Send + Sync`, d'où `Send` seul, toujours sans `Sync` | frontière | fil ; durée de vie | §10, les `unsafe` de structure ; §3.11 |
| P177 | structure : couche d'affichage et ses images (M) `Send` | les appels de la couche qui ne sont pas sur le fil principal, faits depuis le fil de présentation. Lu le 2026-11-27 : `CAMetalLayer` est déclarée `Sendable` par Apple et n'est pas `@MainActor` (fiche lue) : **la couche peut passer d'un fil à l'autre** ; `nextDrawable` attend jusqu'à une seconde quand toutes les images sont prises, puis rend nul (fiche lue), et la couche demande une réserve de libération autour du rendu (P181). **Ce qui manque** : une règle d'Apple pour l'image à présenter (`CAMetalDrawable`, dont la fiche ne dit rien des fils) employée sur un autre fil que celui qui l'a prise | `non vérifiée` (l'image seule) — la surface n'est pas `Sync` ; le fil principal par le marqueur (P154) ; l'image passe du fil de présentation à `SubmitTask` par possession, un fil à la fois (amendement 2, ligne 17). **Amendement 3, ligne 7** : la vue fille n'est plus dans la surface (table du fil principal) ; la surface garde la couche, pour `nextDrawable` et la présentation depuis le fil de présentation (chemin sans lien), d'où la marque, qui reste : `objc2-quartz-core` 0.3.2 marque `CAMetalLayer` ni `Send` ni `Sync` (fiche docs.rs, lue le 2026-11-28), la marque repose sur la déclaration `Sendable` d'Apple ; tout passer par le fil principal coûterait un aller-retour et une attente possible de `nextDrawable` par image, écarté ; l'image donnée par le lien passe du fil principal au fil de présentation par le puits, sous la même marque ; **amendement 5, ligne 13** : après la valeur de son lot, l'image revient à sa surface par une file sans verrou (une `ArrayQueue` de `maximumDrawableCount` places, réservée à `create_surface`), une possession à la fois, et le fil de présentation la garde jusqu'à son heure (P149) | frontière | fil | §10, les `unsafe` de structure ; §3.20 |
| P178 | structure : interfaces de Direct3D 12 non marquées par `windows` | ressources et pipelines employés depuis plusieurs fils, listes et allocateurs un fil à la fois (règles non relues, lot `d3d12-pont-L1`) | `non vérifiée` — même discipline que P171 à P174 | frontière | fil | §10, les `unsafe` de structure |
| P179 | structure : tables d'arguments de Metal 4 `Send` | une table employée par un fil à la fois (la fiche `MTL4ArgumentTable`, lue le 2026-11-27, ne dit rien des fils et la table n'est pas `Sendable` ; **ce qui manque** : la règle du passage d'un fil à l'autre ; lot `metal-pont-L2`, qui crée les tables, amendement 2, ligne 15) | `non vérifiée` — une table par genre d'encodeur et par worker, dans `WorkerLocal`, par possession | frontière | fil | §10, les `unsafe` de structure |
| P180 | F7, F16, F20 (M) résidence | une ressource n'est nommée par un lot, ni écrite dans une case, qu'une fois dans un ensemble de résidence validé (M : ajouts et retraits sans effet avant `commit()`, ensembles de la file attachés au command buffer à sa validation, ressource d'un tas résident résidente avec lui, fiche `MTLResidencySet`, lue le 2026-11-27) | `contrôle` — bit « prête » du mot d'état de la case, levé par `fetch_or` au point de service après la validation, testé dans la lecture du mot d'état que la lecture de la table fait déjà (aucune lecture de plus) ; une ressource placée dans un tas résident est prête à sa création ; avant : commande sautée et dite (`gpu.not_resident_yet`) ; la case d'une vue sur une ressource pas encore prête est réservée et écrite par le point de service après la validation (§3.8 ; amendement 2, ligne 11) ; une case jamais servie tient la vue neutre, posée à l'ouverture ; l'état se lit par F11 `is_ready`, et le point de service demande l'image suivante (`ImageRequestHandle::request_all` de `frame.md`, au plus une fois par point de service, rien sans poignée ; amendement 3, ligne 5) ; essais `view_case_waits_for_residency`, `own_allocation_is_named_from_the_next_image`, `readiness_requests_the_next_image` ; limite dite, question 12 du §13.4 ; **amendement 5, ligne 11** : sous Metal 4, l'ensemble de résidence de la couche (`CAMetalLayer.residencySet`, sûr dans `objc2-quartz-core`, lu) est posé sur chaque file à `create_surface`, pour que la copie nomme une image résidente ; à la fin de la surface, il sort des files par la file de retrait, quand la dernière valeur qui a employé une image de la couche est atteinte ; après F3, directement (P194) (le retirer plus tôt, un lot en vol : non vérifié, voie prudente) ; **amendement 8, lignes 8 et 9** : entre dans l'ensemble tout objet publié dont la case le tient encore, vivant ou déjà en retrait, et le bit « prête » n'est levé que sur ce qui est entré ; un mot en retrait garde son bit ; une vue de tampon ne se crée que sur un tampon prêt (`gpu.not_resident_yet` sinon), et la case vide d'une vue de tampon tient l'adresse du tampon neutre | frontière | durée de vie ; ce que fait la carte | §3.8 « sous Metal, une ressource n'est nommée qu'une fois résidente » |
| P181 | F1, F2, F8, F15, F16, F18, F21, F27 (M) objets à libérer plus tard | un objet rendu « à libérer plus tard » est rendu avant la fin de l'appel, et le fil a sa réserve (règle de mémoire d'Objective-C : seules les méthodes `alloc`, `new`, `copy`, `mutableCopy` donnent l'objet à l'appelant ; guide de Metal : command buffers et encodeurs rendus à libérer plus tard ; `CAMetalLayer` : réserve autour du rendu ; *Using Autorelease Pool Blocks* : un fil sans réserve accumule ; tous lus le 2026-11-27) | `frontière` — la frontière enveloppe **chaque appel de ses fonctions** qui fait un appel concerné (§3.11, la liste) dans `objc2::rc::autoreleasepool`, une réserve par appel de F15, F16, F18 et F21 sur le chemin d'une image, et reprend chaque objet gardé en `Retained` avant la sortie ; page de la réserve amorcée par la tâche d'amorçage de chaque worker, gardée ensuite d'après le code source d'`objc4` (lu, pas un contrat) ; allocations du système relevées par `bench/gpu-enregistrement` et `bench/gpu-soumission` ; coût : une ouverture et une fermeture par appel de ces fonctions, non mesuré ; essai `autoreleased_objects_end_with_their_call` (amendement 2, ligne 4) ; **amendement 5, ligne 11** : `display_link` et la fin d'une surface (`Drop`, l'accesseur `residencySet` compris) ouvrent leur réserve comme les autres appels de F21 | frontière | durée de vie (tout objet pris a une fin) | §3.11 « les objets que Metal rend à libérer plus tard » |
| P182 | F5, F6 (M) tas lâché par son créateur | un tas n'est pas rendu tant qu'une ressource placée dans ce tas vit ou que la carte peut la lire (M : qu'une ressource placée retienne son tas n'est écrit dans aucune page lue) | `contrôle` — la mort du `HeapCreator` ne rend pas le tas : il revient au point de service, rendu en deux temps à dépendants nuls et époque notée atteinte, après sa sortie de l'ensemble (P82) ; essai `heap_creator_dropped_in_flight_keeps_its_heap` (amendement 2, ligne 22) ; **amendement 5, ligne 2** : le retour passe par un canal borné de la bibliothèque standard (`sync_channel`, une place par tas permis, réservée à l'ouverture) : le `Drop` du créateur envoie par `try_send` sur tout fil, le point de service reçoit par `try_recv` ; `release_heap` consomme le créateur **sans rien envoyer** ; plein (impossible par la capacité, gardé par défense) : le tas est gardé jusqu'à la fin du processus et compté, jamais rendu trop tôt ; la réception, avec les tas encore dans le canal et ceux en cours de rendu en deux temps, fait partie de ce qu'un point de service lâché rend à l'appareil (P183), et le suivant finit leur rendu ; à F3, tout est vidé, puis rendu après l'attente unique, ou gardé et compté ; essai `released_heap_never_fills_the_way_back` | frontière | durée de vie ; objet nommé | §3.10 « un lot connaît sa réserve » |
| P183 | F11, F20 (M) point de service lâché | l'ensemble de résidence attaché aux files vit tant qu'un command buffer qui l'emploie peut être en vol (M : que les files le retiennent n'est écrit dans aucune page lue) | `possession` — la mort du point de service rend l'ensemble et ses listes à l'appareil, qui les redonne au point de service suivant et ne les rend qu'à F3, après l'attente unique ; essai `service_point_dropped_in_flight_keeps_the_set` (amendement 2, ligne 22) ; **amendement 5, ligne 3** : le point de service se prend par `BridgeDevice::take_service_point() -> Option<ServicePoint>` (rien si un autre vit) ; à sa mort, l'ensemble, ses listes, la réception du retour des tas et les tas en cours de rendu reviennent à l'appareil par une `ArrayQueue` d'une place (`crossbeam-queue`), sans perte ; le suivant les reprend | frontière | durée de vie | §3.10 « un lot connaît sa réserve » |
| P184 | F18 (M) attentes et signaux | l'événement qu'une attente ou un signal nomme vit jusqu'à la fin de l'attente ou du signal (M3 : jusqu'à l'amendement 6, les command buffers de la frontière étaient créés par `commandBufferWithUnretainedReferences`, qui « ne retient ni ne relâche aucune des ressources » qu'il emploie, l'application gardant une référence forte « jusqu'à ce qu'il ait fini sur la carte » ; depuis, ils sont à références retenues (`commandBuffer()`), qui tiennent « les objets dont il a besoin pour s'exécuter » (en-tête lu le 2026-11-29 ; l'événement parmi eux : interprété), et la possession ci-contre reste, la valeur atteinte précédant la fin du command buffer ; la fiche parle de ressources, et celle d'`encodeWaitForEvent(_:value:)` ne dit rien de la garde de l'événement ; M4 : un command buffer « ne crée pas de référence forte aux ressources » (*Understanding the Metal 4 core API*), et la fiche de `waitForEvent(_:value:)` de la file ne dit rien de la garde ; toutes lues le 2026-11-28 : qu'un événement soit retenu est **non écrit**, la ligne vaut sous Metal 3 et sous Metal 4) | `possession` — les seuls événements qu'une attente ou un signal peut nommer sont ceux des files de l'appareil (`NativeWait` ne porte qu'un rang de file de cet appareil, §4 ; le signal d'un lot est celui de sa file, P73 ; un compteur importé n'est jamais attendu par la carte, P145) ; ils sont possédés par l'appareil, rendus seulement après l'attente unique de F3, sinon gardés jusqu'à la fin du processus ; un lot lâché en vol n'en lâche aucun ; essai `device_dropped_with_work_in_flight_frees_nothing_early` (amendement 3, ligne 4, proposée par l'auteur de `metal-pont-L1`) | frontière | durée de vie | §3.11 « l'événement qu'une attente ou un signal nomme » |
| P185 | F21 `DisplayLinkControl` (M) | le lien qu'un réglage vise est vivant, c'est celui de la surface qui l'a créé, et le message part sur le fil principal (P154) | `contrôle` — le contrôle ne tient que le rang et la génération de l'entrée du lien dans la table du fil principal (`thread_local!`, aucune marque) ; fil vérifié par `objc2` d'abord (`gpu.not_main_thread`), puis génération comparée : surface détruite ou lien remplacé, refus `gpu.surface.link_ended`, sans message ; une surface lâchée hors du fil principal lève le drapeau « fini » de son entrée, et le premier appel de la frontière sur le fil principal invalide ce lien, retire la vue fille et rend l'entrée ; essais `display_link_control_needs_the_main_thread`, `display_link_control_ends_with_its_surface`, `display_link_control_survives_recreate`, `surface_dropped_off_main_thread_is_swept` (amendement 3, lignes 1 et 7) ; **amendement 5, ligne 10** : hors du fil principal, `Drop` demande aussi le balayage à la file principale (`dispatch2`, `exec_async`), et le délégué qui voit le drapeau met son lien en pause | appelant (le contrôle) | objet nommé ; fil ; durée de vie | §3.20 demande 2, « régler le lien sans prêter la surface » |
| P186 | structure : délégué du lien, classe mère et initialisation (M) — `#[unsafe(super(NSObject))]`, `msg_send![super(this), init]` | les invariants de la classe mère sont tenus (fiche `define_class!` d'`objc2` 0.6.5, lue le 2026-11-28 : « tout invariant que la classe mère peut avoir » est tenu) ; la classe mère existe et s'hérite ; l'initialisation de la classe mère est appelée une fois, ivars posées avant (même fiche) | `frontière` — `NSObject`, présent sur tous les systèmes d'Apple ; aucune méthode de la classe mère redéfinie, aucun `Drop` ; un seul constructeur, sur le fil principal (`MainThreadOnly` : l'allocation demande le marqueur), qui pose les ivars puis appelle `init` de la classe mère une fois ; nom par défaut de la macro, unique dans le processus ; essai `display_link_control_ends_with_its_surface` (création et fin du délégué) | frontière | création ; durée de vie | §10 « le délégué du lien d'affichage » ; §3.20 demande 2 |
| P187 | structure : délégué du lien, protocoles (M) — `unsafe impl NSObjectProtocol`, `unsafe impl CAMetalDisplayLinkDelegate` | toutes les méthodes requises du protocole sont réalisées et ses exigences tenues (fiche `define_class!`, lue) : `CAMetalDisplayLinkDelegate` n'a qu'une méthode, « requise », `metalDisplayLink(_:needsUpdate:)` (fiche `CAMetalDisplayLink`, lue le 2026-11-28) ; `NSObjectProtocol` est réalisé par `NSObject` | `frontière` — la seule méthode requise est réalisée (P188) ; rien n'est redéfini de `NSObjectProtocol` | frontière | sorte | §10 « le délégué du lien d'affichage » |
| P188 | structure : délégué du lien, signature (M) — `#[unsafe(method(metalDisplayLink:needsUpdate:))]` | les types Rust de la méthode sont exactement ceux qu'Objective-C passe (fiche `define_class!` : « aucun garde-fou » ; Apple : `- (void) metalDisplayLink:(CAMetalDisplayLink *) link needsUpdate:(CAMetalDisplayLinkUpdate *) update;`, fiche de la méthode, lue le 2026-11-28) | `frontière` — signature recopiée de la méthode du trait `CAMetalDisplayLinkDelegate` d'`objc2-quartz-core` 0.3.2, générée des en-têtes d'Apple : `fn(&self, link: &CAMetalDisplayLink, update: &CAMetalDisplayLinkUpdate)`, sans valeur rendue (fiche docs.rs, lue) ; qu'`objc2` compare lui-même cette signature à celle du protocole : non vérifié ; essai `display_link_delegate_allocates_nothing` (le délégué reçoit de vraies mises à jour) | frontière | sorte | §10 « le délégué du lien d'affichage » |
| P189 | structure : délégué du lien, fil et corps (M) | sur quel fil le système appelle la méthode, et ce que le corps peut y faire : Apple ne l'écrit pas (fiches de la méthode et d'`add(to:forMode:)`, lues : « quand la boucle est dans ce mode, le lien prévient son délégué », la boucle posée étant celle du fil principal) ; la mise à jour n'est ni `Send` ni `Sync` (`CAMetalDisplayLinkUpdate`, docs.rs, lue) | `type` — le corps ne touche que des ivars `Sync` (drapeau atomique, le puits, une `ArrayQueue` d'une place depuis l'amendement 8, ligne 1, `Sync` quand l'image est `Send` (avant, `SyncSender`, de même), fiche lue ; compte atomique ; depuis l'amendement 4, la poignée `std::thread::Thread` du fil de présentation, `Send` et `Sync`) et la mise à jour reçue, qu'il ne garde pas : il est sûr sur tout fil, et ne touche jamais la table du fil principal ; il ouvre sa réserve de libération (P181), lit le drapeau, prend l'image (marque P177) et ses heures, `try_send` ou compte, puis `unpark` le fil de présentation (un échange atomique et, s'il dort, un signal du sémaphore, sans allocation ni verrou : code source de la bibliothèque standard, `thread_parking/darwin.rs`, lu le 2026-11-28, pas un contrat) ; aucun code de l'appelant ; ni allocation (place du canal réservée à sa création, code source lu), ni verrou (pris seulement si un fil attend, jamais ici, code source lu, pas un contrat), ni attente ; le fil d'appel lui-même : **non vérifié** ; essais `display_link_delegate_allocates_nothing`, `display_link_wakes_the_present_thread` ; **amendement 5, ligne 10** : drapeau levé, il ne fait que mettre son lien en pause (`setPaused(true)`, sûr), puis rien | frontière | fil | §3.20 demande 2, « le délégué » |
| P190 | F12 `upload_slice` (M) — `slice::from_raw_parts_mut` sur le pointeur de `contents()` (amendement 5, ligne 4) | le pointeur est celui de la mémoire du tampon, non nul et valide sur toute sa longueur tant que le tampon vit (fiche `contents()` : « un pointeur vers la copie partagée des données », nul pour un tampon privé, lue le 2026-11-28 ; sa durée de validité n'y est pas écrite : non vérifiée, voie prudente : le tampon vit autant que l'anneau) ; la plage est dans le tampon ; deux tranches vivantes ne se recouvrent jamais ; les octets peuvent n'avoir jamais été écrits (la fiche ne dit rien du contenu de départ) | `contrôle` — le pointeur est lu une fois, à la création de l'anneau, par `contents()`, et gardé dans un `AtomicPtr<u8>` de l'anneau (écrit une fois, lu `Relaxed` à chaque tranche : aucune marque neuve : le tampon que l'anneau tient est sous la marque P171, amendement 7 ; aucun message par tranche) ; le tampon est d'un genre vu du processeur et marqué « anneau d'envoi » (F6 : pointeur non nul) ; la tranche se prend par **une comparaison-échange** sur la position de sa région, qui n'avance que si la tranche tient avant la fin de la région, sinon refus `gpu.upload_full` sans rien prendre ni rien avancer (amendement 6, ligne 4 (b) ; le texte de cette ligne accordé par l'amendement 7) ; une région ne s'ouvre que par `begin_region(&mut self, device, region, after)`, quand sa valeur est atteinte (P32) : aucune tranche d'un tour d'avant ne vit encore (l'emprunt `&self` des tranches l'interdit) ; la tranche est de `MaybeUninit<u8>` (aucune lecture d'octets non écrits n'est possible en Rust sûr) et emprunte l'anneau (P31) ; essais `upload_slices_never_overlap`, `upload_region_opens_only_after_its_value` | frontière | bornes ; durée de vie ; mémoire vue | §3.8 anneau d'envoi |
| P191 | F21 `configure` (M) — lecture des noms d'espaces de couleur, des `static` extérieurs de Core Graphics : `kCGColorSpaceExtendedLinearSRGB`, `kCGColorSpaceITUR_2100_PQ`, `kCGColorSpaceITUR_2100_HLG` sous macOS ; sous iOS, en plus, `kCGColorSpaceSRGB`, `kCGColorSpaceDisplayP3` et `kCGColorSpaceExtendedSRGB` (amendement 5, ligne 14) | la constante est définie par Core Graphics dès son chargement (`objc2-core-graphics` 0.3.2, `CGColorSpace.rs`, lu) | `frontière` — lue une fois par `configure`, hors image, rangée comme `NSRunLoopCommonModes` (P155) ; `CGColorSpace::with_name`, sûr, fait l'espace. **Sous macOS, sRGB, Display P3 et sRGB étendu viennent sans `unsafe`** de `NSColorSpace` (`sRGBColorSpace`, `displayP3ColorSpace`, `extendedSRGBColorSpace`, puis `CGColorSpace()`, sûrs, `objc2-app-kit` 0.3.2, `NSColorSpace.rs`, lu le 2026-11-28) ; restent les trois espaces que `NSColorSpace` n'a pas (sRGB linéaire étendu, PQ, HLG), et, sous iOS, où `objc2-app-kit` n'existe pas, les six | frontière | sorte | §3.20 formats et espaces |
| P192 | — (retirée par l'amendement 5, ligne 13, après son second contrôle : la marque `Send` d'un bloc des heures de présentation ; les heures se lisent par la voie sûre, P149) | — | `retirée` | — | — | — |
| P193 | — (retirée par l'amendement 5, ligne 13, après son second contrôle : l'appel `addPresentedHandler:`) | — | `retirée` | — | — | — |
| P194 | F3 et surfaces (amendement 5, ligne 6) | l'appareil natif n'est détruit qu'après ses enfants (V : une chaîne d'images est un enfant de l'appareil, détruite avant lui, règle de `vkDestroyDevice` non relue mot à mot ici, lot `vulkan-pont-L1` ; D : la chaîne d'échange retient l'appareil, non relue, lot `d3d12-pont-L1` ; M : la couche et les files posées par la surface sont retenues par leur compte de références) | `possession` — le cœur natif de l'appareil (l'appareil, ses files, ce que la surface emploie après F3) est possédé ensemble par l'appareil et ses surfaces vivantes (une possession partagée, comptée) ; F3 fait son attente unique, refuse toute soumission ensuite, rend ce que rien ne tient, et le dernier détenteur rend le cœur **sans rien attendre** ; après une perte, inchangé (gardé) ; essai `surface_outlives_its_device_without_waiting` ; après F3 : attente atteinte, la fin de la surface retire et rend directement ce que la file de retrait aurait rendu (ensemble de résidence de la couche, chaîne, sémaphores), sans attente ; délai dépassé ou perte : tout est gardé et compté ; sous Vulkan, le cœur comprend l'instance et le chargeur, que la surface native précède ; l'essai fait présenter la surface sous Metal 4 avant la fermeture (amendement 5, ligne 6, après son contrôle) | frontière | durée de vie | §3.10 « la destruction de l'appareil » |
| P195 | — (retirée par l'amendement 5, ligne 13, après son second contrôle : la lecture `NonNull::as_ref` de l'image passée au bloc) | — | `retirée` | — | — | — |
| P196 | F33 `create_xr_session` (V, D) — `Instance::create_session_with_guard`, non sûre (amendement 7, DEC-251) | les exigences de l'extension de liaison graphique d'OpenXR (V : `XR_KHR_vulkan_enable` ou `XR_KHR_vulkan_enable2` ; D : `XR_KHR_D3D12_enable`) : des poignées valides et vivantes, un appareil fait sur l'adaptateur que le runtime impose, aux versions et avec les extensions qu'il demande ; la crate écrit : « les exigences documentées par l'extension graphique doivent être respectées ; `info` doit porter des poignées valides, et certaines opérations doivent être synchronisées de l'extérieur » (fiche `Instance::create_session`, `openxr` 0.22.0, lue le 2026-11-29) | `non vérifiée` — les pages des deux extensions ne sont pas relues mot à mot (lots `vulkan-pont-xr`, `d3d12-pont-xr`) ; **d'ici là, F33 refuse par `gpu.path_blocked { capability: "xr_session" }` avant tout appel natif** : l'appel n'est atteignable par aucun chemin ; la ligne sort de la liste du verrou de chaque carte quand la page de son extension est lue, pas avant (retouches de l'amendement 7) ; ce que la frontière tient déjà : les poignées sont les siennes et vivent autant que la session (P198), l'appareil est ouvert avec les contraintes du runtime (`RuntimeConstraints`, F2), la synchronisation de la file est P197 ; essai `xr_session_refused_until_audited` | frontière | sorte ; création | §3.20 « la session d'un casque », points 2, 3 et 6 |
| P197 | F33 `XrFrameGate::begin` et `end`, F21 `acquire` et `present` d'une surface de runtime (V, D ; amendement 7) | la file que nomme la liaison est synchronisée de l'extérieur : `xrBeginFrame`, `xrEndFrame`, `xrAcquireSwapchainImage` et `xrReleaseSwapchainImage` peuvent y toucher, et le runtime n'y touche dans aucune autre fonction (V : page *XR_KHR_vulkan_enable — concurrency*, spécification OpenXR 1.1.65, lue le 2026-11-29 ; D : non lue) | `contrôle` — la liaison nomme la file principale ; ces quatre appels ne se font que sous le **jeton de soumission** de cette file (invariant 6), pris par un échange atomique comme une soumission, refus `gpu.queue_busy` sans rien faire s'il est tenu ; le flot d'images et les chaînes de la crate ne sortent pas de la frontière, et la session donnée au module `xr` est une enveloppe sans `create_swapchain`, parce que ces appels sont **sûrs** dans la crate (`Session::create_swapchain`, `Swapchain::acquire_image`, `release_image`, `FrameStream`, docs.rs, lus) : sortis tels quels, ils feraient une course sur la file atteignable par du code sûr ; **non vérifié** : la règle de Direct3D 12 (même voie, prudente), et qu'aucune voie sûre de la crate ne rende une session typée depuis ce que l'enveloppe expose (espaces, jeux d'actions) : lots `vulkan-pont-xr`, `d3d12-pont-xr` ; **retouches de l'amendement 7** : ces parts gardent la ligne dans la liste du verrou de chaque carte (§3.20, point 6), F33 reste bloquée d'ici leur lecture ; essai `xr_queue_calls_take_the_submission_token` | frontière | fil | §3.20 « la session d'un casque », point 4 ; invariant 6 |
| P198 | F33 `create_xr_session` (V, D ; amendement 7) | l'appareil natif (et, sous Vulkan, l'instance et le chargeur) survit à la session et à ses chaînes d'images | `possession` — une part du cœur natif de l'appareil (la possession partagée de P194) est mise dans la garde de `create_session_with_guard`, que la crate lâche **après** la destruction de la session (« la garde est lâchée après la destruction de la session, et peut servir à la sûreté », fiche, lue ; `SessionInner` : le corps de `Drop` détruit la session, puis ses champs sont lâchés, la garde en dernier, source de `openxr` 0.22.0 lu le 2026-11-29) ; chaque chaîne tient une copie de la session (P113) ; le dernier détenteur du cœur (l'appareil, une surface ou une session) le rend sans rien attendre ; l'ordre : images, chaînes, session, cœur (§3.20, point 5) ; essai `xr_session_keeps_its_device` | frontière | durée de vie | §3.20 « la session d'un casque », point 5 ; P194 |
| P199 | F33 `xr_adapter` (V) ; F1 et F2 sous la seule `XR_KHR_vulkan_enable2` (amendement 7) | `Instance::vulkan_graphics_device`, non sûre : l'instance Vulkan passée est valide, et, sous `XR_KHR_vulkan_enable2`, faite par `create_vulkan_instance` (fiche de la crate, lue) ; sous `XR_KHR_vulkan_enable2` seule, `create_vulkan_instance` et `create_vulkan_device`, non sûres : « voir `XR_KHR_vulkan_enable2` » (fiches de la crate, lues ; la page de l'extension n'est pas relue) | `non vérifiée` — l'instance passée est celle de F1, que la frontière tient vivante ; le reste n'est pas relu (lot `vulkan-pont-xr`) ; d'ici là bloquée comme P196 ; `XR_KHR_vulkan_enable` est préférée quand l'instance d'OpenXR l'a, parce qu'elle laisse la frontière créer seule son instance et son appareil avec les noms reçus (appels sûrs de la crate, `vulkan_legacy_instance_extensions` et `vulkan_legacy_device_extensions`) ; D : aucun appel non sûr (l'adaptateur vient des exigences, lues par un appel sûr) | frontière | sorte ; création | §3.20 « la session d'un casque », point 2 |
| P200 | F21 `present` d'une surface de runtime (V, D ; amendement 7) | à `xrReleaseSwapchainImage`, l'image est dans une disposition compatible avec celle d'une cible de couleur (ou de profondeur) et possédée par la file de la liaison ; sinon « le runtime peut avoir un comportement indéfini » (V : page *XR_KHR_vulkan_enable — swapchain image state*, lue le 2026-11-29 ; D : états attendus non lus) | `contrôle` — `present` fait passer l'image à cette disposition sur la file principale, qui est la file de la liaison, par la chaîne des dispositions (§3.9), avant `release_image` sous le même jeton (P197) ; l'image n'est employée par une autre famille de files qu'avec la paire d'un transfert de propriété (P140) ; D : non vérifiée sur ce point (lot `d3d12-pont-xr`), et la ligne reste dans la liste du verrou de Direct3D 12 d'ici là : F33 n'y est pas atteignable (retouches de l'amendement 7) ; essai `xr_image_released_in_the_expected_layout` | frontière | sorte | §3.20 « la session d'un casque », point 4 ; §3.9 |
| P201 | F33 `create_xr_session` (D ; retouches de l'amendement 7) — reprise d'une image du runtime, `from_raw_borrowed` de `windows`, non sûre | chaque image que la crate `openxr` rend (`*mut ID3D12Resource`, `src/graphics/d3d.rs` de `openxr` 0.22.0, lu le 2026-11-29) est une ressource de Direct3D 12 vivante tant que sa chaîne vit, faite sur l'appareil de la liaison | `non vérifiée` — la frontière reprend le pointeur par emprunt, puis prend sa propre copie comptée (une référence de plus sur l'objet COM), rangée dans la table comme une image de runtime que la frontière ne détruit pas (P113) ; ce que la page de `XR_KHR_D3D12_enable` dit de la vie et de l'appareil de ces images n'est pas relu (lot `d3d12-pont-xr`) ; d'ici là, dans la liste du verrou de Direct3D 12 : F33 refuse avant tout appel natif | frontière | sorte ; durée de vie | §3.20 « la session d'un casque », point 3 |
| P202 | F1 et F2 sous la seule `XR_KHR_vulkan_enable2` (V ; retouches de l'amendement 7) — le point d'entrée du chargeur Vulkan passé au runtime, conversion d'un type de pointeur de fonction à l'autre | le pointeur que `tracel-ash` donne (`get_instance_proc_addr` de son entrée chargée) et celui qu'attend `create_vulkan_instance` et `create_vulkan_device` (`VkGetInstanceProcAddr` d'`openxr-sys`, fiche lue) désignent la même fonction, de la même convention d'appel, aux arguments de même taille (une poignée répartie, un pointeur de nom), et le chargeur reste chargé tant que le runtime peut l'appeler | `non vérifiée` — **justifiée à part** (une conversion de pointeur de fonction est interdite hors justification) : une conversion annotée des deux types écrits en entier, leurs tailles comparées à la compilation ; si le lot trouve une fonction de passage de la signature d'`openxr-sys` appelable sans conversion, elle la remplace ; le chargeur est dans le cœur que la garde tient (P198) ; combien de temps le runtime garde ce pointeur n'est pas relu (page de `XR_KHR_vulkan_enable2`, lot `vulkan-pont-xr`) ; d'ici là, dans la liste du verrou de la voie `enable2` | frontière | sorte ; durée de vie | §3.20 « la session d'un casque », point 2 |
| P203 | F1 et F2 sous la seule `XR_KHR_vulkan_enable2` (V ; retouches de l'amendement 7) — `Instance::load` et `Device::load` de `tracel-ash`, non sûres | les poignées rendues par `create_vulkan_instance` et `create_vulkan_device` sont une instance et un appareil vivants, faits avec les extensions demandées, dont la frontière peut charger les tables de fonctions et qu'elle détruira elle-même | `non vérifiée` — les tables chargées sont rangées dans le cœur de l'appareil, comme celles de F1 et F2 sous `XR_KHR_vulkan_enable` (P194, P198) ; qui détruit l'instance et l'appareil faits par le runtime, et les extensions qu'il y ajoute, ne sont pas relus (page de `XR_KHR_vulkan_enable2`, lot `vulkan-pont-xr`) ; d'ici là, dans la liste du verrou de la voie `enable2` | frontière | sorte ; création | §3.20 « la session d'un casque », point 2 |
| P204 | F34 `compositor_adapter`, `create_compositor_session` (M ; retouches de l'amendement 7) — la couche reçue (`cp_layer_renderer_t`, pointeur brut) et les fonctions d'`objc2-compositor-services`, toutes `unsafe fn` | la couche reçue de la scène de `presentation.md` est vivante et valide pendant toute la vie de la surface (« must be a valid pointer », docs.rs de la crate, lu le 2026-11-29) ; elle n'est employée que par la frontière | `non vérifiée` — la frontière l'enveloppe dans `CompositorRenderer`, qu'elle seule fait et qui la tient ; la règle de vie de la couche (qui la retient, jusqu'à quand), et la façon dont une application en Rust la reçoit, ne sont pas lues (*Compositor Services*, lot `metal-pont-xr`, et `presentation.md`) ; d'ici là, F34 bloquée par son nom | appelant (scène), emprunté | durée de vie ; sorte | §3.20 « la session d'un casque », point 7 |
| P205 | F34 `CompositorFrameGate` (M ; retouches de l'amendement 7) — les appels de la boucle d'une image : image suivante, mise à jour, soumission, demande des images | un seul fil à la fois (« this function isn't safe to be called concurrently. Always ensure a single thread call this function at a time », en-tête de l'image des services de composition, SDK visionOS 27.2, lu le 2026-11-29) ; l'ordre de la boucle (prendre l'image, la mettre à jour, commencer la soumission, demander ses images, finir la soumission) ; une image annulée (aucune image à dessiner) n'est plus touchée (même en-tête) | `non vérifiée` — `CompositorFrameGate` n'est ni `Send` ni `Sync` (elle tient des pointeurs bruts, sans marque) et prend `&mut self` : elle vit sur le fil qui la crée, celui de la boucle d'images de `presentation.md` (§13.6), un appel à la fois, par le type ; aucune marque de structure n'est ajoutée ; l'ordre se tient par ses états ; ce que le guide d'Apple dit de l'ordre entier, et des états de la couche (en pause, invalidée), n'est pas relu (lot `metal-pont-xr`) ; d'ici là, F34 bloquée par son nom | frontière | fil ; sorte | §3.20 « la session d'un casque », point 7 |
| P206 | F34 et F21 `acquire` et `present` d'une surface de la couche (M ; retouches de l'amendement 7) — les textures de l'image et la présentation | les textures de couleur et de profondeur d'une image (`cp_drawable_get_color_texture`, `cp_drawable_get_depth_texture`, indice sous `cp_drawable_get_texture_count`, en-tête des images des services de composition, lu) sont faites par l'appareil de la couche ; Metal 3 : la présentation s'encode dans le command buffer avant sa validation (« if the command buffer is already committed, this function aborts your app ») ; Metal 4 : après la validation « to the layer queue » (`cp_drawable_mtl4_encode_present`, lu) | `non vérifiée` — la frontière inscrit les textures dans la table à `acquire` et les retire avant la fin de la soumission de leur image ; l'appareil ouvert est celui de la couche (adaptateur imposé) ; sous Metal 4, sa file principale est celle de la couche ; **non lus** : combien de temps une texture reste valide après la fin de la soumission, et si la file de la couche peut être adoptée comme file principale à l'ouverture (sinon : la file principale soumet, et la file de la couche ne reçoit que la validation finale ; à trancher par le lot, par amendement) ; l'image de la couche (un pointeur brut) reste dans `CompositorFrameGate`, et la surface ne reçoit que les textures inscrites : si le lot a besoin d'une marque `Send` pour la faire passer à un autre fil, c'est une ligne de structure de plus, par amendement ; lot `metal-pont-xr` ; d'ici là, F34 bloquée par son nom | frontière | durée de vie ; sorte | §3.20 « la session d'un casque », point 7 ; §3.9 |
| P207 | toutes les fonctions sous Metal, chaque message natif (M ; retouches de l'amendement 7 ; ce n'est pas un `unsafe` de structure) | chaque message, classe ou fonction native envoyé existe sur chacun des systèmes où la ligne qui l'envoie est compilée (macOS, iOS et iPadOS, tvOS, visionOS) : un message inconnu de l'objet arrête le programme | `non vérifiée` — tenue par la frontière : un message propre à un système est sous la condition de compilation de ce système, avec la valeur dite ailleurs (les trois faits `isLowPower`, `isRemovable`, `isHeadless` : macOS seul, `false` ailleurs, §3.6) ; la liaison ne porte pas la disponibilité (source d'`objc2-metal` 0.3.2, lue), le compilateur ne la tient pas, et aucun essai ne tourne sous iOS, tvOS ni visionOS : **la relecture message par message** de chaque lot d'une frontière d'Apple, contre les en-têtes des SDK, la vérifie, et la conformité contrôle sa liste (règle de l'annexe du §10) ; non vérifiée d'ici la relecture de tous les messages de `metal-pont-L1` | frontière | sorte | annexe du §10, la règle des messages natifs ; §3.6 |

**Les comptes** (après la relecture contre la table de recoupement, refaits par l'amendement 5,
après son second contrôle, puis par l'amendement 7 et ses retouches, puis par l'amendement 8, par
un script qui lit la colonne « statut » de chaque ligne ; l'amendement 8 n'ajoute ni fonction, ni
ligne, ni `unsafe` : il précise P72, P112, P176, P180 et P189, et F13 nomme deux appels de plus,
`readback_slot` et `readback_slot_in`, sans appel natif, donc sans ligne) : 34 fonctions, 207 lignes, dont 204 préconditions et 3 lignes
retirées
(P192, P193, P195 : le bloc des heures de présentation, remplacé par la voie sûre, P149 ; la
numérotation est gardée). Treize `unsafe` de structure : P171 à P179, les marques `Send` et `Sync`,
et P186 à P189, le délégué du lien d'affichage ; les `unsafe` neufs de l'amendement 5 sont rangés
sous la fonction dont ils sont la précondition : P190, F12 ; P191, F21 (P194, F3, n'a pas
d'`unsafe`). P180, la résidence sous Metal, P181, les objets à libérer plus tard, P182, le tas
lâché par son créateur, et P183, le point de service lâché, viennent de l'amendement 2 ; P184,
l'événement qu'une attente ou un signal nomme, P185, le contrôle du lien d'affichage, et P186 à P189,
de l'amendement 3 ; P190, P191 et P194, de l'amendement 5 ; P196 à P200, la session d'un casque
(F33 et la surface d'un runtime), de l'amendement 7, qui fait aussi passer P113 à la possession ;
P201 à P203 (les `unsafe` de la voie du casque sous Direct3D 12 et sous `XR_KHR_vulkan_enable2`)
et P204 à P206 (F34, les services de composition), et P207 (chaque message natif existe sur
les systèmes où il est compilé), de ses retouches.
- **35** tenues par le compilateur : 13 par le type (P189 en plus), 22 par la possession (P183,
  puis P184, puis P194, puis P113 et P198 en plus) ;
- **32** tenues par la frontière, qui calcule elle-même la valeur contrainte (P181, puis P186 à
  P188, puis P191 en plus ; P84 passe au contrôle) ;
- **106** tenues par un contrôle de la frontière (P170, l'attache de la couche, lue, P180 et P182
  en plus, puis P185, puis P190 et P84, puis P197 et P200), toujours actif (dont P102, dont la limite d'un
  fichier forgé exprès est déclarée, DEC-241) ; chacune renvoie, dans sa
  dernière colonne, à la section ou à la ligne de la table par classes qui écrit ce contrôle et
  son coût ;
- **0** tenue seulement en développement : P58, la barrière d'étages, est tenue par le contrôle
  des accès déclarés (DEC-241) ;
- **5** non tenues en production : P168, l'alias sans coupure `Alias` (§3.9), et quatre de la
  classe « ce que fait la carte », limite connue du mainteneur à la validation (DEC-241) : P16 (un shader qui lit un indice périmé pendant la mise à jour de sa case), P47
  et P50 (le contenu des tampons et des arguments que le GPU lit), P144 (l'indice du niveau 2,
  borné par notre noyau, mais qu'un autre shader pourrait récrire). P18 n'en est plus : les
  artefacts sont scellés (§3.14) ;
- **24** non vérifiées, chacune avec le lot qui la lira et, pour Apple, ce qui manque après la
  lecture du 2026-11-27 (P196 et P199, la création d'une session de casque, `vulkan-pont-xr` et
  `d3d12-pont-xr`, dont la fonction reste bloquée d'ici là ; P113 n'en est plus ; par les
  retouches de l'amendement 7, P201, P202 et P203, mêmes lots, et P204, P205 et P206,
  `metal-pont-xr`, toutes dans la liste du verrou de leur carte, et P207, la relecture message par
  message des frontières d'Apple, `metal-pont-L1`) : P36 (la mémoire projetée après une
  perte, lots `*-L4`), P88 (le fil qu'impose le système pour la surface, Vulkan et Direct3D 12 : lots `*-L1` et
  `presentation.md` ; Metal, lu), P91 (la validité d'une poignée importée, `gpu-L9` et lots `*-L4`), P109
  (les marqueurs de faible latence, lot de `presentation.md`), P146 (la validité d'un compteur importé, `gpu-L9` et lots `*-L4`), P148 (les transferts de la
  surface partagée et la confiance entre les deux processus, `gpu-L9` et `vulkan-L4`), P157 (l'image
  du lien d'affichage non présentée, `metal-L1`), P161 (la chaîne de composition, `d3d12-L4`), P165
  (la libération d'une image sans présentation, `vulkan-L4`), P167 (la boîte aux lettres, lots
  `*-L2`), P171, P174 et P177 (les règles de fil d'Apple pour les ressources employées sans
  changement, le passage d'un allocateur de Metal 4 d'un fil à l'autre, et l'image à présenter :
  aucune page d'Apple ne les écrit ; `metal-pont-L1` et `metal-L1`), P178 (les marques de
  `windows`, `d3d12-pont-L1`), P179 (les tables d'arguments de Metal 4, `metal-pont-L2`). P170
  n'en est plus : la procédure d'attache est lue (amendement 2, ligne 17). Onze lignes tenues
  autrement gardent une part non vérifiée, dite dans leur texte (les huit d'avant l'amendement 7 : sept sous Metal, et P194, sous Vulkan et Direct3D 12) : P7 (ce que rend la
  création d'un tas trop grand), P139 (l'étage des attaches d'une passe de rendu), et, depuis
  l'amendement 3, P155 (les bornes de la plage de cadences, qu'aucune fiche lue n'écrit), P184
  (qu'un command buffer ou une file retienne l'événement, que les fiches n'écrivent pas : la
  possession le rend sans objet) et P189 (le fil où le système appelle le délégué, qu'Apple
  n'écrit pas : le type rend le corps sûr sur tout fil), et, de l'amendement 5, P180 (le retrait
  de l'ensemble de résidence de la couche pendant qu'un lot est en vol), P190 (la durée de
  validité du pointeur de `contents()`) et P194 (les règles de destruction de Vulkan et de
  Direct3D 12, non relues mot à mot), et, de l'amendement 7, P113 (les images après la destruction
  de leur chaîne), P197 (la règle de Direct3D 12, et qu'aucune voie sûre de la crate `openxr` ne
  rende une session typée depuis l'enveloppe) et P200 (les états attendus sous Direct3D 12) : onze
  lignes en tout ;
  P139 repose en plus sur une lecture interprétée de la page d'Apple (« relevant »), avec sa voie
  prudente ;
- **2** sans objet : P61 (sauter un transfert de propriété n'est pas un appel invalide, d'après
  la spécification lue) et P106 (sans graphes de travail, aucun appel natif).

Les lignes tenues par un contrôle qui s'appuient sur une règle non relue mot à mot aujourd'hui
le disent dans leur texte (« non relue », avec le lot qui la relira).

**Les valeurs fournies par l'appelant que l'API contraint** (colonne « Valeur de »), qui ont
fait naître la classe neuve de la table : P7, P10, P19, P45, P48, P53, P74, P111. Chacune est
comparée à la limite lue ou à la constante imposée, sauf P7 sous Metal, où aucune limite de
tas n'est lue (amendement 2). La plus contrainte de toutes, la valeur
signalée (P73), ne vient plus de l'appelant ; la taille de la destination d'une compaction
(P125) non plus.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Encoder directement dans les command buffers natifs**, sans bande | aucune écriture intermédiaire | il faudrait un objet natif dans chaque tâche de rendu, des appels virtuels par commande au travers de la frontière entre crates, et l'on perdrait : l'encodage gardé d'une image à l'autre, le vérificateur rejoué sur Metal, la passe et les ressources nommées dans un rapport de panne, la fonction unique à écrire pour une console. **Non fermé** : `bench/gpu-enregistrement` compare ; si l'encodage direct gagne au-delà du bruit, des passes « directes » s'ajoutent derrière la même API (§3.10) |
| **Un fil d'encodage et un fil de soumission dédiés** | familier ; découple le rendu de l'API | un fil de plus par étage, des rendez-vous, des listes « non parallélisables » ; avec un rendu piloté par le GPU, l'encodage est court et se répartit sur les workers ; la soumission tient dans un nœud exclusif |
| **Interroger les compteurs au réveil du conducteur**, sans fil de veille | aucun fil | une lecture prête et une place d'image en vol libérée attendraient le prochain réveil ; une panne ne se verrait pas quand le conducteur dort longtemps |
| **Les rappels de fin de command buffer** | pas de fil à nous | Metal : un bloc neuf copié à chaque command buffer (une allocation par soumission, hors de notre compte), et le travail sur un fil qui n'est pas à nous ; Vulkan : aucun rappel. La notification d'un événement partagé, elle, est retenue sous Metal (§3.11) : un bloc fait une fois par file, qui ne fait que réveiller notre fil |
| **Suivre l'état de chaque ressource dans la couche** | sûr, simple pour l'appelant | coût par commande et par ressource sur le chemin chaud ; l'étude Blade le montre plus lent ; le render graph sait déjà tout (T-GPU-9) ; le suivi reste, en développement, dans le vérificateur |
| **Le suivi des dangers du pilote sous Metal 3** | rien à écrire | il n'existe plus sous Metal 4 (§3.2 P-8) ; un code juste grâce au pilote Metal serait faux ailleurs (RHI-F2) ; son coût se mesure quand même (B-GPU-2) |
| **Copier le tas de descripteurs à chaque mise à jour** | une table jamais écrite pendant son usage | une case n'est réécrite que libre (retrait au compteur) : la copie ne protège de rien et coûte |
| **Une table de liaison par encodeur, ou des jeux de descripteurs par passe** | proche des API d'avant | contraire à R1 et à D7 : un shader de tri qui choisit ses dessins ne doit rien lier |
| **`wgpu` comme couche** | sûre, trois API | §10 : elle choisit à notre place ce que ce design doit choisir ; la stack la réserve à l'export |
| **`gpu-allocator` pour la mémoire** | MIT OR Apache-2.0, Vulkan, D3D12, Metal | ni placement pour l'alias, ni classes de tas de Direct3D 12 au palier 1 gérées comme nous en avons besoin, ni une console ; nous écrivons un sous-allocateur commun aux trois et à la console ; `gpu-allocator` sert d'étalon (`bench/prep-gpu-sous-allocation`) |
| **Images alternées sur deux GPU** | plus d'images sur deux cartes | latence et reconstruction temporelle s'y opposent ; aucun moteur récent ne l'entretient (T-NON-8, DEC-158) |
| **Graphes de travail au cœur du moteur** | gain annoncé sur une carte | non portables (T-NON-8) ; module éteint, niveau 1 d'abord |
| **Arrêter le processus à la perte de l'appareil** | ce que fait le moteur étudié hors mobile | le rapport ne suffit pas au joueur : la réouverture du module garde le jeu en vie, bornée (§3.21) |
| **Acquérir l'image à présenter pendant l'encodage natif** | une copie de moins | sous Metal, l'acquisition attend : elle gèlerait l'encodage (CL-5) ; l'image de sortie du moteur la sort du rendu ; le chemin direct reste là où l'acquisition n'attend pas |
| **Un backend par plateforme qui réécrit la sous-allocation, les tables, le retrait** | chaque API « à sa façon » | trois codes à valider au lieu d'un (RHI-F12) ; la console devrait tout réécrire ; ici, un backend n'encode que des bandes et crée des objets |
| **Une option Cargo par réalisation** | choisir les réalisations à la compilation | une option doit compiler sur les trois systèmes (DEC-117) ; la cible suffit (`cfg(target_os)`) |
| **Regrouper les petites bandes par un nombre fixe de commandes par tâche** | simple, une seule valeur | un nombre fixe ignore le nombre de workers présents et le coût réel d'une bande (une coupure ou un bloc de données poussées pèse plus qu'un dessin) ; il faudrait une valeur par machine. Les blocs équilibrés sur le nombre de mots et sur le nombre de workers appliqué (`Scheduler::worker_counts()`) n'ont pas de constante, et leur seul plancher vient d'un banc (§3.10) |
| **Réencoder sous Metal les bandes gardées à chaque image** | aucun tampon indirect à tenir | Metal permet de réexécuter un tampon indirect encodé une fois (A8) : réencoder referait chaque image un travail que rien n'a changé (D16). Gardé seulement comme repli (`gpu.metal.kept_tape_icb = off`) si le banc le donne gagnant |
| **Laisser la frontière croire les tampons de retrait que lui passe `t3dd_gpu`** (`release(slot, stamps)`) | une vérification de moins | une fonction sûre de la frontière dépendrait alors de l'exactitude d'un autre crate : elle ne serait pas sûre. La frontière tient la preuve (époques, compteurs natifs), `t3dd_gpu` l'ordre ; rien n'est vérifié deux fois (§3.12) |
| **Une surface à durée de vie empruntée** (`GpuSurface<'w>`) | aucune possession partagée de la fenêtre | la durée de vie remonterait dans tout l'état de la présentation, qui vit aussi longtemps que la fenêtre, et forcerait des structures qui s'empruntent elles-mêmes ; la surface qui **possède** un objet gardant la fenêtre en vie donne la même garantie, vérifiée par le compilateur, sans durée de vie dans l'API (§3.20) |
| **Copier toute lecture du GPU dans une mémoire à nous** au moment où le compteur est atteint | aucun emprunt de mémoire visible du GPU | une copie par lecture, sur un fil qui devrait la faire ; l'emprunt borné de la case (§3.13) donne la même sûreté sans copie |
| **Sous Metal, attendre la file la plus ancienne et lire les autres au réveil** | une seule attente | une copie finie sur une autre file attendrait la fin de la file la plus ancienne, jusqu'au délai de panne ; gardé en repli à tranches bornées (`gpu.watch.metal_mode = slices`) |
| **Une table d'objets natifs sous verrou dans la frontière** | simple | l'encodage la lit pour chaque objet nommé, sur les workers de frame : un verrou y serait un verrou par commande ; la table réservée à l'ouverture, publiée par atomiques et libérée par époques, n'en a aucun (§10, invariant 5) |
| **Fixer une famille Apple minimale dans le design** | une règle de moins à lire | **retenu** par le mainteneur (DEC-241) : Apple7, macOS 15, iOS 18 ; constantes nommées du §9 |
| **Sous Metal 3, garder les command buffers sans références retenues et suivre la fin de chacun** (amendement 6) | aucune retenue par objet nommé à l'encodage | chaque command buffer validé porté jusqu'au point de service : une marque `Send` neuve, une file bornée de plus, une lecture même au repos ; un `unsafe` pour un gain non mesuré (DEC-086) ; il revient si `bench/gpu-soumission` montre que les retenues coûtent plus que le bruit (§3.12) |
| **Garder l'image la plus ancienne du lien quand le puits est plein** (le canal borné d'avant l'amendement 8) | aucune image remplacée sur le fil principal | l'image gardée a une échéance passée : une période d'écran de latence de plus à chaque retard du fil de présentation, le contraire du but du lien ; la remplacer coûte le même échange atomique et la même libération d'image (amendement 8, ligne 1) |
| **Un appel à la file par lot sous Metal 4**, ou par morceaux d'un tableau sur la pile | aucun tableau à tenir | N − 1 appels de plus par envoi ; Apple exige un seul appel pour les command buffers d'une passe recousue (fiche `MTL4RenderEncoderOptions`) ; un tableau sur la pile a une taille fixe, qui couperait une suite recousue plus longue et serait une valeur en dur ; un tableau de pointeurs tenu par la file demanderait une marque `Send` neuve, refusée (DEC-083) ; un tableau alloué par envoi alloue pendant l'image (amendement 8, ligne 5) |
| **Garder une place d'anneau de lecture par case de la table des objets**, en sautant les places vides | aucune table de plus | 16 octets par case (17 Mo pour un million de cases) pour une poignée d'anneaux, et un parcours qui grandit avec la table et non avec les anneaux ; le rang propre d'un anneau et le compte des abandons ramènent le point de service au repos à une lecture (amendement 8, ligne 6) |
| **Mettre en attente la case d'une vue de tampon**, comme celle d'une texture, avec un tampon neutre | la vue se crée tout de suite | un shader lit un tampon par son adresse jusqu'à la taille du vrai tampon, qu'aucun tampon neutre ne peut avoir pour tout tampon : une lecture hors du tampon neutre pendant l'attente ; le refus coûte un point de service à l'appelant, le délai qu'il a déjà pour nommer le tampon (amendement 8, ligne 9) |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-2 zéro allocation | allocateur qui compte, après l'amorçage des workers (le premier `load()` d'`arc-swap` de chaque fil, §10 invariant 5), fenêtre d'images en régime : enregistrer, encoder, soumettre, veiller, lire, retirer | `tape_records_without_allocation`, `submission_without_allocation`, `retire_without_allocation` (backend de référence et Metal) | 0 |
| C-3 zéro pipeline après le chargement | compteur `created_after_load` après `mark_loading_done` | test bloquant `no_pipeline_created_after_load` ; `bench/pipelines-chargement` | 0 |
| C-5 scène immobile, côté GPU | aucune entrée, aucun mouvement, présentation qui ne redessine pas ; puis présentation à la cadence de l'écran | `bench/scene-immobile-gpu` | **fixé par le mainteneur** (DEC-241, règle 05, C-5, question 7 du §13.4) : sans redessin, 0 soumission, 0 réveil du fil de veille, 0 µs de GPU par seconde ; avec redessin à la cadence de l'écran, au plus une soumission par image présentée et un temps GPU ≤ 2 % de la période (la copie de sortie) |
| C-6, C-7 | à `presentation.md` ; la couche fournit horodatages et comptes | `bench/pacing`, `bench/latence` | — |
| C-1 | build incrémental après une ligne changée dans `t3dd_gpu_metal` | mesure « crate feuille » | < 5 s |
| C-8, C-9 | parité des commandes `gpu.*` et `offload.*` ; couverture des réglages | tests du socle | 100 % |
| C-10 (sa part) | coût processeur d'une image, tuiles, barrières | `bench/gpu-enregistrement`, B-GPU-2, B-GPU-4 | publié ; le plancher de C-10 se lit en P3 |

**Bancs de cette couche** (les numéros B-GPU sont ceux de l'étude GPU §6). Un banc
préparatoire ne peut pas contenir d'`unsafe` : ceux qui appellent une API non sûre se jouent
**sur les crates-frontière**, donc après leurs lots, comme bancs annoncés.

| Banc | Mesure | Décide | Machine |
|------|--------|--------|---------|
| `bench/gpu-enregistrement` (annoncé) | ns par commande enregistrée et encodée ; bande contre encodage direct ; 1, 4 et tous les workers ; Metal 4 contre Metal 3 ; coût fixe d'un command buffer natif et coût d'un mot, par API ; image dont toutes les bandes sont gardées, avec et sans tampons indirects réexécutés ; amendement 2 : la réserve de libération par appel de la frontière contre par appel natif, et les allocations du système relevées par l'outil d'Apple sur une fenêtre d'images en régime | Q-2, `gpu.metal.api`, `gpu.tape.*`, `gpu.encode.min_block_words`, `gpu.metal.kept_tape_icb` | M2 Max |
| `bench/gpu-soumission` (annoncé) | temps processeur d'une soumission de 1 à 200 bandes ; sous Metal, retard de réveil d'une file qui n'est pas la plus ancienne et allocations du système par notification posée (outil d'Apple), modes `notify` et `slices` ; amendement 2 : sous Metal 3, le coût d'un envoi avec son command buffer d'attente contre sans attente ; la réserve de libération de la soumission ; le parcours de la chaîne des cases de lecture ; les allocations du système sur une fenêtre d'images en régime ; amendement 6 : sous Metal 3, une image encodée et soumise par 1, 4 et tous les workers, avec des command buffers à références retenues contre sans (le second sans rendu d'objet, pour la mesure seulement), temps processeur et allocations du système, par nombre d'objets nommés directement | cible du §6, `gpu.watch.metal_mode`, `gpu.watch.metal_slice_us` ; le retour éventuel du suivi de la fin des command buffers de Metal 3 (§3.12) | M2 Max |
| `bench/scene-immobile-gpu` (annoncé) | scène immobile sans redessin puis présentée à la cadence de l'écran : soumissions, réveils du fil de veille, temps GPU par seconde | C-5 côté GPU, `gpu.metal.kept_tape_icb` | M2 Max |
| `bench/prep-gpu-liaison` (B-GPU-1, après `metal-pont-L1`) | écriture d'une case, ajout et retrait d'un tas dans un ensemble de résidence, lecture par indice ; amendement 2 : lecture de la table des objets avec le bit « prête » du mot d'état, validation de l'ensemble au point de service par nombre d'objets ajoutés et retirés | `gpu.table.*`, résidence | M2 Max ; Vulkan, D3D12 à venir |
| `bench/prep-gpu-barrieres` (B-GPU-2) | aucune coupure, par passe, par ressource ; suivi du pilote Metal 3 contre nos coupures | T-GPU-9, EX-15 | M2 Max |
| `bench/prep-gpu-files` (B-GPU-3) | deux files Metal 4 sur des paires de passes (bande passante contre calcul) | `gpu.queue.compute` sur Metal | M2 Max |
| `bench/prep-gpu-tuiles` (B-GPU-4) | passe à phases avec cibles sans mémoire contre passes séparées | T-GPU-8, C-10 | M2 Max |
| `bench/prep-gpu-alias` (B-GPU-5) et `bench/prep-gpu-sous-allocation` | placement avec alias contre ressources dédiées ; notre sous-allocateur contre `gpu-allocator` | `gpu.heap.*` | M2 Max |
| `bench/gpu-alias-controle` (annoncé, lot `metal-pont-L2` et ses pendants `vulkan-pont-L2`, `d3d12-pont-L2` ; DEC-253, retouches de l'amendement 7) | temps processeur par image du contrôle des accès déclarés, **profil du jeu livré**, avec la recherche des ressources de la même plage d'un tas (`gpu.validate.aliases` à `true`) contre sans elle (`false`), sur les mêmes listes d'accès écrites à la main : une image de transitoires placées en alias (plusieurs ressources par plage, une à quatre files), et une image sans alias ; temps du contrôle et temps total de la soumission | P168 et le défaut de `gpu.validate.aliases` : si l'écart est **dans le bruit** (la règle des bancs du dépôt, `dev.bench.noise_iqr_permille`), un amendement ferme la limite (P168 passe à `contrôle`, le défaut à `true`) ; sinon P168 reste `non tenue`, le défaut reste `false`, et le chiffre est publié au rapport (DEC-253) ; aucun seuil d'autre sorte | M2 Max ; Vulkan, Direct3D 12 quand une machine les mesure |
| `bench/prep-gpu-indirect` (B-GPU-6) | lot indirect de 10³ à 10⁶ objets : tampon indirect encodé par le GPU contre dessins indirects un à un, en Metal 4 et en Metal 3 (plages de 16 384 commandes) ; niveau 2 (un pipeline par commande) contre niveau 1 | T-GPU-11, T-GPU-12 sur Metal | M2 Max ; autres bloqués |
| `bench/prep-gpu-marqueurs` (B-GPU-11) | coût des marqueurs de passe et des aides d'API ; rapport sur une panne provoquée | `gpu.diag.*` | M2 Max |
| `bench/gpu-sceau-shaders` (annoncé) | temps de chargement de N artefacts en P paquets avec et sans le sceau (P signatures, N empreintes), à 1 et à tous les workers de service ; latence ajoutée au rechargement à chaud d'un artefact | la forme du sceau (§3.14) ; la boucle d'un auteur de shaders | M2 Max |
| `bench/gpu-presentation-copie` (annoncé) | coût de l'entrée de l'image de sortie dans l'image acquise, à la résolution native : passe de rendu (couche en cible seule) contre copie (couche avec `framebufferOnly` faux, A12) ; amendement 2 : sous AppKit, couche dans la vue fille contre couche posée sur la vue reçue (composition, latence de présentation) | `gpu.surface.final_copy` | M2 Max |
| `bench/offload` (annoncé) | stabilité du temps d'image avec et sans travaux de fond ; hystérésis | `offload.*` | M2 Max |
| B-GPU-7, B-GPU-8 | pipelines et shaders | à `shaders-et-pipelines.md` | — |
| B-GPU-9 | graphe immobile | à `render-graph.md` | — |
| B-GPU-10 | second GPU | **bloqué** : exige deux GPU | — |
| B-GPU-12 | rayons | P3c, P10 | — |

**Essais.** Unitaires dans chaque crate ; le **jeu de conformité** (§3.23) joué par chaque
backend ; les profils de capacités simulés (DEC-142 : chaque chemin choisi par capacité a un
essai qui le prend, y compris le profil WebGPU et un appareil sans `drawIndirectCount`).

| Essai | Ce qu'il prouve |
|-------|-----------------|
| `gpu_off_costs_nothing` | module éteint : aucun fil, aucune allocation, aucun appel au backend |
| `adapter_below_floor_is_named` | un adaptateur sous le plancher est listé avec ce qui manque, jamais choisi |
| `capability_paths_follow_profiles` | chaque ligne de la table des chemins prend le bon chemin pour chaque profil simulé |
| `retired_resource_outlives_every_queue` | une ressource détruite n'est rendue qu'après chaque file (quatre réalisations) |
| `use_after_destroy_is_skipped` | une bande qui nomme une ressource retirée saute la commande et le dit |
| `table_update_needs_no_heap_copy` | écrire une case ne copie rien et ne touche aucune case en vol |
| `verifier_refuses_missing_cut_on_every_backend` | une coupure manquante est refusée sur Metal, Vulkan, Direct3D 12 et le backend de référence |
| `missing_cut_is_refused_in_production`, `cross_queue_access_without_wait_is_refused`, `write_after_reads_on_two_queues_waits_both`, `access_records_full_is_named`, `undeclared_direct_access_is_skipped`, `declared_access_check_allocates_nothing` | profil de jeu livré, chaque backend : une coupure oubliée ou fausse entre accès déclarés est refusée (`gpu.cut_missing`), un changement de file sans attente aussi ; une écriture après des lectures de deux files attend les deux ; une table d'enregistrements pleine refuse la création par son nom ; une commande qui nomme une ressource non déclarée est sautée ; le contrôle n'alloue rien (DEC-241) |
| `alias_without_cut_is_refused_when_checked`, `alias_check_allocates_nothing` (`metal-pont-L2` et ses pendants ; DEC-253, retouches de l'amendement 7) | `gpu.validate.aliases` à `true` : un accès à une ressource placée sur la plage d'une autre, après un accès de l'autre, sans coupure `Alias`, est refusé (`gpu.cut_missing`), et la même suite avec la coupure passe ; à `false`, la limite de P168 telle qu'elle est dite ; la recherche n'alloue rien ; listes d'accès écrites à la main, sans bande |
| `mac_with_intel_processor_is_refused_by_name` | un appareil Metal sans famille Apple (famille Mac2) est listé et refusé par son nom, jamais choisi (DEC-241) |
| `surface_moves_between_threads`, `apple_layer_calls_need_the_main_thread`, `display_link_drawable_is_held_when_not_presented`, `present_target_time_is_kept_or_said_estimated`, `rewrite_before_submit_refused_after_submission`, `vendor_sleep_refused_on_frame_workers` | les demandes de `presentation.md` (amendement 1) : la surface passe d'un fil à l'autre ; sans marqueur du fil principal, les appels de la couche Apple ne compilent pas ; une image du lien non présentée est tenue ; une heure visée non portée est dite estimée ; une réécriture après la soumission est refusée ; le sommeil d'un outil est refusé sur un worker de frame |
| `window_handle_of_another_kind_is_refused` | la frontière Metal refuse par son nom une poignée de fenêtre qui n'est ni AppKit (macOS) ni UIKit (iOS, iPadOS, tvOS, visionOS ; amendement 7), avant tout message ; sous UIKit, une vue d'une autre classe que `UIView` est refusée par la conversion typée d'`objc2` (amendement 7). **Où vit sa variante UIKit** (retouches de l'amendement 7) : dans la bibliothèque, un essai du module de la surface sous `cfg(all(test, not(target_os = "macos")))`, qui appelle l'attache UIKit avec un objet qui n'est pas une vue (`NSObject`) et une poignée d'une autre sorte, et attend `WindowKindUnsupported` sans aucun message à une vue ; il ne touche aucune vue, donc tourne sur le fil de l'essai ; compilé pour `aarch64-apple-ios` (`cargo clippy --all-targets`), lancé là où un appareil ou un simulateur d'iOS le permet, sinon dit non lancé au rapport (la cible du simulateur n'est pas sur la machine) ; le binaire d'essai de la surface reste réservé à macOS |
| **le chemin UIKit compilé** (amendement 7 ; critère, pas un essai) | `cargo check` et `cargo clippy` de `t3dd_metal_bridge` pour la cible `aarch64-apple-ios` (installée sur la machine, accord du mainteneur du 2026-11-29), sans avertissement, au contrôle d'avant fusion de `metal-pont-L1` ; la commande et le résultat écrits au rapport. tvOS et visionOS (`aarch64-apple-tvos`, `aarch64-apple-visionos`) : **retouches de l'amendement 7**, l'amendement disait à tort « niveau 3 de Rust » ; ces deux cibles sont au **niveau 2**, avec une bibliothèque standard précompilée pour la chaîne du projet (manifeste de la chaîne 1.100.0 du 2026-11-12, lu sur la machine le 2026-11-29 : `rust-std` disponible pour les deux ; page *Platform Support* de rustc, lue le même jour), et les SDK de tvOS et de visionOS 27.2 sont déjà dans Xcode sur la machine (`xcrun`, lu). Leur chemin, le même code que iOS, est **écrit, conçu sans être mesuré ni compilé** : les compiler demande d'installer deux `rust-std` (un téléchargement, non accordé à ce jour) ; c'est un écart déclaré à DEC-142 (3) (§13.1) ; une fois accordé, `cargo check` et `cargo clippy` pour ces deux cibles entrent au même critère, sans avertissement |
| `verifier_runs_with_parallel_recording` | la détection reste active quand les bandes s'enregistrent en parallèle |
| `folded_queue_keeps_semantics` | une file repliée donne les mêmes résultats qu'une file réelle |
| `no_gpu_wait_on_frame_threads` | `wait_until` est refusé sur un worker de frame et sur le conducteur |
| `idle_scene_submits_nothing` | aucune soumission et aucun réveil quand rien ne change |
| `kept_tape_is_not_reencoded` (Vulkan, Direct3D 12) | une bande gardée réutilise son lot natif |
| `readback_never_waits` | `try_take` rend `NotYet` sans attendre |
| `indirect_batch_count_from_gpu` | le compte écrit par le GPU est respecté, sur chaque chemin de la chaîne de repli |
| `pipeline_not_ready_is_refused` et `old_pipeline_stays_until_new_is_ready` | un pipeline en attente n'est jamais attendu ; l'ancien reste actif |
| `hang_is_reported_within_deadline` et `provoked_fault_names_the_pass` | une panne provoquée est vue dans le délai et nomme la passe (backend de référence ; Direct3D 12 par le retrait volontaire de l'appareil) |
| `paused_pass_is_named_by_markers` | sur chaque API réelle, Metal compris : une passe arrêtée par une attente que l'API permet est nommée par l'anneau relu ; la pause est toujours relâchée, au plus tard après `gpu.crash.pause_ms` |
| `fault_report_says_whether_tied` | le rapport d'une panne porte `pass_tied` et sa raison ; les comptes de pannes rattachées et non rattachées suivent |
| `device_lost_reopens_modules` | la réouverture rallume les modules et leurs ressources |
| `acquire_never_inside_encoding` | l'acquisition n'a jamais lieu dans une tâche d'encodage ni de rendu |
| `tape_pool_exhausted_refuses_the_pass` | un réservoir de morceaux vide refuse la passe entière (`gpu.tape_full`), jamais une moitié |
| `encode_blocks_follow_worker_count` | à 1, 2, 3 et 64 workers forcés, les blocs suivent le partage équitable des mots et gardent l'ordre de soumission |
| `kept_tape_after_destroy_is_not_resubmitted` | un encodage gardé qui nomme un objet en retrait n'est jamais resoumis : il est refait et la commande fautive est sautée (quatre réalisations) |
| `release_refused_while_batch_open` | la frontière refuse de rendre un objet tant qu'un lot encodé avant son retrait n'est ni soumis ni jeté, puis tant que le GPU n'a pas atteint les valeurs notées |
| `null_descriptor_after_release` | la case d'une ressource rendue reçoit un descripteur nul (ou la vue neutre) avant d'être réutilisable |
| `readback_borrow_blocks_writer`, `readback_writer_blocks_borrow` | à fils réels : tant qu'une lecture est empruntée, une commande qui écrit la case est refusée à l'encodage ; tant qu'un lot encodé l'écrit, aucun emprunt n'est accordé (`gpu.readback_in_use`) |
| `upload_memory_refuses_writable_view` | aucune vue modifiable d'une allocation `Upload` ou `Readback` ; un pipeline dont la réflexion écrit par une liaison d'envoi est refusé |
| `kept_tape_writing_readback_is_refused` | `keep` refuse une bande qui écrit une case de lecture |
| `epoch_advances_every_service_point_under_load`, `resubmit_crossing_release_never_frees_early`, `leaked_guard_stalls_and_is_reported`, `snapshot_ring_full_delays_but_never_frees_early` | le protocole des époques (§3.12 point 3), à fils réels, sous charge continue, images qui enjambent un point de service, et croisements forcés entre chaque étape du retrait et de la vérification |
| `kept_indirect_buffer_after_destroy_is_not_executed` (Metal) | un tampon indirect gardé qui nomme un objet retiré n'est jamais exécuté : il est jeté et la bande réencodée |
| `dropped_slot_waits_for_its_writer_on_another_queue` | une case abandonnée ne redevient libre qu'une fois la copie de son ancien écrivain finie, même quand le suivant est sur une autre file |
| `kept_batch_survives_worker_pool_resets` | une bande gardée pendant plusieurs remises à zéro des réserves des workers se resoumet sans appel invalide (sa réserve est à elle) |
| `background_batch_survives_frame_pool_reset`, `busy_pool_is_never_reset` | un lot de fond en vol sur une autre file n'est dans aucune réserve d'image ; une réserve qui porte un lot vivant n'est jamais remise à zéro |
| `empty_spare_reservoir_skips_one_image_and_grows` | backend de référence, réservoir de secours à une réserve, réservoir de fond sans réserve de la famille, deux réserves occupées de force : l'image est sautée **avant l'enregistrement**, aucune image de surface prise (chemins `compose`, `copy` et `direct`), le compte et l'événement `gpu.pool_exhausted` partent, le réservoir grandit au point de service suivant sans dépasser `gpu.pools.max_growth_factor`, et l'image d'après passe |
| `empty_background_reservoir_defers_the_job_and_grows` | réservoir de fond vide : le travail n'est pas lancé, aucun fil n'attend, il repart au point de service suivant après la croissance |
| `steady_state_never_takes_a_spare` | mille images en régime, à 1, 2 et 64 workers forcés : aucune réserve de secours prise |
| `spare_empty_borrows_a_background_pool_of_the_same_family`, `background_lot_never_takes_a_spare` | secours vide : une réserve libre du réservoir de fond de la même famille sert l'image, aucune d'une autre famille n'est prise, et elle revient à son réservoir après son compte ; un lot de fond ne prend jamais une réserve de secours |
| `unpresented_image_is_held_and_reused` | une image acquise puis non présentée (soumission refusée, chemin `direct`) est tenue par la surface et reprise à l'image suivante sans nouvelle acquisition ; le compte des images acquises ne grandit pas ; le sémaphore d'acquisition n'est pas réemployé, et son attente n'est posée qu'une fois quand une partie de l'image a déjà été envoyée (Vulkan) |
| `rejected_present_image_is_never_presented_again` | backend de référence qui simule une chaîne périmée et un manque de mémoire, et Vulkan sous lavapipe par un changement de taille : l'image rejetée n'est jamais présentée de nouveau, son sémaphore n'est pas réemployé, la chaîne est recréée et l'image suivante vient d'une acquisition neuve |
| `swapchain_always_recreates_and_old_chain_is_released` | une image tenue dont l'attente n'a jamais été soumise, une image perdue, et une image prise en chemin `direct` par un lot jeté après la recréation : la chaîne neuve présente, rien n'attend sur un worker de frame, les deux images sortent du compte, l'ancienne chaîne et ses sémaphores sont rendus après l'envoi vide, aucun sémaphore n'est attendu deux fois ni détruit avec un signal en attente (backend de référence ; Vulkan sous lavapipe) |
| `shared_counter_is_waited_by_the_host_only` | un compteur importé n'est attendu que par le fil de veille ; aucune soumission ne l'attend ; l'autre processus arrêté : l'éditeur garde la dernière image et le dit |
| `shared_ring_never_rewrites_a_shown_surface`, `shared_ring_steady_state_never_skips`, `shared_ring_rejects_bad_messages`, `shared_ring_size_comes_from_the_exporter` | deux processus : une surface montrée n'est jamais récrite ; éditeur lent : le jeu saute l'image au début, sans attendre, et le compte ; éditeur à la même cadence : aucun saut sur mille images ; numéro hors de l'anneau, valeur qui recule, surface non prêtée : refusés ; des réglages différents des deux côtés : la taille de l'exportateur s'applique |
| `level2_out_of_range_index_draws_nothing`, `level2_empty_list_is_refused` | un indice ≥ n écrit par le producteur devient une séquence vide (Vulkan) ou aucune commande (Metal), jamais un autre pipeline ; l'indice n lui-même est essayé ; une liste vide est refusée à l'encodage |
| `unsealed_artifact_is_refused`, `unsealed_pipeline_cache_is_not_loaded`, `invalid_descriptions_are_refused` | seuls des artefacts et des archives scellés entrent dans le pilote ; toute description d'objet hors des limites lues est refusée à la création |
| `artifact_needing_unsupported_capability_is_refused`, `forged_table_under_verified_name_is_refused` | un artefact qui exige une capacité absente ou non activée est refusé avant l'appel natif, la capacité nommée ; une table forgée qui reprend le nom d'un paquet déjà vérifié est vérifiée de nouveau, et refusée |
| `pipeline_cache_rejects_truncated_or_foreign_file`, `pipeline_cache_written_only_from_api_bytes`, `pipeline_cache_survives_driver_change` | le cache du pilote relu : un fichier tronqué, faux ou d'une autre identité donne un cache vide ; la frontière n'écrit que des octets rendus par l'API ; un pilote mis à jour vide le cache une fois, puis il est récrit |
| `simulated_faults_use_no_invalid_call` | une panne provoquée sur une vraie API ne passe que par ce que l'API offre ; `hang` et `page_fault` refusés hors du backend de référence, `device_removed` hors de l'API qui l'offre |
| `timeline_values_come_from_the_boundary`, `wait_on_unsubmitted_value_is_refused`, `constrained_values_are_checked` | la valeur signalée vient de la frontière ; une attente vers une valeur non soumise ou hors limite est refusée ; chaque valeur contrainte de l'audit (annexe du §10) est comparée à sa limite |
| `view_keeps_its_resource`, `heap_kept_while_resource_placed`, `null_descriptor_before_destroy`, `blas_kept_until_tlas_rebuilt`, `pipeline_kept_while_listed` | un objet nommé par un autre objet vivant n'est jamais rendu avant lui ; le nul est écrit par la frontière avant la destruction (§3.12 points 5 et 6, §3.18) |
| `double_retire_is_refused`, `wrong_device_is_refused`, `kept_batch_after_reopen_is_refused` | retrait périmé ou doublé, valeur d'un autre appareil, lot gardé d'avant une réouverture : refusés (invariant 7) |
| `batch_is_not_sync`, `surface_is_not_sync`, `submitted_batch_cannot_be_reused` (essais de compilation), `concurrent_submit_uses_token`, `kept_resubmit_refused_while_pending`, `surface_image_from_old_surface_refused` | les classes « fil » et « ordre des appels » du §10 |
| `out_of_bounds_ranges_are_refused`, `usage_mismatch_is_refused`, `copy_format_mismatch_is_refused`, `pipeline_pass_mismatch_is_refused`, `wrong_layout_is_refused_in_production`, `device_lost_refuses_new_borrows` | les classes « bornes », « sorte » et « perte de l'appareil » du §10 |
| `surface_owns_its_window` | essai de compilation : une fenêtre ne peut pas être rendue avant la surface qui la possède |
| `native_table_concurrent_create_encode_release` | créations, encodages et rendus concurrents sur la table des objets natifs, à fils réels, sans verrou et sans lecture d'une case rendue |
| `encode_never_touches_the_shared_count`, `native_read_is_neither_send_nor_clone` (vérification à la compilation, sans dépendance) | pendant un encodage chargé sur tous les workers, le compteur partagé d'aucun objet de la table ne bouge ; une lecture de la table n'est ni `Send` ni `Clone`, et sa durée de vie est liée au jeton par la signature de `read`, argument écrit au §10 invariant 5 (c) (amendement 1, ligne 28 ; amendement 2, ligne 13) |
| `device_dropped_with_work_in_flight_frees_nothing_early`, `batch_returned_to_another_pool_is_refused`, `metal3_wait_buffer_holds_the_next_batch`, `autoreleased_objects_end_with_their_call`, `released_object_leaves_the_committed_set_first`, `watcher_outlives_its_armed_notifications`, `clear_then_copy_is_ordered_by_its_cut`, `view_case_waits_for_residency`, `own_allocation_is_named_from_the_next_image`, `metal_child_view_hosts_the_layer`, `child_view_passes_events_to_its_parent`, `child_view_stays_under_existing_subviews`, `device_visible_upload_ring_refuses_gpu_writes`, `readback_chain_across_two_rings_and_a_discarded_batch`, `readiness_requests_the_next_image`, `apple_system_below_its_floor_is_refused_by_name` (nom donné par l'amendement 7 à l'essai `undecided_apple_system_is_refused_by_name`), `discarded_batch_frees_its_readback_slots`, `heap_creator_dropped_in_flight_keeps_its_heap`, `service_point_dropped_in_flight_keeps_the_set` (Metal ; amendement 2) | l'appareil détruit en vol ne rend rien sous la carte ; un lot rendu à une autre réserve est refusé ; le command buffer d'attente retient le lot qui suit ; aucun objet à libérer plus tard ne survit à son appel ; un objet rendu sort d'abord de l'ensemble validé ; le veilleur survit à ses notifications ; effacer puis copier dans un lot est ordonné par la coupure ; une case de vue et une ressource propre attendent la résidence ; la vue fille d'AppKit héberge la couche dans l'ordre écrit, reste sous les sous-vues déjà là, et les événements remontent à la vue reçue ; un anneau en `DeviceVisible` refuse toute écriture de la carte ; la chaîne des cases de lecture finit chaque case dans son état, soumise ou jetée ; un point de service qui rend une ressource prête demande l'image suivante ; un système d'Apple sous sa version plancher est refusé par son nom, et chacun des cinq passe à la sienne (amendement 7) ; un lot jeté libère ses cases ; un tas et un ensemble de résidence survivent à leur détenteur lâché en vol |
| essai d'allocation par fonction du chemin d'une image de la frontière Metal (`reserve_frame_pools`, `open_batch`, encodage d'un bloc, `upload_slice`, `submit`, `recycle`, `discard`, `arm_notify`, lecture de la table, `try_take`, `acquire`), essais qui demandent une carte sautés sans carte (amendement 2) | après amorçage, l'allocateur qui compte ne voit rien sur un cycle « réserver, ouvrir, effacer, envoyer, copier, lire, soumettre, rendre, acquérir » ; sur une machine sans adaptateur au plancher, chaque essai d'appareil sort tôt en disant pourquoi, et un essai à part dit qu'il n'y a pas de carte. **Étape `bridge-alloc` de `tools/check.sh`** (amendement 2, ligne 23) : sous les assertions de mise au point, `objc2` vérifie chaque message, et cette vérification alloue ; les essais ordinaires la gardent (elle protège le code `unsafe`), et les essais d'allocation des crates-frontière, marqués « ignorés » dans les essais ordinaires, tournent dans cette étape, **une étape par défaut** de `tools/check.sh` : `cargo test --profile bridge-alloc -p <chaque crate-frontière qui existe> -- --ignored`, au profil `bridge-alloc` du `Cargo.toml` racine (le profil de développement sans assertions de mise au point). **L'étape ne nomme que les crates-frontière qui existent** (amendement 3, ligne 3) : aujourd'hui `-p t3dd_metal_bridge` seule, parce que `cargo` refuse un paquet absent (constaté par l'auteur de `metal-pont-L1`) ; le lot qui crée une crate-frontière (`vulkan-pont-L1`, `d3d12-pont-L1`) y ajoute son `-p`, dans le commit qui crée la crate (règle de partage du §14). Les essais d'allocation qui demandent le fil principal (celui d'`acquire`) sont dans le binaire d'essai de la surface, qui reçoit aussi `--ignored` (ligne suivante). **Le choix de la plateforme ne vit pas dans `tools/check.sh`**, qui reste une liste d'étapes sans logique (`workspace.md`) : le code et les essais de chaque crate-frontière sont sous `cfg` de leur plateforme, et ailleurs elles compilent vides, sans rien à lancer. **Ce que l'étape prouve, et où** : sur une machine qui a une carte au plancher, ses essais tournent ; sur une machine sans carte, ils disent « skipped » et l'étape le rapporte tel quel. Les machines macOS hébergées de la CI n'ont pas d'appareil Metal (§3.2) : **la preuve « zéro allocation » de la frontière Metal est tenue par le contrôle complet d'avant fusion, lancé sur une machine qui a une carte, pas par la CI** ; c'est une limite dite (§13.2). Coût : une seconde compilation des crates-frontière et de leurs dépendances dans ce profil, un dossier de build de plus (effacé avec les autres, DEC-131), non mesuré. Lot : la seconde partie de `metal-pont-L1` écrit l'étape et le profil ; la liste des étapes et la ligne de la CI sont à `workspace.md`, qui les tient par son amendement 18 : la ligne de `.github/workflows/ci.yml` et celle de `--help` sont écrites par `levee-tooling`, ou par `metal-pont-L1`, dans le même commit que l'étape, s'il fusionne après `levee-tooling` (amendement 3, ligne 3) |
| **binaire d'essai de la surface**, `crates/t3dd_metal_bridge/tests/surface.rs`, sans harnais (`[[test]]` à `harness = false` dans le `Cargo.toml` de la crate ; amendement 3, ligne 2) | les appels de la couche exigent le fil principal (P154, P170), et le harnais d'essai standard lance chaque essai sur un fil à lui, même avec `--test-threads=1` (documentation de `nextest`, « The standard libtest harness does not run tests on the main thread with `--test-threads=1` », https://nexte.st/docs/configuration/extra-args/, lue le 2026-11-28 ; Cargo : « si `harness` vaut faux, c'est à vous de définir une fonction `main()` », https://doc.rust-lang.org/cargo/reference/cargo-targets.html, lue). Son `main` tourne donc sur le fil principal du processus, et il : **dit le nom et le résultat de chaque essai**, puis le nombre d'essais passés et sautés ; **sort en échec au premier échec** ; **accepte les arguments que les étapes de `tools/check.sh` lui passent** (`--ignored` : seulement les essais d'allocation, sinon seulement les autres), et ceux d'un lancement à la main (un filtre de nom, `--exact`, `--include-ignored`, `--list`, et `--nocapture`, `--test-threads`, `--quiet`, acceptés sans effet) ; refuse un argument inconnu par son nom et sort en échec ; **dit « skipped », avec la raison, et passe**, sans adaptateur au plancher (CI comprise). **Session graphique** (amendement 5, ligne 12, qui remplace l'amendement 3, ligne 8) : les vues des essais ne sont dans aucune fenêtre et ne demandent pas le serveur de fenêtres, et le lien livre ses images à une couche hors de toute fenêtre (constaté par l'auteur de `metal-pont-L1` sur la machine de mesure ; sur une machine sans session : non vérifié) : **ces essais ne demandent pas de session**. Seuls les essais du lien, qui demandent que l'écran rythme le lien, disent « skipped » quand le système ne voit aucun écran, lu par `NSScreen::screens` (sûr, `objc2-app-kit` 0.3.2, dépendance d'essai, `NSScreen.rs`, lu le 2026-11-28) ; qu'un lien batte sans écran : non vérifié. **Le chemin UIKit** est écrit et jamais compilé (la cible iOS n'est pas installée sur la machine) : non vérifié (depuis DEC-252, la cible iOS est installée et le chemin se compile par le critère « le chemin UIKit compilé » ; tvOS et visionOS : écart du §13.1 ; retouches de l'amendement 7) ; il se compile avant la fusion si le mainteneur accorde d'installer la cible (il ne faut que la cible, pas une machine iOS), sinon au premier lot pour lequel le mainteneur l'accorde, et le rapport le dit ; **ne laisse aucune fenêtre ni aucun processus** : ses fenêtres sont créées hors écran, jamais montrées, fermées à la fin de chaque essai, et il ne lance aucun processus. Essais : `metal_child_view_hosts_the_layer`, `child_view_passes_events_to_its_parent`, `child_view_stays_under_existing_subviews`, `window_handle_of_another_kind_is_refused`, `display_link_control_refuses_values_out_of_bounds`, `display_link_control_ends_with_its_surface`, `display_link_control_survives_recreate`, `surface_dropped_off_main_thread_is_swept` (le lien invalidé et la vue fille retirée au premier appel sur le fil principal), `display_link_wakes_the_present_thread` (le fil d'essai, garé sans délai dans la boucle « `link_update`, se garer », en sort avec la mise à jour ; un garde-fou, qui n'est pas la mesure, fait échouer l'essai s'il reste garé) et `past_target_time_presents_at_once_and_is_counted`, `surface_outlives_its_device_without_waiting`, `surface_dropped_off_main_thread_ends_without_a_later_call` (amendement 5), `display_link_image_is_never_presented_at_a_time` (avec un lien vivant, `present` refuse une heure visée et une durée minimale par `gpu.surface.target_time_with_link`, avant l'appel natif, et l'image est tenue puis présentée par l'appel suivant sans heure) (amendement 4), `image_of_a_resized_layer_is_presented`, `image_of_a_reformatted_layer_is_presented` (une image d'avant `recreate` ou `configure` est lâchée, `gpu.surface.image_stale`), `no_link_while_a_presentation_at_a_time_waits` (amendement 5, ligne 15), `presented_image_is_kept_until_its_time` (une image gardée jusqu'à son heure, puis lâchée ; une image sautée dite `Replaced` et comptée ; l'historique plein remplace la plus ancienne et la compte ; deux chemins ; amendement 5, ligne 13) ; chaque essai de présentation tourne sur les deux chemins (`each_path` : une ligne par chemin, un chemin que l'adaptateur ne prend pas dit `skipped` par son nom) ; et, sous `--ignored`, les essais d'allocation d'`acquire` (chaque branche, chaque chemin, la lecture des images gardées comprise ; il remplace `present_without_link_allocates_nothing`) et du délégué du lien (le dépôt, le refus faute de place, `link_update` ; le compte `SurfaceCounters::delegate_off_main` doit rester nul) (`display_link_delegate_allocates_nothing` : après amorçage, l'allocateur qui compte ne voit rien sur des mises à jour réelles du lien, réveil du fil de présentation compris ; il ne voit que les allocations de Rust, celles du système sont relevées par `bench/pacing`). Écartée : `libtest-mimic`, qui ne tient le fil principal qu'avec `--test-threads=1` (même page), un drapeau que chaque étape devrait passer, et une dépendance de plus. Lot : la seconde partie de `metal-pont-L1` |
| `display_link_control_is_send_and_sync`, `display_link_control_needs_the_main_thread` (essais de compilation, à côté d'`apple_layer_calls_need_the_main_thread` ; amendement 3, ligne 1) | le contrôle passe d'un fil à l'autre sans marque posée par nous ; ses réglages ne se compilent pas sans le marqueur du fil principal |
| `own_allocation_named_in_its_creation_image` (cas du jeu de conformité, amendement 2) | une ressource de son allocation propre nommée dans l'image de sa création : exécutée (Vulkan, Direct3D 12, référence) ou sautée et comptée (Metal) ; le cas dit lequel |
| `cut_orders_every_pass_before_it` (Metal 4 et Metal 3), `cut_at_batch_start_orders_the_previous_batch`, `folded_queue_wait_becomes_a_cut`, `compute_cut_orders_every_pass_before_it` (Metal 3, `metal-pont-L2`), `copy_cut_keeps_the_pass_open` (Metal 4 : deux barrières dans la passe), `released_heap_never_fills_the_way_back`, `service_point_dropped_keeps_its_heaps`, `pools_are_reserved_without_allocation`, `pool_of_a_dead_thread_returns_to_its_reservoir`, `upload_slices_never_overlap`, `upload_region_opens_only_after_its_value`, `readback_ring_is_created_and_released_after_its_cases` (amendement 5) | effacer X, copier Y vers Z, couper, lire X : la lecture voit X effacé sous Metal 3 (la fence de la file mise à jour par chaque passe) et sous Metal 4 (l'effacement dans une passe de rendu, la copie et la lecture dans une même passe de copie : barrière de file, puis barrière d'encodeur) ; l'essai compte aussi les messages ; une coupure au début d'un lot ordonne le lot d'avant de la même file ; sous Metal 4, une coupure entre deux copies pose ses deux barrières sans fermer la passe ; la suite `release_heap`, création, lot lâché en vol ne perd aucun tas ; un point de service lâché garde les tas encore dans le canal, et le suivant les reprend ; réserver les réserves d'une image n'alloue rien ; une réserve tenue par un fil qui meurt revient à son réservoir ; deux tranches ne se recouvrent jamais et une région ne s'ouvre qu'après sa valeur ; un anneau de lecture ne se rend qu'une fois ses cases libres |
| `metal3_command_buffers_retain_what_they_name` (chemin Metal 3, amendement 6) | chaque command buffer de la frontière sous Metal 3, lot et command buffer d'attente, rend `retainedReferences() == true` (lecture sûre) ; sous Metal 4, sans objet, dit par l'essai ; échoue aujourd'hui sans la validation |
| `metal3_release_at_value_passes_validation` (chemin Metal 3, amendement 6) | un tampon et une texture nommés directement par une copie et une passe, une ressource placée avec son tas rendu au même point de service, et une vue atteinte par la table seulement, retirés puis rendus au premier point de service où leur valeur est atteinte, un nombre de tours nommé par une constante de l'essai (au moins 80) ; il passe sans validation aujourd'hui comme après : **ce qui le garde, c'est son lancement sous la validation de Metal** (`MTL_DEBUG_LAYER=1`, posée par la commande, jamais par le code), où il tombe aujourd'hui et passe après ; les deux binaires d'essai de la crate sont lancés sous cette validation au contrôle d'avant fusion de chaque lot de la frontière Metal, sur une machine qui a une carte, zéro alerte (l'étape nommée `gpu-metal` le reprend quand elle existe) ; `surface_outlives_its_device_without_waiting` y couvre la fence de la file rendue par F3 |
| `encoder_refusal_leaves_the_batch_unchanged` (amendement 6) | un refus de Metal à la création d'un encodeur (un objet nul) : Metal ne le donne pas sur commande (deux encodeurs ouverts lèvent une assertion, pas un nul : rapport de `metal-pont-L1`), donc **un point d'injection réservé aux essais** (`#[cfg(test)]`, privé, sans `unsafe`) fait voir un nul à la seule fonction qui change la réponse de Metal en `NativeRefused` ; l'essai vérifie le code rendu, un lot inchangé et encore utilisable, aucune passe à moitié ouverte ; la réponse nulle de Metal elle-même n'est gardée que par la lecture de la fiche |
| `expired_acquisition_is_counted` (amendement 6) | la décision « acquisition expirée », séparée de l'appel natif en une fonction pure (pas d'image, attente mesurée face à la borne de la couche) : comptée, attente rendue, rien d'autre ; l'expiration réelle de `nextDrawable` exige une couche dans une fenêtre à l'écran (hors fenêtre, la couche donne des images sans fin : rapport de `metal-pont-L1`) : **non gardée par un essai** ; ce qui la garde : la fiche de `setAllowsNextDrawableTimeout` (lue), `examples/p2-fenetre` et `bench/pacing` (les acquisitions expirées de `gpu.surface.list`) |
| `dropped_surface_pauses_its_link_in_the_delegate` (essai de la bibliothèque, `src/surface.rs` ; amendement 6, écrit tel que le code le fait par l'amendement 7) | le corps du délégué, séparé en une fonction que la méthode appelle, est appelé par l'essai **sur le fil de l'essai**, que le harnais standard donne, pas sur le fil principal : sur un lien que l'essai a fait lui-même, posé sur aucune boucle, le lien d'une surface vivante continue, celui d'une surface finie est mis en pause. **C'est sûr** : le corps ne lit qu'un drapeau atomique (`Acquire`) et n'envoie que `setPaused`, une méthode sûre d'`objc2-quartz-core`, à un lien qu'aucune boucle ne sert ; il n'a aucun `unsafe`, et P189 dit le corps sûr sur tout fil. **Ce que l'essai ne montre pas** : l'appel réel, par le système, sur le fil principal, depuis la boucle, gardé par la lecture et `examples/p2-fenetre`. L'ordre réel entre le système qui appelle le délégué et le tour de la file principale ne se règle pas : il n'est **pas gardé par un essai**, et ce qui le garde est la lecture (les deux voies finissent le lien, dans n'importe quel ordre) et `examples/p2-fenetre` |
| `metal_watch_wakes_on_first_queue` (Metal) | une copie finie sur la file de copie réveille le fil de veille avant la fin de la file principale |
| `two_devices_side_by_side`, `two_surfaces_one_device` | deux appareils, deux surfaces, sans état global |
| `range_buffer_sends_only_changes` | une plage inchangée d'un `RangeBuffer` n'envoie rien |
| `memory_pressure_trims` | sous pression simulée, les seuils émettent leurs événements et le point de service rend les blocs vides |
| `offload_off_costs_nothing`, `work_graphs_off_costs_nothing` | modules éteints : aucun nœud, aucune tâche, aucun fil, aucune allocation ; non choisi, `gpu_work_graphs` n'est pas compilé et le niveau 3 se lit bloqué |
| `offload_variant_pin_is_obeyed` | une version épinglée par commande ou par réglage est prise au point de service suivant, refusée par son nom sur un nœud déterministe ou un appareil qui ne la porte pas |
| `timestamp_heap_returns_values` (Metal 4) | les horodatages ne valent pas zéro ; sinon repli au début et à la fin du command buffer |
| `memoryless_attachment_validates` (Metal 4) | une cible sans mémoire passe la validation (cas signalé au §3.2 P-4) |
| `xr_session_refused_until_audited` (Vulkan, Direct3D 12, Metal ; venu de `presentation.md`, amendement 7 ; réécrit par ses retouches) | **sans instance ni runtime**, sur toute machine où la crate a du contenu : la fonction du verrou de chaque frontière (`xr_audit_gate`) refuse par `gpu.path_blocked { capability: "xr_session" }` tant que la liste de sa carte n'est pas vide (§3.20, point 6), et sa liste nomme au moins les lignes encore `non vérifiée` ou à part non vérifiée de cette carte ; la fonction interne de la réalisation qui juge l'appareil refuse un appareil d'une autre réalisation (backend de référence) ; **avec une instance** : que `xr_adapter` et `create_xr_session` refusent avant tout appel natif, sur le runtime de simulation d'OpenXR là où il tourne (dépendance d'essai `openxr` avec `loaded`), sinon sauté et dit ; sous Metal, F34 de même, sans couche reçue (la porte est appelée la première) |
| `xr_binding_absent_without_its_option` (amendement 7) | sans l'option `xr`, ni `t3dd_gpu_vulkan`, ni `t3dd_gpu_d3d12`, ni leurs frontières ne dépendent d'`openxr` (l'arbre des dépendances lu par l'essai) ; `t3dd_gpu` n'en dépend jamais |
| `xr_queue_calls_take_the_submission_token`, `xr_session_keeps_its_device`, `xr_runtime_images_leave_before_their_chain`, `xr_image_released_in_the_expected_layout` (Vulkan, Direct3D 12 ; lots `vulkan-pont-xr`, `d3d12-pont-xr`, sur le runtime de simulation d'OpenXR là où il tourne, sinon sautés et dits ; une instance demande le chargeur : dépendance d'essai `openxr` avec `loaded`, retouches de l'amendement 7) | début et fin d'image, prise et rendu d'une image du runtime refusés par `gpu.queue_busy` quand le jeton de la file principale est tenu, sans rien faire (P197) ; l'appareil lâché avant la session n'est rendu qu'après la destruction de la session (P198) ; les images d'une surface de runtime sortent de la table avant la destruction de leur chaîne (P113) ; une image rendue au runtime est dans la disposition de cible de couleur, sur la file de la liaison (P200) |
| `late_present_thread_takes_the_newest_link_update`, `presented_times_read_once_per_turn` (binaire d'essai de la surface ; amendement 8, lignes 1 et 2) | deux mises à jour du lien livrées sans lecture : la surface rend la seconde, la première est lâchée et comptée (`link_replaced`), aucune allocation ; avec et sans lien, un tour (`link_update` ou `acquire`, puis `present`) lit les images présentées une fois, par un compte de lectures |
| `color_space_change_clears_hdr_metadata`, `layer_frame_changes_without_animation` (amendement 8, ligne 11) | un `configure` qui change l'espace après des métadonnées HDR10 laisse les métadonnées de la couche nulles ; un recadrage pose le cadre et l'échelle dans une transaction sans actions (la variante UIKit compilée, dite non lancée sans appareil) |
| `single_commit_per_submission` (Metal 4), `submission_array_never_grows_in_an_image` (amendement 8, ligne 5) | un envoi de N lots sans image fait un appel à la file, et un envoi qui présente en fait un pour les lots d'avant, un pour le lot qui présente, un pour ceux d'après, l'image attendue avant et signalée après ; la boîte du jeton, à la capacité des réserves de la famille, n'alloue rien sur mille images |
| `pending_cut_waits_for_a_command_of_its_stages` (Metal 4 et Metal 3), `empty_batch_with_a_head_cut_keeps_its_wait` (amendement 8, ligne 10) | copie A, coupure (copie → rendu), copie B, effacement C qui lit A : C est ordonné après A sur les deux chemins, B ne prend pas la coupure ; un premier lot vide qui a reçu la coupure de tête garde son attente vers sa propre file, et la compte |
| `retired_before_service_resource_held_by_a_view_becomes_resident`, `buffer_view_case_holds_the_neutral_buffer`, `buffer_view_on_a_buffer_not_ready_is_refused` (amendement 8, lignes 8 et 9) | une texture de son allocation propre retirée avant son premier point de service, sa vue gardée : la case n'est écrite qu'après la validation qui la contient, et la vue ne reste pas neutre ; la case d'une vue de tampon rendue tient l'adresse du tampon neutre ; une vue de tampon sur un tampon qui attend la résidence est refusée (`gpu.not_resident_yet`), rien de pris |
| `ring_ranks_do_not_follow_the_object_table`, `service_point_reads_one_word_without_dropped_slots`, `ring_with_a_finished_dropped_slot_is_released`, `readback_slot_of_another_device_is_refused`, `upload_slice_feeds_a_wide_texture_copy` (amendement 8, lignes 6 et 7) | un anneau créé après mille objets a un rang d'anneau petit ; un point de service sans abandon ne lit qu'un mot (un compte) ; un anneau dont la seule case abandonnée est finie se rend sans attendre le point de service ; la case d'un anneau d'un autre appareil est refusée (`gpu.wrong_device`) ; une tranche prise après une tranche de 3 octets est la source d'une copie vers une texture RGBA32F |

**Exemple.** `examples/p2-image-d-essai` : ouvre l'appareil hors écran (`gpu.headless =
offscreen`), envoie une mire, l'efface et la copie, la lit par l'anneau de lecture et l'écrit
en PNG par `gpu.texture.export` ; pilotable par le terminal, lançable sans fenêtre ; il prouve
la couche Metal avant que la fenêtre existe. L'exemple à fenêtre du brief
(`examples/p2-fenetre`) est à `presentation.md`.

**Étapes de `tools/check.sh`.** La CI joue le jeu de conformité sur lavapipe (Linux) et WARP
(Windows) ; une étape nommée, `gpu-metal`, le joue sur la machine de mesure (elle n'est pas
dans la CI, faute d'appareil Metal établi sur les machines hébergées, §3.2). Une étape par défaut,
`bridge-alloc` (amendement 2), lance les essais d'allocation des crates-frontière sans les
assertions de mise au point ; elle ne nomme que les crates-frontière qui existent, et chaque lot
qui en crée une l'y ajoute (amendement 3, ligne 3) ; elle ne prouve rien pour Metal là où il n'y a
pas de carte (CI comprise), seulement au contrôle complet d'avant fusion sur une machine qui en a
une (ligne de l'essai d'allocation, ci-dessus). Les étapes `test` et `test-all-features` lancent
aussi le binaire d'essai de la surface, sans argument, et `bridge-alloc` avec `--ignored` ; il dit
« skipped » là où il n'y a ni carte ni session graphique (ligne du binaire, ci-dessus).

**Les modules au choix (DEC-101)** : `gpu_off_costs_nothing`, `offload_off_costs_nothing` et
`work_graphs_off_costs_nothing` prouvent le coût nul éteint ; le poids de chacun des trois
modules dans un jeu livré (avec et sans) se mesure par la taille du binaire de
`examples/p2-image-d-essai`, publiée au rapport.


## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles, et faits déjà décidés

| Écart | Coût | Proposition |
|-------|------|-------------|
| Liaisons Vulkan : `ash` 0.38, imposée, n'a pas la tête de chaîne décidée (DEC-158) | §10 : 0 extension de tête sur 3 | décidé : `tracel-ash` 0.39.5 à version exacte, derrière la seule crate-frontière Vulkan, retour à `ash` dès qu'il publie (DEC-241) |
| **Six crates neuves**, toutes en **couche 2** (plateforme et GPU) : `t3dd_metal_bridge`, `t3dd_vulkan_bridge`, `t3dd_d3d12_bridge` (crates-frontière, §10 ; elles ne dépendent d'aucune crate du moteur), `t3dd_offload` (module `offload`, §3.22), `t3dd_gpu_work_graphs` (module `gpu_work_graphs`, §3.3), `t3dd_gpu_kernels` (noyaux communs, §3.15) ; elles s'ajoutent au découpage provisoire (DEC-015) | six crates de plus dans la couche 2 | le premier lot de chacune inscrit sa ligne dans `tools/crates.tsv` (DEC-226), ajoute la crate aux membres et aux dépendances du `Cargo.toml` racine, et régénère `docs/architecture/crates.md` (§14) |
| Le répartiteur de DEC-173 est un module (`offload`), et non une partie de `t3dd_gpu` | une crate de plus | il dépend de la boucle et de l'ordonnanceur, et un jeu sans travail déplaçable ne le paie pas ; il est actif par défaut (DEC-241, question 6), et `core.md` reçoit sa ligne dans la table des modules (§13.6) |
| Les graphes de travail sont un module à crate propre (`t3dd_gpu_work_graphs`) | une crate de plus, vide hors de Windows | `core.md` §3.6 point 1 veut une crate par module ; non choisi, le niveau 3 n'est pas compilé |
| La capture d'une image en fichier ne propose que PNG en P2 | pas d'image HDR en fichier | les formats à grande plage (EXR) viennent avec `image-finale.md` (P3c), après lecture de leur licence |
| **Écart partiel à T-GPU-9** (MUST : pas d'état par ressource en production) : la frontière garde, en production, (1) la disposition courante des images qui changent de disposition (cibles, profondeurs, images de stockage et de la chaîne d'échange), sous Vulkan et Direct3D 12 ; (2) depuis DEC-241 (question 8 (b)), le dernier accès déclaré de chaque ressource, sur les trois API, pour **vérifier** les coupures reçues | (1) une lecture, une comparaison et une écriture par sous-ressource et par coupure `Layout` ou `Handoff`, rien sous Metal, et sous Vulkan avec la disposition unifiée seulement les images présentées ; (2) une lecture, au plus quatre comparaisons de masques et une écriture par ressource déclarée et par passe, un test de bit par ressource nommée par une commande ; les deux en série dans `SubmitTask`, rien d'alloué, non mesurés | raison : une disposition fausse, comme une barrière manquante entre accès déclarés, mène l'API hors de ses règles, ce qu'une fonction sûre ne doit pas permettre (§3.9 ; décision du mainteneur, DEC-241) ; la couche ne **déduit** toujours aucune barrière, elle vérifie celles que le render graph écrit, ce qui garde l'esprit de T-GPU-9 ; le coût se publie par `bench/gpu-soumission` |
| La famille Apple et la version de système minimales | décidées : Apple7, macOS 15, iOS 18, iPadOS 18 (DEC-241), tvOS 18 et visionOS 2 (DEC-252, question 10 (a) du §13.4, amendement 7) ; Mac à processeur Intel refusés ; un système sous sa version refusé par son nom | constantes nommées (§3.6, §9) ; tvOS et visionOS conçus sans être mesurés ni compilés, faute d'appareil, et faute des deux `rust-std` non téléchargés (écart ci-dessous ; retouches de l'amendement 7 : la bibliothèque standard précompilée existe, niveau 2 de Rust) |
| **Écart à DEC-142 (3)** (un chemin qui ne s'exécute pas ici « est compilé et validé à chaque contrôle ») : le chemin de tvOS et de visionOS de la couche Metal est écrit, **ni compilé ni mesuré** (retouches de l'amendement 7) | les deux cibles sont au niveau 2 de Rust, avec une bibliothèque standard précompilée pour la chaîne 1.100.0 du projet, et les SDK de tvOS et de visionOS 27.2 sont dans Xcode sur la machine (§12, « le chemin UIKit compilé ») ; manque l'installation de deux `rust-std` (`aarch64-apple-tvos`, `aarch64-apple-visionos`), un téléchargement que le mainteneur a accordé le 2026-11-29 (DEC-254 : les deux cibles sont installées) | levé par son accord : les deux cibles entrent au critère du §12 (`cargo check`, `cargo clippy`) avant la fusion du lot qui suit l'accord ; d'ici là, dit au rapport ; le lot `metal-pont-xr` en a besoin (visionOS) |
| La liaison d'OpenXR n'est que dans deux crates-frontière (amendement 7, DEC-251), contre la règle de l'annexe du §10 qui écrit chaque fonction dans les trois | sous Metal, pas de F33 : la voie du casque d'Apple y est F34, les services de composition, dans la seule frontière Metal (retouches de l'amendement 7) ; sous macOS, iOS, iPadOS et tvOS, sans casque, la ligne `[xr_session]` se lit bloquée par son nom (§3.5) ; l'exception est dite aussi à la règle de l'annexe du §10 | décidé par le mainteneur (réponse 8 au design `presentation.md`) ; F34 suit la même décision par analogie (les objets natifs de la carte restent dans la frontière de `gpu.md`, DEC-251 ; précision sans question, DEC-233) ; la scène qui donne la couche est à écrire par amendement de `presentation.md` (§13.6) |

**Faits déjà décidés, rappelés ici (ce ne sont pas des questions).**

- **La réalisation WebGPU** (chemin 2 de l'export, T-WEB-12) n'est pas écrite en P2 : DEC-215 l'a
  placée dans `export-web-webgpu.md` (P8b), où elle a son hôte. P2 en écrit le contrat et un
  profil de capacités simulé qui fait tourner le jeu de conformité (§3.24).
- **Un pilote Direct3D 12 sans barrières renforcées** est sous le plancher que DEC-158 a décidé
  (modèle de shader 6.6 **et** barrières renforcées) : il est refusé par son nom et compté dans
  les rapports. Le fait nouveau de 2026 (Microsoft dit qu'elles ne sont pas exigées des pilotes,
  M1) est consigné ici ; il ne rouvre pas la décision. Si le mainteneur voulait la rouvrir, le
  chemin à ajouter serait celui des barrières classiques, un lot de plus de `t3dd_gpu_d3d12`.

### 13.2 Risques

| Risque | Ce qui le lèverait |
|--------|--------------------|
| L'encodage par bandes coûte plus que l'encodage direct sur Metal | `bench/gpu-enregistrement` ; passes « directes » derrière la même API (§3.10) |
| Sous Metal, la concurrence de deux files n'apporte rien | B-GPU-3 ; la file reste repliée, sans changement d'appelant |
| Le tas de descripteurs Vulkan est peu porté par les pilotes en 2026, et lavapipe ne l'a peut-être pas | la chaîne de repli ; la CI joue au moins le chemin que lavapipe porte, et le profil simulé de chaque chemin |
| Les tas d'horodatages de Metal 4 rendent zéro (un fil de forum) | essai `timestamp_heap_returns_values`, repli au début et à la fin du command buffer |
| Une cible sans mémoire et les ensembles de résidence sous Metal 4 (un fil de forum) | essai `memoryless_attachment_validates` |
| `nextDrawable` peut attendre jusqu'à une seconde | l'acquisition est hors du rendu, bornée, comptée ; le chemin de la présentation le mesure |
| Une dérivée de `ash` cesse d'être entretenue | la crate-frontière est la seule touchée ; retour à `ash` ou génération des liaisons depuis le registre |
| Le trou des barrières renforcées à deux files | évité par construction (§3.9) ; essai sous WARP |
| Les machines macOS hébergées n'ont pas d'appareil Metal | l'étape `gpu-metal` sur la machine de mesure, rapportée à chaque porte |
| La réouverture après une perte de l'appareil échoue en boucle | `gpu.lost.max_reopens`, puis arrêt propre |
| Sous Metal, une notification d'événement partagé alloue dans le système à chaque armement | `bench/gpu-soumission` le relève ; une notification par file et par image en vol au plus, ou le repli à tranches (`gpu.watch.metal_mode`) |
| Sous Metal, réexécuter un tampon indirect coûte plus au GPU que réencoder la bande | `bench/gpu-enregistrement`, `bench/scene-immobile-gpu` ; `gpu.metal.kept_tape_icb = off` |
| La copie dans l'image de la couche Metal (`framebufferOnly` faux) coûte à l'affichage | `bench/gpu-presentation-copie` ; le chemin `compose` laisse la couche en cible seule |
| Un lot encodé jamais soumis ni jeté retient la clôture d'une époque, donc le rendu des objets | un lot natif est soumis ou jeté dans l'image où il est encodé (le nœud `SubmitTask` jette ce qu'il ne soumet pas) ; essai `release_refused_while_batch_open` |
| Une image employée sur une autre file sans `Handoff` en mode exclusif de Vulkan donne des valeurs fausses (« poison »), pas un appel invalide ; la barrière manquante entre accès déclarés est fermée en production (DEC-241) | le contrôle des accès déclarés refuse aussi un changement de file sans attente ; le coût du contrôle se publie par `bench/gpu-soumission` |
| La mémoire projetée pour le processeur n'est peut-être plus lisible après une perte de l'appareil | non vérifié ; nouveaux emprunts refusés après la perte ; lu au lot du diagnostic de chaque réalisation |
| Sous Metal, une ressource de son allocation propre n'est nommable qu'après le point de service qui suit sa création (amendement 2) | limite dite au contrat (§4) et au graphe de rendu (§13.6) ; l'appelant lit son état (`buffer_state`, `texture_state`) ; la création demande le point de service et celui-ci l'image suivante ; les ressources transitoires sont placées dans des tas, sans délai ; cas du jeu de conformité `own_allocation_named_in_its_creation_image` ; question 12 du §13.4 |
| Sous AppKit, une vue reçue qui héberge déjà une couche posée par son propriétaire ne doit pas recevoir notre vue fille, et rien ne la distingue d'une vue adossée (amendement 2) | `winit` 0.30.13 n'en fait pas (code lu) ; une autre bibliothèque ou une vue d'éditeur : non vérifié ; question 11 du §13.4 ; essai `metal_child_view_hosts_the_layer` sur la vue de `winit` |
| L'environnement d'Objective-C rend la page de la réserve de libération d'un fil, et chaque appel alloue (amendement 2) | les allocations du système relevées par `bench/gpu-enregistrement` et `bench/gpu-soumission` ; sinon, une réserve englobante ouverte par la boucle de chaque fil, demandée à `ordonnanceur.md` |
| Les essais d'allocation de la frontière Metal ne tournent pas en CI : les machines macOS hébergées n'ont pas de carte, et l'étape `bridge-alloc` y dit « skipped » (amendement 2) | la preuve est tenue par le contrôle complet d'avant fusion sur une machine qui a une carte, dit au rapport de chaque lot |
| La destruction de l'appareil retient l'arrêt du module jusqu'à `gpu.device.close_wait_ms` (amendement 2) | une seule attente bornée (le veilleur n'attend plus après elle) ; aucune attente sur un appareil perdu |
| Sous Direct3D 12, la priorité dynamique « au repos » est refusée ou change tout le groupe d'ordonnancement | tranches bornées, comme sous Metal (§3.9) ; la file de fond a son groupe à elle |

### 13.3 Ce qui n'a pas pu être vérifié dans la documentation des plateformes

Repris de §3.2 et du reste du design, en un seul endroit : l'exécution concurrente de deux
files Metal ; les maxima de sommets et de primitives d'un groupe de mesh sous Metal ; les
pipelines de mesh dans une archive binaire et l'invalidation des archives par une mise à jour du
système ; une borne de longueur de la plage d'un tampon indirect sous Metal 4 (celle de Metal 3,
16 384, est établie) ; si Metal alloue à chaque notification d'événement partagé posée ; le
coût chiffré de `framebufferOnly` à faux ; le délai d'expiration et les valeurs admises de la
couche de présentation Metal ; le nombre maximal d'instances des structures d'accélération
Metal ; les pilotes Vulkan qui portent le tas de descripteurs, les commandes générées EXT (hors
AMD), et `drawIndirectCount` ; l'état exact du trou des barrières renforcées dans le dernier kit
de Direct3D 12 et le niveau de pilote qui les porte ; la version de Windows qui porte la
priorité dynamique d'une file ; la copie dans une image de la chaîne d'échange DXGI et la page
du taux d'ombrage variable de Direct3D 12 (non relues aujourd'hui) ; ce que portent lavapipe et
WARP en 2026 ; la présence de Metal sur les machines macOS de GitHub ; Vulkan : budget mémoire,
mémoire paginable et priorités (non relus) ; si une barrière manquante est, sous Vulkan et
Direct3D 12, une valeur indéfinie ou un comportement indéfini de l'API ; les objets qu'un
pipeline exige vivants après sa création (signature racine, bibliothèque de pipelines,
disposition de pipeline) ; le fil qu'imposent les chaînes d'échange de Vulkan et de Direct3D 12 (sous Metal, lu : la vue sur le fil principal, la couche libre de passer d'un fil à l'autre, amendement 2) ;
la resoumission d'une liste encore en vol sous Direct3D 12 ; la mémoire projetée et la
destruction des objets après une perte de l'appareil ; la couverture réelle de `mtl-rs` (documentation non
construite) ; la fusion automatique de passes par le pilote Apple (aucune page ; on ne s'y fie
pas). **Ajouts de l'amendement 2** (Metal) : que l'environnement d'Objective-C garde la page de
la réserve de libération d'un fil (lu dans son code source, pas un contrat documenté) ; si un
ensemble de résidence retient ses allocations (la fiche ne le dit pas ; rien n'en dépend) ;
l'étage auquel compte l'écriture des attaches d'une passe de rendu pour une coupure qui suit
(P139) ; ce que rend la création d'un tas trop grand (P7) ; la règle de résidence de l'accès par
indice sous Metal 3 ; l'emploi concurrent d'une ressource sans la changer, le passage d'un
allocateur de Metal 4 ou d'une table d'arguments d'un fil à l'autre, et l'image à présenter sur
un autre fil (P171, P174, P177, P179) ; si une vue reçue sous AppKit héberge déjà une couche
posée par son propriétaire (aucune API publique lue ne le dit ; `winit` 0.30.13, lu, n'en fait
pas) ; l'effet d'une vue fille de plus sur la composition et la latence de présentation ; ce que
deviennent, sous une vue fille, les zones de suivi et les curseurs que la vue reçue a posés ;
qu'entre deux sœurs le test des clics essaie d'abord celle du dessus ; qu'une file retienne un
command buffer validé de Metal 3, ou un allocateur de Metal 4 rendu en vol (la garde reste,
§3.10) ; qu'une ressource placée retienne son tas (P182) ; que les files retiennent un ensemble
de résidence attaché (P183). **Ajouts de l'amendement 3** (Metal, fiches lues le 2026-11-28) :
qu'un réglage du lien d'affichage (`isPaused`, `preferredFrameLatency`,
`preferredFrameRateRange`) soit permis hors du fil principal (aucune fiche ne parle des fils ; le
fil principal est gardé) ; les bornes de la plage de cadences (P155) ; qu'un command buffer créé
sans références retenues, un command buffer de Metal 4 ou une file de Metal 4 retienne l'événement
qu'il attend ou signale (P184 ; la possession rend la question sans objet) ; le moyen, sans
dépendance neuve ni `unsafe` de plus, de savoir qu'un processus n'a pas de session graphique (le
binaire d'essai de la surface, §12 : seule piste lue, `SessionGetInfo` du cadre Security) ; le fil
où le système appelle le délégué du lien (P189), et qu'`objc2` compare la signature de sa méthode
à celle du protocole (P188) ; qu'une couche garde son dernier contenu quand la surface est lâchée
hors du fil principal (§3.20) ; que le canal de la bibliothèque standard n'alloue ni ne verrouille
sur ce chemin (lu dans son code, pas un contrat). **Ajouts de l'amendement 4** : qu'une présentation
à une heure d'une image prise par `nextDrawable` sur une couche qui a un lien, ou après une durée
minimale, provoque aussi l'assertion (la fiche ne parle que des méthodes « qui visent une heure
donnée » avec le lien ; voie prudente, tout est refusé) ; la base de temps des heures d'une mise à
jour du lien ; que le réveil de la bibliothèque standard n'alloue ni ne verrouille (lu dans son
code, pas un contrat). **Ajouts de l'amendement 5** : la durée de validité du pointeur de
`contents()` (P190) ; qu'une file de Metal 4 puisse perdre l'ensemble de résidence
de la couche pendant qu'un lot qui nomme une image est en vol (P180, voie prudente) ; que la boucle
de l'application serve la file principale de `dispatch2`, et qu'un message `setPaused` soit permis
pendant l'appel du délégué (§3.20) ; qu'un lien batte sans écran, et que les essais de la surface
tournent sans session graphique (§12) ; sous Metal 4, que la barrière de file posée au milieu d'une
passe ne soit pas déplacée après la commande qui la suit (la documentation dit que Metal « peut
déplacer le point exact » sans dire dans quel sens ; voie prudente écrite au §3.9) ; qu'une attente
de fence de Metal 3 attende toutes les mises à jour d'avant de la file (« relevant », lu et
interprété, §3.9) ; la cadence préférée absente donnée au lien comme 0 (la
valeur « aucune » de l'initialiseur facultatif de `CAFrameRateRange`), éprouvée par l'essai qui
crée un lien sans cadence préférée ; une exception d'Objective-C levée quand AppKit est chargé
après l'ouverture de l'appareil et d'une couche, cause non trouvée (`metal-L1` ou `presentation-L2`
essaie l'ordre « appareil ouvert, puis fenêtre ») ; la compilation du chemin UIKit (§12) ; les
règles de destruction de l'appareil après ses chaînes sous Vulkan et Direct3D 12 (P194, lots
`vulkan-pont-L1`, `d3d12-pont-L1`) ; que deux encodeurs de deux fils mettent à jour la même fence
de file en même temps (la fence est déclarée `Sendable` par Apple ; la règle d'un encodage
concurrent qui la nomme n'est pas écrite). **Ajouts de l'amendement 6** (fiches lues le
2026-11-29) : qu'un command buffer de Metal 3 à références retenues tienne aussi la fence et
l'événement qu'il nomme (l'en-tête dit « les objets dont il a besoin », la fiche « les
ressources » : interprété, gardé par les essais sous la validation de Metal, §12) ; qu'un objet que
Metal ne voit pas dans le command buffer (atteint par la table seulement, résident par l'ensemble
de la file ; le tas d'une ressource placée) puisse être rendu à la valeur atteinte, avant l'état
`completed` (la carte a fini les commandes d'avant le signal, fiche d'`encodeSignalEvent` ; aucune
fiche ne dit que Metal 3 le tienne pour employé : interprété, même garde) ; sous Metal 4, que le
signal de la file soit la fin documentée d'un command buffer (fiche de `signalEvent(_:value:)` :
« une fois fini tout le travail de la carte d'avant ce point » ; aucun état de fin propre à un
command buffer de Metal 4, et le rappel de `MTL4CommitOptions` ne dit pas quand il part :
interprété ; la validation n'a rien relevé sur ce chemin, 0 fois sur 52) ; le coût des retenues de
Metal 3, et les allocations que Metal y fait (`bench/gpu-soumission`).

Depuis l'amendement 7 : que `operatingSystemVersion` rende sous visionOS la numérotation de visionOS
(2.x) et non celle d'iOS (la fiche ne le dit pas ; P2) ; quels modèles d'Apple TV et de casque
portent une puce de la famille Apple7 ou plus ; le chemin UIKit sous tvOS et visionOS, compilé depuis DEC-254 et jamais exécuté (§13.1 ; niveau 2 de Rust, retouches de l'amendement 7) ; les pages des extensions de liaison
d'OpenXR, `XR_KHR_vulkan_enable`, `XR_KHR_vulkan_enable2` et `XR_KHR_D3D12_enable` (qui crée
quoi, les versions, la synchronisation de la file sous Direct3D 12, les états attendus d'une
image rendue au runtime sous Direct3D 12 ; P196, P197, P199, P200) ; quels runtimes offrent
`XR_KHR_vulkan_enable` à côté d'`XR_KHR_vulkan_enable2` ; qu'aucune voie sûre de la crate
`openxr` ne rende une session typée depuis les espaces ou les jeux d'actions (P197) ; les marques
`Send` du flot d'images et de l'attente d'image de la crate (la session et les chaînes sont
`Send` et `Sync` par les traits automatiques quand leur API l'est, docs.rs, lu).

Depuis les retouches de l'amendement 7 : **quelle version `operatingSystemVersion` rend à un
binaire d'iOS qui tourne sur un Mac ou sur le casque** (Apple ne l'écrit pas ; des développeurs
rapportent celle d'iOS, forum d'Apple, fil 742432) : sans effet sur le plancher, qui se lit par
`objc2::available!` (la version d'iOS que l'hôte porte, `kern.iossupportversion`), mais à
constater au premier lot qui fait tourner un tel binaire ; que le système ne lance pas un
binaire sous sa cible de compilation (ce sur quoi la macro se fonde quand elle rend « vrai » sans
rien lire) ; les règles de Direct3D 12 et de `XR_KHR_vulkan_enable2` que P201, P202 et P203
nomment ; la vie de la couche des services de composition, l'ordre entier de leur boucle, la vie
de leurs textures et la file de la couche sous Metal 4 (P204 à P206) ; comment une application en
Rust reçoit la couche hors d'une scène SwiftUI (`presentation.md`) ; quels messages natifs de la
couche Metal ne sont pas sur chacun des systèmes où ils sont compilés, au-delà des trois faits de
la carte déjà rangés (P207, la relecture de `metal-pont-L1`).

**Amendement 8, ce qui reste non vérifié** : ce que Metal fait d'une image du lien lâchée sans
présentation sur le fil principal, quand une plus récente la remplace (P157, comme avant : la même
image était lâchée, la neuve au lieu de l'ancienne) ; que `force_push` reste sans verrou d'une
version à l'autre de `crossbeam-queue` (un fait de son code, pas un contrat écrit) ; que la plus
longue suite de command buffers d'un même `commit(_:count:)` n'ait pas de borne chez Apple (aucune
n'est écrite ; l'essai `single_commit_per_submission` en passe une de plus de lots que de workers) ;
le gain de temps du processeur d'un appel par envoi au lieu d'un par lot, et celui d'une lecture
des heures par tour (`bench/gpu-soumission`, `bench/pacing`) ; la durée de l'animation implicite
d'une sous-couche sous UIKit, et qu'AppKit n'en fasse pas sur la couche qu'il héberge (la
transaction sans actions vaut sur les deux chemins, sans rien supposer) ; la règle de Vulkan sur le
décalage d'une copie d'un tampon vers une image (lot `vulkan-pont-L1`).

### 13.4 Questions pour le mainteneur

Les questions 1 à 9 sont **toutes tranchées** par le mainteneur le 2026-11-27 (DEC-241, DEC-242) :
sa réponse suit chaque question, et les options non retenues restent écrites, comme écartées.
Les questions 10, 11 et 12 (amendement 2 : le plancher de tvOS et de visionOS ;
la vue de fenêtre qui héberge déjà une couche ; l'image neutre sous Metal) sont **tranchées** le 2026-11-29 (DEC-252). Recommandation en premier, sauf aux questions 3 et 8, qui n'en avaient pas (la conduite
du chantier ; la règle du projet contre son coût) ; pour chacune, en une phrase simple, ce que le
choix change pour vous.

1. **Quelles liaisons Vulkan, puisque `ash` 0.38 n'a pas les extensions décidées ?** Ce que ça
   change pour vous : sur Windows, Linux et Android, le moteur a tout de suite le mode de
   liaison le plus rapide décidé en DEC-158, ou il l'attend.
   (a) **Recommandé** : `tracel-ash`, dérivée entretenue par une entreprise, à version exacte,
   derrière la crate-frontière Vulkan, et retour à `ash` dès qu'il publie : seule la
   crate-frontière dépend du choix. (b) `jay-ash`, plus à jour mais tenue par une personne et
   changeante chaque semaine. (c) `vulkanalia`, générée du registre, tenue par une personne,
   moins à jour (février 2026), avec une API à elle : changer plus tard réécrirait la
   crate-frontière. (d) Générer nos propres liaisons depuis le registre de Khronos par une
   commande de l'outillage : aucune dépendance de tiers, un lot de plus. (e) Rester sur `ash`
   0.38 et mettre le tampon de descripteurs en tête jusqu'à sa prochaine publication : contraire
   à DEC-158.
   **Réponse du mainteneur (DEC-241)** : (a), `tracel-ash` 0.39.5 à version exacte, derrière la seule crate-frontière Vulkan (§10) ; (b) à (e) sont écartées.
2. **Que faire quand la carte graphique « se perd » (pilote planté, carte retirée) ?** Ce que
   ça change pour vous : le joueur garde sa partie après une courte coupure de l'image, ou le
   jeu s'arrête proprement.
   (a) **Recommandé** : écrire le rapport, puis rallumer le module `gpu` et ceux qui en
   dépendent, au plus `gpu.lost.max_reopens` fois par session (3 par défaut) ; la durée de la
   coupure se mesure par l'essai `device_lost_reopens_modules` sur la machine de mesure, aucun
   chiffre n'est promis avant. (b) Écrire le rapport et arrêter proprement le jeu.
   **Réponse du mainteneur (DEC-241)** : (a), rouvrir et continuer (§3.21) ; (b) reste une valeur de `gpu.lost.policy`, sans être le défaut.
3. **Le code de P2 peut-il partir avant la porte de P1 ?** (DEC-240 demande de poser la
   question à cette première porte de P2.) Ce que ça change pour vous : l'image d'essai à
   l'écran arrive plus tôt, contre des agents de plus qui compilent en même temps que la fin de
   P1. Les faits, pour décider (§14 : ce que chaque lot emploie de P1) : `metal-pont-L1`,
   `vulkan-pont-L1` et `d3d12-pont-L1` n'emploient **rien** de P1 ; `gpu-L1` emploie
   `t3dd_module` (`ModuleDefinition`, `PreparedModule`, `RunningModule`,
   `ModuleDeclarations`), qui n'est **pas encore** dans le code de `develop` le 2026-11-27 ; les
   autres types de P1 que le chemin du premier aperçu emploie y sont déjà (liste au §14).
   Aujourd'hui, la neuvième place de DEC-240 ne sert qu'à un agent qui ne compile rien.
   (a) Les crates-frontière seules partent avant la porte de P1 : elles n'attendent rien de P1 ;
   cela demande une place qui compile, prise sur les huit de DEC-238 ou ajoutée par vous en
   changeant DEC-240. (b) Les crates-frontière et `gpu-L1` à `gpu-L4`, dès que `t3dd_module` est
   fusionné : même demande de place, et ces lots suivent les lots de P1 qu'ils emploient.
   (c) Attendre la porte de P1 pour tout le code de P2 : rien ne change à DEC-240.
   Ce design ne recommande rien ici : c'est une décision sur la conduite du chantier.
   **Réponse du mainteneur (DEC-241)** : (a), les trois crates-frontière seules partent avant la porte de P1, sur deux places de plus (DEC-242), la crate Metal en premier (§14) ; (b) et (c) sont écartées.
4. **Quels Mac et iPhone au minimum : quelle famille de GPU Apple, et les Mac à processeur
   Intel (famille Mac2), absents des tables de fonctionnalités d'Apple de 2026 ?** Ce que ça
   change pour vous : la liste des Apple qui lancent le jeu, contre des lots de plus pour les
   plus anciens. (a) **Recommandé** : famille Apple7 au moins (la recommandation de l'étude GPU,
   que DEC-158 n'a pas fixée), Mac à processeur Intel refusés par leur nom ; on rouvre la
   question si une machine de mesure de ce genre arrive. (b) Apple6 au moins : quelques chemins
   Metal 3 de plus, conçus sans être mesurés. (c) Écrire aussi le chemin Metal 3 à mémoire
   séparée des Mac Intel : quelques lots de plus, conçus sans être mesurés.
   **Réponse du mainteneur (DEC-241)** : (a), famille Apple7 au moins, Mac à processeur Intel refusés par leur nom (§3.6) ; (b) et (c) sont écartées.
5. **Quelle version minimale des systèmes Apple ?** Ce que ça change pour vous : les
   utilisateurs d'un macOS ou d'un iOS plus ancien ne peuvent pas lancer le jeu, contre un
   chemin Metal 3 plus simple. Faits lus (A13) : les ensembles de résidence demandent macOS 15
   et iOS 18 ; l'attente bornée d'un événement partagé, macOS 12 et iOS 15 ; Metal 4, macOS 26
   et iOS 26. (a) **Recommandé** : macOS 15 et iOS 18 au moins : le chemin Metal 3 a toujours
   ses ensembles de résidence, et la déclaration de nos tas par encodeur n'a pas à être écrite.
   (b) macOS 12 et iOS 15 : le chemin Metal 3 déclare ses tas par encodeur, un morceau de lot
   de plus. (c) macOS 26 et iOS 26 seulement : plus de chemin Metal 3 du tout, contraire à
   DEC-158.
   **Réponse du mainteneur (DEC-241)** : (a), macOS 15 et iOS 18 au moins (§3.6, §3.7) ; (b) et (c) sont écartées.
6. **Le module `offload` (qui déplace du travail entre processeur et carte graphique) est-il
   pris par défaut dans un nouveau projet ?** Ce que ça change pour vous : un nouveau jeu
   profite tout de suite du temps libre de la carte graphique, contre un module de plus dans le
   jeu livré tant que l'auteur ne le retire pas. (a) **Recommandé** : oui, actif par défaut ;
   éteint, il ne coûte rien, et sans tâche à double version il ne lit que deux compteurs par
   image ; il faut alors amender `core.md` (§13.6). (b) Non : l'auteur le prend quand il a du
   travail à déplacer.
   **Réponse du mainteneur (DEC-241)** : (a), actif par défaut ; l'amendement de `core.md` est demandé mot pour mot (§13.6).
7. **Quel seuil pour C-5, la scène immobile, côté carte graphique ?** La règle 05 vous le fait
   fixer. Ce que ça change pour vous : quand rien ne bouge, la carte graphique ne travaille
   (presque) pas, ce qui économise la batterie et la chaleur, et le banc le vérifie à chaque
   porte. (a) **Recommandé** : sans redessin, 0 soumission, 0 réveil du fil de veille et 0 µs de
   carte graphique par seconde ; avec redessin à la cadence de l'écran, au plus une soumission
   par image présentée et au plus 2 % de la période en temps de carte graphique (la copie ou la
   passe de sortie). (b) Seulement « sans redessin » ; le cas avec redessin se fixe en P3, avec
   le renderer.
   **Réponse du mainteneur (DEC-241)** : (a), les deux seuils (§12) ; (b) est écartée.

8. **Une barrière oubliée dans une passe : la refuse-t-on aussi en production ?** Ce que ça
   change pour vous : soit le jeu livré ne paie rien de plus, mais une erreur d'écriture des
   coupures (par le render graph ou par un module qui enregistre lui-même une passe) peut,
   d'après les spécifications, faire faire au pilote n'importe quoi, jusqu'à l'arrêt du jeu ;
   soit on paie un petit contrôle à chaque image, ou on change qui écrit les coupures, et cette
   erreur devient impossible pour tout ce qui est déclaré. **Ce que disent les spécifications
   lues** (§10, table par classes) : sous Vulkan, une dépendance manquante est une course, que
   les applications « doivent » éviter, et un emploi incorrect de l'API a un comportement
   « indéfini, qui peut aller jusqu'à l'arrêt du programme » ; sous Direct3D 12, les états
   doivent concorder, sans conséquence écrite ; Metal 4 laisse les dangers à l'application.
   Ce design ne recommande rien : c'est la règle du projet (aucune fonction sûre ne mène à un
   comportement indéfini) contre son coût.
   (a) **Une limite déclarée**, vérifiée seulement en développement par le vérificateur strict :
   aucun coût en production. D'après les textes lus, elle **laisse une fonction sûre mener
   l'API à un comportement indéfini** (Vulkan l'écrit ; Direct3D 12 ne dit pas la conséquence) :
   elle enfreint la règle du projet, et ce choix serait une exception écrite à cette règle.
   (b) **Un contrôle des accès déclarés gardé en production** : à la soumission, en série, pour
   chaque ressource déclarée par l'en-tête d'une passe, une lecture de son dernier accès (étage,
   accès, file), deux ou trois comparaisons contre les coupures reçues, une écriture : environ
   cinq opérations par ressource déclarée et par passe (estimation : 50 passes de 10 ressources,
   quelques milliers d'opérations par image, non mesuré). Il ne voit pas un accès **non
   déclaré** (un shader qui lit par indice une ressource que la passe n'a pas déclarée), qui
   reste dans la classe « ce que fait la carte ».
   (c) **Les coupures ne s'écrivent plus à la main** : `PassRecorder::cuts` cesse d'être public ;
   la frontière déduit elle-même les coupures des accès que chaque passe déclare, une fois par
   graphe compilé (hors image : le travail que le render graph fait déjà à sa compilation passe
   dans la frontière), et rend un plan validé ; chaque bande porte le rang de sa passe dans ce
   plan, et la soumission vérifie que la suite soumise est celle du plan : une comparaison par
   bande en régime. Ce n'est pas tout à fait sans coût : un graphe qui change à chaque image se
   recompile à chaque image, et ce coût entre alors dans l'image ; il ne voit pas non plus un
   accès non déclaré ; et il demande l'accord de `render-graph.md`, qui cède le calcul des
   coupures. **Elle demande aussi une seconde exception, à une autre règle** : les
   crates-frontière n'ont « aucune logique du moteur » (`07-conventions-rust.md`) ; déduire les
   coupures des accès déclarés, c'est le calcul du render graph, qui entrerait dans les trois
   crates-frontière. Vous liriez donc deux exceptions à vos règles, ou aucune selon la voie.
   **Ce que la voie (c) changerait dans ce design**, si elle était choisie : `PassRecorder::cuts`
   et le type `SyncCut` (§4) cessent d'être publics ; le format des bandes (§3.10) n'a plus de
   mots de coupures écrits par l'appelant, mais le rang de la passe dans le plan validé ; le
   §13.6 ne demande plus à `render-graph.md` d'émettre les coupures, mais de donner à la couche
   son graphe compilé (passes, ressources, accès déclarés, ordre) et de recevoir le plan validé ;
   la chaîne des dispositions du §3.9 devient une partie du plan ; les lots touchés sont
   `gpu-L3` (format des bandes, vérification du plan à la soumission), `gpu-L5` (le
   vérificateur ne juge plus que les accès non déclarés qu'il voit en développement), les lots
   L1 des trois crates-frontière (le calcul du plan), et les lots du render graph.
   La même question couvre la part de même nature de la classe « ce que fait la carte » (accès
   hors bornes sans robustesse, case lue pendant sa mise à jour, indice du niveau 2 qu'un autre
   shader récrirait après notre noyau, P144) : aucune des trois voies ne la
   ferme ; seules les fonctions de robustesse des API, demandées partout où elles existent, la
   bornent.
   **Réponse du mainteneur (DEC-241)** : (b), le contrôle des accès déclarés gardé en production (§3.9) ; (a) et (c) sont écartées. Ce qu'il ne voit pas (un accès non déclaré) reste la limite connue du mainteneur.

9. **Relit-on, au lancement suivant, le cache de pipelines que le pilote a produit sur la
   machine du joueur ?** Ce que ça change pour vous : relu, le jeu démarre vite et ne saccade pas
   en recompilant ses pipelines à chaque lancement ; pas relu, chaque lancement recompile au
   chargement ce que les archives préparées ne couvrent pas. **Ce qui est tenu dans les deux
   cas** : la frontière seule écrit et relit le fichier, n'y écrit que des octets rendus par
   l'API, et un fichier abîmé, tronqué ou d'une autre carte donne un cache vide (§3.14). **Ce
   qui ne l'est pas** : un fichier modifié exprès, avec son empreinte refaite, par un programme
   ou par du code du jeu qui écrirait ce dossier par le système de fichiers ; sous Vulkan, ces
   octets « doivent » venir de l'API, et un emploi incorrect a un comportement indéfini. C'est la
   même confiance que celle faite au binaire du jeu et aux caches que les pilotes gardent
   eux-mêmes sur ce disque.
   (a) **Recommandé** : le relire, et déclarer cette limite comme la confiance faite aux
   fichiers installés et au dossier de cache de l'utilisateur ; le temps de lancement gagné
   n'est pas mesuré (`bench/pipelines-chargement`, à froid contre à chaud, le chiffrera).
   (b) Ne jamais le relire : la règle tient à la lettre ; chaque lancement recompile au
   chargement les pipelines que les archives préparées ne couvrent pas (sous Vulkan et
   Direct3D 12, presque tous, puisque leurs binaires dépendent du pilote) ; le temps ajouté
   n'est pas mesuré (même banc).
   **Réponse du mainteneur (DEC-241)** : (a), le cache est relu et la limite déclarée (§3.14) ; (b) est écartée.

10. **(Tranchée le 2026-11-29, DEC-252 ; posée par l'amendement 2, ligne 12.) Le moteur s'ouvre-t-il sur Apple TV (tvOS) et sur le
    casque d'Apple (visionOS) ?** Ce que ça change pour vous : un jeu fait avec le moteur peut
    tourner, ou non, sur ces deux appareils ; aujourd'hui, la couche graphique y refuse de
    démarrer, en le disant. Le plancher validé (DEC-241) ne nomme que macOS 15, iOS 18 et
    iPadOS 18.
    (a) **Recommandé** : ajouter **tvOS 18 et visionOS 2**, sous la même famille de carte
    (Apple7). Raisons : les ensembles de résidence, qui fondent le plancher actuel, existent dès
    ces versions (fiche `MTLResidencySet`, lue le 2026-11-27) ; le chemin visionOS est déjà
    décidé, écrit avec OpenXR et bloqué sans appareil (DEC-184, DEC-142) ; aucune fonction n'est
    absente faute d'une machine (DEC-142). Ce que cela demande au reste du design :
    - la table des chemins (§3.5) : sa colonne d'Apple devient « macOS, iOS, iPadOS, tvOS,
      visionOS (Metal) » ;
    - la poignée de fenêtre (§3.20, P169) : la sorte UIKit est acceptée aussi sous tvOS et
      visionOS, avec la même attache en sous-couche (P170) ;
    - `APPLE_SYSTEM_FLOOR` prend les deux versions ; `APPLE_BUFFER_COPY_ALIGNMENT` est déjà la
      valeur la plus stricte, partout (§9) : rien à changer ;
    - le jeu de conformité tourne sur ces systèmes quand une machine les porte ; d'ici là,
      conçu sans être mesuré ;
    - le code `gpu.system_floor_undecided` est retiré, et les passages qui disent « non décidé »
      sont repris : §3.6 (plancher), §9 (constantes et codes), §13.1, P2, F2 et l'essai
      `undecided_apple_system_is_refused_by_name`, qui devient un essai du plancher ;
    - ce que la famille Apple7 laisse de côté sur ces appareils : d'après la fiche des familles
      (*Metal Feature Set Tables*, page 2, lue), une puce A12 est Apple5 et une A15 est Apple8 ;
      un appareil à puce A12 reste donc refusé. Quels modèles d'Apple TV portent quelle puce
      n'est pas vérifié ici.
    (b) Garder le plancher de DEC-241 : tvOS et visionOS restent refusés par leur nom
    (`gpu.system_floor_undecided`) ; le chemin visionOS de DEC-184 n'a pas de couche graphique
    où s'ouvrir tant que (b) tient. Rien d'autre ne change.
    **Avant la réponse** : (b) s'appliquait, sans constante de version pour ces deux
    systèmes dans le code.
    **Réponse du mainteneur (2026-11-29, DEC-252)** : (a), tvOS 18 et visionOS 2 entrent au plancher, sous la même famille de carte (Apple7) ; conçus sans être mesurés tant qu'aucun appareil ne les porte ; portée au corps par l'amendement 7 (§3.5, §3.6, §3.20, §9, §13.1, P2, P169, P170, F2) ; (b) est écartée.
11. **(Tranchée le 2026-11-29, DEC-252 ; posée par l'amendement 2, ligne 17.) Sous macOS, que faire d'une vue de fenêtre qui porte
    déjà une couche posée par son propriétaire ?** Ce que ça change pour vous : le moteur dessine
    dans sa propre petite vue, posée sous les autres vues de la fenêtre ; une vue qui « héberge »
    déjà sa propre couche ne doit pas recevoir de vue en plus (règle d'Apple), et rien ne permet
    de la reconnaître. La bibliothèque de fenêtres retenue (`winit` 0.30.13, code lu) ne fait pas
    de telles vues.
    (a) **Recommandé** : accepter la limite, dite au §3.20 et au §13.2. Raison : la bibliothèque
    retenue n'en fait pas, et un éditeur pose ses vues à côté de celle du moteur. Coût : rien.
    (b) Demander à `presentation.md` que la couche des fenêtres crée, pour chaque surface, une vue
    faite pour elle, que le moteur reçoit : la limite disparaît. Coût : une vue de plus que
    `presentation.md` crée et tient, et un amendement de ce design-là.
    **Avant la réponse** : (a) s'appliquait.
    **Réponse du mainteneur (2026-11-29, DEC-252)** : (a), la limite est acceptée, dite au §3.20 et au §13.2 ; (b) est écartée.
12. **(Tranchée le 2026-11-29, DEC-252 ; posée par l'amendement 2, ligne 11.) Sous Metal, une ressource neuve peut-elle montrer une
    image neutre pendant une image ?** Ce que ça change pour vous : sur Mac et iPhone, une texture
    ou un tampon de grande taille, créé à part (hors des grands blocs de mémoire), n'est
    utilisable par la carte qu'après le point de service qui suit sa création. Sous Windows,
    Linux et Android, pas de délai. Les ressources du graphe de rendu, placées dans les grands
    blocs, ne sont pas touchées.
    (a) **Recommandé** : garder ce délai, dit au contrat.
    - Ce que voit le joueur : si la ressource sert dans l'image même où elle est créée, cette
      image montre une texture neutre à sa place (ou ne fait pas la copie qui la remplit), puis
      l'image suivante, demandée tout de suite, est juste ; une ressource chargée en fond avant
      d'être employée, le cas ordinaire, ne montre rien de tel.
    - Ce que cela coûte : rien sur le chemin d'une image ; quand c'est arrivé, un réveil par
      création et une image de plus, une fois.
    - Raison : c'est la seule option sans aucun coût par image ; le délai ne touche que les
      grandes ressources propres employées dans l'image de leur création, et l'appelant peut le
      voir (`buffer_state`, `texture_state`).
    (b) Un ensemble de résidence porté par chaque lot, pour les seules commandes qui nomment la
    ressource (copie vers elle, cible).
    - Ce que voit le joueur : la copie qui remplit la ressource se fait dès l'image de création ;
      les shaders qui la lisent par indice voient encore la texture neutre pendant une image.
    - Ce que cela coûte : par lot qui nomme une ressource neuve, une validation d'ensemble et son
      attache à la soumission (non mesuré, `bench/gpu-soumission`) ; une liste bornée par lot et
      un compte par ressource, en mémoire.
    - Ce que cela rouvre : §3.8 (la règle), §3.10 (les pièces d'un lot portent leur ensemble),
      P27 et P180 (le rendu d'une ressource tenue par l'ensemble d'un lot), la seconde partie de
      `metal-pont-L1`, ses essais.
    (c) Un ensemble de résidence par file, que chaque soumission vide de ses ressources neuves
    sous son jeton.
    - Ce que voit le joueur : rien, aucun délai.
    - Ce que cela coûte : une lecture atomique par soumission et par file, toujours ; une
      validation d'ensemble par soumission dans une image qui crée une telle ressource (non
      mesuré, `bench/gpu-soumission`).
    - Ce que cela rouvre : P29 et P175 (les méthodes de cet ensemble ne sont plus appelées par le
      seul point de service, mais par la soumission sous le jeton de sa file, qui le possède),
      P180, P183, §3.11 (la soumission), §3.12 (le retrait, fait sous le jeton au point de
      service), la seconde partie de `metal-pont-L1`, ses essais ; un mécanisme de plus.
    **Avant la réponse** : (a) s'appliquait.
    **Réponse du mainteneur (2026-11-29, DEC-252)** : (a), le délai d'une image est gardé pour une grande ressource créée à part sous Metal, dit au contrat (§3.8, `buffer_state`, `texture_state`) ; (b) et (c) sont écartées.

### 13.5 Questions pour le lecteur de specs

1. `rhi.md` §6 dit l'acquisition de l'image Metal faite sur le fil qui encode les commandes natives, « établi par
   la chaîne d'appels plutôt que par une exécution » : une observation de l'application
   lancée (DEC-068) le confirmerait-elle ? Le design s'en garde de toute façon (§3.20) ; la
   comparaison de latence (C-7) en dépend.
2. `rhi.md` RHI-F13 : les signets du rapport d'erreur d'encodeur viennent-ils des groupes de
   débogage ? Utile pour dire, au rapport de P2, ce que le moteur étudié rapporte d'une panne
   Metal face à nos marqueurs.
3. `presentation-et-latence.md` : quel est le nombre d'images de la couche Metal que le moteur
   étudié demande, et change-t-il avec la synchronisation verticale ? Il fixe la latence de
   comparaison de C-7.

### 13.6 Ce que ce design demande aux autres designs

**`presentation.md`** (P2, juste après celui-ci) :

- créer la fenêtre et donner à `GpuDevice::create_surface` un objet qui réalise
  `SurfaceWindow` (poignées de fenêtre et d'écran de `raw-window-handle` 0.6) **et garde la
  fenêtre native en vie** tant que la surface le possède (§3.20, §10 invariant 4) : sa fenêtre
  elle-même, ou un objet de sa fenêtre qui la retient ;
- détruire la surface dès que le système retire la fenêtre native (Android en arrière-plan,
  poignée « indisponible »), avant de lui rendre la main, et la recréer au retour (§3.20) ;
- publier la plus haute cadence des écrans lus, comme fait du registre (par exemple
  `display.max_refresh_hz`, nom à son choix), que lit la règle de `gpu.timing.history_images` ;
- choisir le fil qui acquiert et présente, l'heure de l'acquisition (au dernier moment), le
  mode, le nombre d'images en vol (au plus `gpu.images_in_flight_capacity` − 1), et appeler
  `GpuSurface::present` avec l'image de sortie ; décrire la passe finale de sortie (tonalité,
  espace, transfert, interface) que `present` compose (chemin `compose`, qui demande un shader
  et laisse la couche Metal en cible seule) ; le premier aperçu, sans shader, passe par le
  chemin `copy` (§3.20) ;
- bâtir son `PresentationClock` à partir de `presented_times` et de l'horloge GPU étalonnée ;
  lire les comptes de la surface (images perdues) ;
- borner les images en vol par `GpuDevice::completed` et `arm_wake`, jamais par une attente ;
- porter l'exemple `examples/p2-fenetre`, qui montre l'image de `p2-image-d-essai` dans une
  fenêtre ;
- porter le module `xr` (T-XR-1, T-XR-2) : il ouvre l'appareil avec les contraintes du runtime
  (`DeviceOptions`) et crée des surfaces faites des images du runtime ;
- savoir qu'une image sautée faute de réserve n'acquiert aucune image de la chaîne (§3.10), et
  qu'une image acquise non présentée est tenue par la surface et reprise à l'image suivante
  (§3.20) : la présentation n'a rien à rendre au système ;
- déclarer son fil de présentation à l'ordonnanceur avec son occupation ;
- (amendement 3, ligne 1) sous Apple, régler le lien d'affichage par le `DisplayLinkControl` que
  rend `display_link`, sur le fil principal, sans prêter la surface (sa demande restante 1, tenue),
  et détruire la surface d'une fenêtre sur le fil principal, ce que son protocole fait déjà (la
  surface prêtée n'est pas rendue) : c'est ce qui finit le lien avec elle ;
- (amendement 5, ligne 13) porter à `bench/pacing` (le banc de C-6 de `presentation.md`) le cas « garde des images présentées contre
  sans garde » sous Metal : `maximumDrawableCount` à 2 puis à 3, avec et sans lien,
  `gpu.metal.presented_times` à `keep` puis à `estimate` ; il relève les acquisitions qui attendent
  ou qui expirent et les mises à jour du lien sans image ;
- (amendement 7, la liaison d'OpenXR, DEC-251 ; à porter dans `presentation.md` par l'agent qui
  conduit, DEC-233) accorder le module `xr` et `t3dd_openxr_bridge` à ce qui est écrit au §3.20,
  « la session d'un casque » :
  - la session se crée par `create_xr_session` de la réalisation Vulkan ou Direct3D 12 de
    l'appareil ouvert (sous l'option `xr` de ces crates, que seule `t3dd_xr` active), pas par une
    méthode de `GpuDevice` : `t3dd_gpu` ne nomme aucun type d'OpenXR ;
  - `XrSessionParts` donne une **enveloppe de la session** (`XrSession` : commencer et finir la
    session, demander la sortie, jeux d'actions, espaces, vues situées ; pas de création de
    chaîne d'images), **l'attente d'image** telle quelle (`openxr::FrameWaiter`), **le flot
    d'images derrière le jeton de soumission** (`XrFrameGate` : `begin`, `end(display_time,
    views, blend)`, qui construit les couches de projection sur les chaînes que la frontière
    tient ; `gpu.queue_busy` si le jeton est tenu, l'appel se refait sur `t3dd-xr-frame`) et la
    surface du runtime ; FX4 de `t3dd_openxr_bridge` garde l'attente d'image et ne reçoit
    plus le flot de la crate ; une crate-frontière n'employant aucune crate du moteur, c'est
    `t3dd_xr` qui commence et finit l'image sur `XrFrameGate` (`presentation.md` amendement 2,
    §3.17) ;
  - l'instance d'OpenXR active `XR_KHR_vulkan_enable` quand le runtime l'offre, et
    `XR_KHR_vulkan_enable2` sinon (FX2) : la première laisse la frontière Vulkan créer seule son
    instance et son appareil ;
  - les exigences du runtime passent à `t3dd_gpu` comme de simples valeurs
    (`DeviceOptions::runtime`, `RuntimeConstraints`) ; l'allumage du module `xr` peut rouvrir une
    fois le module `gpu` ;
  - PX6 : la session de la crate tient son instance (`SessionInner`, source de `openxr` 0.22.0, lu
    le 2026-11-29) ; l'essai `xr_session_refused_until_audited` est à `gpu.md` (§12) ;
  - (retouches de l'amendement 7) **la reprise après `gpu.queue_busy`** de `XrFrameGate` et
    d'une surface de runtime (§3.20, point 4) : `t3dd-xr-frame` cède son tour et refait
    l'appel, jusqu'à une borne tirée de l'heure d'affichage prédite moins une marge, qui est un
    réglage de `presentation.md`, à nommer par son amendement, avec son défaut et sa provenance ;
    l'image perdue à la borne, et les reprises, sont des comptes de `presentation.md` ;
  - (retouches de l'amendement 7) `create_xr_session` se fait sur `t3dd-xr-frame` lui-même, où
    vivent ensuite l'attente et le flot (leurs marques `Send` ne sont pas vérifiées, §13.3) ;
    la session est bloquée, carte par carte, tant que la liste du verrou de sa frontière n'est
    pas vide (§3.20, point 6) ;
- (amendement 7, DEC-252 ; repris par ses retouches) le chemin visionOS : la couche graphique
  s'ouvre sous tvOS 18 et visionOS 2 ; la surface d'une fenêtre UIKit y est celle d'iOS ; pour
  l'espace immersif, les textures des services de composition sont dans la frontière Metal (F34,
  §3.20 point 7, lot `metal-pont-xr`), pas dans une crate-frontière de `presentation.md` ; le
  reste est écrit par l'amendement 2 de `presentation.md` (§3.17, « Le casque d'Apple » ; lot
  `xr-L2`) : boucle sur `t3dd-xr-frame`, heures et vues en simples valeurs ; comment une
  application en Rust reçoit la couche n'y est **pas établi** (Apple ne documente qu'une scène
  SwiftUI), et le chemin est bloqué par son nom d'ici là ;
- (amendement 7, ligne 11 : deux demandes de `presentation.md` amendement 2, §13.6, reçues ;
  leurs lignes d'audit s'écrivent au lot `metal-pont-xr`, `non vérifiées`, bloquées par leur
  nom comme P204 à P206) **la couche reçue** : la couche que donne la scène va tout droit à
  `t3dd_metal_bridge`, qui l'enveloppe (`CompositorRenderer`) et la tient ; le point d'entrée
  qui la reçoit est dans cette frontière, sous l'option `xr`, et sa forme suit la voie que le
  mainteneur retiendra pour la scène ; `t3dd_gpu_metal` en offre un accès sûr ; la passer du
  fil principal, où la scène la donne, à `t3dd-xr-frame` demande une ligne d'audit, de
  structure ou de possession. **La pose de l'appareil sous visionOS** : Apple veut la pose
  posée sur chaque image comme un objet de sa bibliothèque de suivi, prédit pour l'heure de
  présentation ; cet objet reste dans `t3dd_metal_bridge`, qui le prend, le pose sur l'image
  par `CompositorFrameGate` et rend la pose en nombres avec les vues.

**`render-graph.md`** (P2) :

- (amendement 2, ligne 11) placer ses ressources transitoires dans des tas, comme il le fait déjà
  (§3.8) : sous Metal, elles sont nommables tout de suite. Pour une ressource **de son allocation
  propre**, lire son état (`GpuDevice::buffer_state` ou `texture_state`, `Ready` ou `AwaitingResidency`) avant de
  la nommer ; nommée en attente, la commande est sautée et comptée (`gpu.not_resident_yet`), et
  une vue sur elle lit la vue neutre jusqu'au point de service suivant ;
- appeler `reserve_frame_pools` au début du graphe de chaque image, avant d'enregistrer, et
  sauter l'image sur son refus (`gpu.pool_exhausted`, §3.10) ;
- poser chaque coupure **à la frontière de la passe qui lit ou écrit** la ressource, du côté de
  celle qui attend (le contrôle des accès déclarés ne compte qu'elles, §3.9, DEC-241) ;
- émettre les coupures (`SyncCut`) par frontière de passe, et l'en-tête de chaque bande (passe,
  ressources déclarées et accès) que lit le vérificateur ;
- choisir les recouvrements des transitoires (placement et coupures d'alias, §3.8), la fusion
  en passes à phases sur un GPU à tuiles (§3.16), la table de politique de l'asynchrone par
  paire mesurée (§3.9) ;
- enregistrer en tâches parallèles par `PassRecorder`, garder les bandes des passes
  inchangées, poser `NativeEncodeTask` et `SubmitTask` dans le graphe de l'image ; découper une
  passe longue en plusieurs bandes (l'encodage ne coupe jamais une bande, §3.10) ; sauter et
  dire une passe dont la bande est refusée (`gpu.tape_full`) ;
- poser une portée de temps et un marqueur par passe ; lire « rayons et mesh dans un même
  pipeline de rendu » (§3.18) ;
- proposer le seuil de C-5 côté graphe, à côté de celui de la couche (§12).

**`shaders-et-pipelines.md`** (P2) :

- donner à `create_pipeline` les artefacts par API (forme intermédiaire de Metal ou binaire,
  SPIR-V, DXIL) et la réflexion ; compiler les shaders contre `gpu.push_data_bytes` et le modèle
  de tables (§3.7) ;
- décider la politique d'un pipeline non prêt (`gpu.pipeline_not_ready`), tenir l'inventaire,
  le cache sur disque (clé : `DriverIdentity`), le préchauffage et leurs commandes (domaine
  `shader`) ; dire l'usage des pipelines en morceaux ; le cache du pilote sur la machine du
  joueur n'est pas à lui : la frontière le tient seule (§3.14) ;
- écrire et compiler les noyaux communs de `t3dd_gpu_kernels` (§3.15) ;
- **ne donner à la couche que des artefacts scellés** (§3.14) : valider chaque artefact avec le
  validateur de son API (SPIR-V, DXIL, bibliothèque Metal), écrire pour chaque paquet la table
  des empreintes BLAKE3 de ses artefacts, et **signer cette table** (Ed25519) **hors du
  processus du jeu**, avec une clé privée qui ne quitte pas la machine de préparation (en
  développement, par un service de compilation qui tourne dans un processus à part, avec la
  clé de développement) ; fournir au build du jeu la clé publique, réglage de build
  `gpu.shader.trust_key` ; sceller de même les archives de pipelines produites à la
  préparation. Le mécanisme (format des paquets, découpe en paquets, rotation des clés) est à
  ce design-là ; la règle, le type `SealedArtifact` et la forme « une signature par paquet, une
  empreinte par artefact » sont ici ;
- **écrire dans la table signée ce que chaque artefact exige de l'appareil** (§3.14), sous les
  noms de la table des chemins : sous Vulkan, les capacités et extensions SPIR-V que le module
  déclare (le compilateur les émet dans le module ; l'annexe « SPIR-V Environment » de la
  spécification dit la fonction de l'appareil qui répond à chacune) ; sous Direct3D 12, le modèle
  de shader visé et les fonctions optionnelles que le compilateur rapporte pour l'artefact ;
  sous Metal, la famille et la version du langage visées, et ce que la réflexion dit des
  fonctions employées. Le moyen de lire ces exigences dans la sortie de chaque compilateur est à
  lui, non relu ici ;
- appeler `mark_loading_done` n'est pas son rôle : c'est la façade (ci-dessous).

**`core.md`** (P1, `VALIDÉ`) : **deux amendements à faire** par l'agent qui conduit (DEC-233),
avant les lots qui en dépendent (`gpu-L8`, `offload-L1`) :

- **amendement « réouverture en cascade »** : `module.disable` a déjà son argument `cascade`
  (`core.md` §9) ; la politique `reopen` (§3.21) demande en plus de **rallumer le même
  ensemble dans l'ordre**, en une seule opération que le module `gpu` pose lui-même (une
  commande interne, posée depuis le fil de veille, appliquée à la frontière), avec un événement
  par étape ;
- **amendement « table des modules »** (DEC-241, question 6), à écrire mot pour mot dans la table
  « Pris par défaut dans un nouveau projet (hôte « jeu ») » de `core.md` §3.2, après la ligne
  « carte graphique et son backend de la plateforme » : une ligne dont la première cellule est
  « répartiteur entre processeur et carte graphique (`offload`) », la deuxième « `gpu.md` » et la
  troisième « P2 ». Le module `gpu_work_graphs` (crate `t3dd_gpu_work_graphs`, éteint, DEC-158)
  n'y entre pas : il n'est pas pris par défaut ;
- la façade appelle `GpuDevice::mark_loading_done` quand la première scène est prête (C-3) ;
- un `MemoryAccount` déclaré par un module sert aussi à compter sa mémoire GPU (aucun
  changement attendu : ce sont des rangs ; à confirmer).

**`deny.toml`** (à écrire par l'agent qui conduit, DEC-241, question 1) : `tracel-ash` 0.39.5 est
sous licence MIT OR Apache-2.0, toutes deux dans la liste blanche, et vient de crates.io : **rien
n'est à admettre pour sa licence ni pour sa source**. Ce qui est demandé : une entrée `[bans]` qui
**refuse `ash`** tant que `tracel-ash` sert (un seul jeu de liaisons Vulkan dans l'arbre), retirée
le jour du retour à `ash` ; et la vérification, au premier lot de `t3dd_vulkan_bridge`, que la
chaîne de `tracel-ash` (dont `libloading`, ISC) passe `cargo deny`. **`arc-swap` 1.9.5**
(amendement 1, ligne 25 ; MIT OR Apache-2.0, crates.io) : rien à admettre non plus ; sa
dépendance `rustversion` est à vérifier par `cargo deny` au premier lot de `t3dd_metal_bridge`.

**`ordonnanceur.md`** (P1) :

- **une tâche d'amorçage par worker** (amendement 1, ligne 28) : lancer une fois, hors image, une
  tâche donnée sur chaque worker de frame et de service, et sur tout worker ajouté en marche avant
  qu'il reçoive du travail. La frontière y fait le premier `load()` d'`arc-swap`, qui alloue le nœud
  du fil (§10, invariant 5), et, sous Apple, ouvre et ferme une réserve de libération où passe un
  objet, pour faire la page de la réserve du fil (§3.11, amendement 2) ;
- **une réserve de libération englobante par fil, demande conditionnelle, non encore faite**
  (amendement 2) : si `bench/gpu-enregistrement` ou `bench/gpu-soumission` voit une allocation
  du système par réserve ouverte, la boucle de chaque fil de l'ordonnanceur ouvrira une réserve
  qui englobe son travail, et ce sera un amendement demandé à `ordonnanceur.md` ;

- **amendement « choix de la version d'un nœud »** (à faire par l'agent qui conduit, DEC-233,
  avant `offload-L1`) : DEC-173 n'a posé que la déclaration (`gpu_variant`, « jamais choisie
  en P1 ») ; il faut une opération au point de service,
  `Scheduler::select_variant(slot, node, Option<GpuVariantId>)`, refusée sur un nœud au
  déterminisme exigé ; demandée par le répartiteur et par `offload.variant.set` (§3.22) ;
- le partage de l'encodage lit le nombre de workers de frame appliqué (`Scheduler::worker_counts()`, existant) à chaque image : rien à
  ajouter ;
- lire les temps par nœud (`task.node_timing`) depuis le répartiteur, au point de service,
  sans allocation ;
- le fil de veille passe par `spawn_dedicated` (rôle `Service`, `Sleeping`) : rien à ajouter.

**`frame.md`** (P1) :

- (amendement 2, ligne 11) la **demande d'image du système** sert à `gpu` de deux façons : un
  réveil par `WakeHandle` pour obtenir un point de service quand une ressource de son allocation
  propre est créée au repos, et, au point de service qui a rendu une ressource prête, une demande
  d'image. **Demande tenue** par `frame.md` amendement 13, point 91 (amendement 3, ligne 5) :
  `ImageRequestHandle::request_all()`, appelée par `gpu-L3` au plus une fois par point de service
  qui a rendu une ressource prête ; la poignée vient de `FrameConductor::image_requests`, donnée au
  module à son installation, hors image ; l'image demandée porte `redraw` vrai sans pas neuf, et
  la boucle n'en dessine qu'une par étage entre deux images. Sans poignée, rien n'est demandé, et
  la ressource est nommable à l'image suivante, quand elle vient. Le lot `frame-demande-image` se
  fusionne **avant `gpu-L3`** (§14) ;
- le graphe de l'image accueille `NativeEncodeTask` et `SubmitTask` (posés par le render graph et
  la présentation) ; `FrameLoad::gpu_ns` et `PresentationClock::last_gpu_end` sont nourris par
  les portées de temps (§3.21) ; réponse à `frame.md` §6 : l'étage GPU n'utilise pas le port de
  fin des lots, dont la capacité ne change pas ;
- les voies « visibles de la carte graphique » des emplacements (P3) : la couche offre la
  mémoire `DeviceVisible` et `Upload` ; la forme reste à `renderer.md`.

**`reglages.md`** (P1) : la ligne `gpu.*` des faits est remplie au §3.6 ; l'exemple de
`reglages.md` §3.3 lit `gpu.memory_bytes`, le fait publié s'appelle `gpu.memory.budget_bytes`
(et `gpu.memory.device_bytes`) : à aligner si l'exemple devient un vrai réglage (P3c).

**`commandes.md`** (P1) : rien de neuf : domaines `gpu` et `offload` par la règle du nom de
module ; tous les verbes employés sont dans la liste fermée (`status`, `list`, `get`, `read`,
`reread`, `open`, `close`, `wait`, `trim`, `export`, `clear`, `simulate`, `set`) ; `gpu.crash.clear`
suit l'écart déjà déclaré par `commandes.md` §13 (`destroy` ne s'annule pas).

**`workspace.md`** (P0) : les chronologies GPU du profileur (`GpuTimeline`) sont tenues par
chaque réalisation, une par file native ; le coût des verrous du client du profileur avec de
vraies zones GPU se mesure ici (DEC-093), dans `bench/gpu-soumission` en build instrumenté.
**Demande de l'amendement 2** (ligne 23) : nommer l'étape `bridge-alloc` dans la liste des
étapes de `tools/check.sh` et l'ajouter à `.github/workflows/ci.yml` ; accepter que la seconde
partie de `metal-pont-L1` écrive l'étape dans `tools/check.sh` et le profil `bridge-alloc` dans
le `Cargo.toml` racine. Sur les machines hébergées, ses essais Metal disent « skipped ».
**Demande tenue** par `workspace.md` amendement 18 (amendement 3, ligne 3) : la ligne de la table
des étapes ; l'étape et le profil écrits par la seconde partie de `metal-pont-L1`, en dernier, dans
un commit à part ; **la ligne de `.github/workflows/ci.yml` et celle de `--help` écrites par
`levee-tooling`**, ou par `metal-pont-L1`, dans le même commit que l'étape, s'il fusionne après
`levee-tooling` ; l'étape dit combien d'essais ont tourné et combien ont été sautés. Ce que ce
design y ajoute, sans rien demander de plus : l'étape ne nomme que les crates-frontière qui
existent, et chaque lot qui en crée une y ajoute son paquet (§12, §14).


## 14. Découpage en lots

**Règle de partage des fichiers.** Deux lots ne possèdent jamais le même fichier. Seules
exceptions, faites dans l'ordre des dépendances, et qui valent pour **toutes** les crates de
ce design, crates-frontière comprises : chaque lot ajoute **une ligne** `mod` dans le
`src/lib.rs` de sa crate, que le lot L1 de cette crate possède (par exemple `metal-pont-L2`
dans le `src/lib.rs` de `metal-pont-L1`) ; chaque lot de `t3dd_gpu` ajoute **une ligne**
d'enregistrement (ses commandes, ses réglages) dans `src/module.rs`, que `gpu-L1` possède.
Pour une crate-frontière, le lot L2 (et, par l'amendement 7, les lots `vulkan-pont-xr` et
`d3d12-pont-xr`, qui y ajoutent l'option `xr`, la dépendance `openxr` sous elle, et la ligne `mod`
de `src/xr.rs` sous elle) ajoute aussi, dans les fichiers du lot L1, **ses
réexportations** dans la façade de `src/lib.rs` (une ligne par fonction ou type de la surface
F1 à F34 qu'il écrit) et **les options d'`objc2-metal`** (ou de sa liaison) qu'il emploie, dans le
`Cargo.toml` de la crate (amendement 2, ligne 19). La seconde partie de `metal-pont-L1` ajoute
aussi l'étape `bridge-alloc` à `tools/check.sh` et son profil au `Cargo.toml` racine (§12 ;
amendement 2, ligne 23), une étape et un profil, comme une crate ajoute sa ligne au registre ;
elle ne touche `.github/workflows/ci.yml` que si elle fusionne après `levee-tooling`, pour y écrire
la ligne de l'étape dans le même commit (`workspace.md` amendement 18, point 3 ; amendement 3,
ligne 3). **Chaque lot qui crée une crate-frontière** (`vulkan-pont-L1`, `d3d12-pont-L1`) ajoute
son `-p` à la commande de l'étape `bridge-alloc` de `tools/check.sh`, une ligne, dans le commit qui
crée la crate : l'étape ne nomme que les crates qui existent.
Chaque lot qui **crée une crate** ajoute en plus, en une ligne chacun : sa ligne dans
`tools/crates.tsv` (DEC-226), la crate aux membres et aux dépendances du workspace dans le
`Cargo.toml` racine, et la carte régénérée `docs/architecture/crates.md` (fichier produit par
`dev.crate_map.generate`, jamais écrit à la main). Le format des bandes est écrit **en
entier** par `gpu-L3` (tous les codes d'opération, y compris ceux que les réalisations
n'exécutent qu'ensuite : un code non encore encodé rend `gpu.path_blocked` avec la raison).
Les réglages d'un lot vivent dans un fichier de réglages à lui (`src/settings/<lot>.rs`).

**Ce que les lots emploient de P1, et où c'en est le 2026-11-27.** Les crates-frontière
n'emploient **rien** du moteur. Pour les lots du chemin du premier aperçu (ci-dessous), la liste
exacte, avec l'état dans le code de `develop` à cette date :

| Lot | Ce qu'il emploie de P1 et de P0 (crate : type ou fonction) | Dans le code de `develop` le 2026-11-27 ? |
|-----|---------------------------------------------------|-------------------------------------------|
| `metal-pont-L1` (et `vulkan-pont-L1`, `d3d12-pont-L1`) | rien | — |
| `gpu-L1` | `t3dd_module` : `ModuleDefinition`, `PreparedModule`, `RunningModule`, `ModuleDeclarations`, `PrepareContext`, `ServiceContext`, `StartOutput`, `ModuleState::Blocked` (`core.md` §4) ; `t3dd_base` : `ModuleName`, `HostKind`, `HostProfile`, `define_handle!`, `NanoDuration` ; `t3dd_settings` (et ses macros) : `SettingSetDecl`, la publication des faits `gpu.*` ; `t3dd_command` (et ses macros) : `CommandSet` ; `t3dd_collections` : `NameId` ; `t3dd_journal` : un canal du module ; `t3dd_alloc` : `MemoryAccount`, l'allocateur qui compte (essais) | **`t3dd_module` : non** (crate demandée par `core.md`, pas encore créée) ; le reste : oui (`t3dd_base/src/handle.rs`, `time.rs` ; `t3dd_settings/src/decl.rs`, `fact.rs` ; `t3dd_command/src/decl.rs` ; `t3dd_collections/src/names.rs` ; `t3dd_journal/src/channels.rs` ; `t3dd_alloc/src/account.rs`, `counting.rs`) |
| `gpu-L2` | `t3dd_alloc` : `Pool<T>`, `MemoryAccount` ; `t3dd_collections` : `BoundedQueue<T>` ; `t3dd_base` : `NanoDuration` | oui (`t3dd_alloc/src/pool/mod.rs`, `account.rs` ; `t3dd_collections/src/queue.rs`) |
| `gpu-L3` | `t3dd_tasks` : les traits `FrameTask` et `ExclusiveTask`, `WorkerLocal<T>`, `Scheduler::spawn_dedicated`, `DedicatedRole::Service`, `CoreOccupancy::Sleeping` ; `t3dd_topology` : `ThreadClass` ; `t3dd_frame` : `WakeHandle`, et `ImageRequestHandle` (amendement 3, ligne 5) ; `Scheduler::worker_counts()` (nombre de workers appliqué) ; `t3dd_command` : les travaux de fond (`gpu.texture.export`) ; `t3dd_alloc` : l'allocateur qui compte (C-2) | oui (`t3dd_tasks/src/graph/spec.rs`, `local.rs`, `participant/scheduler.rs`, `threads.rs` ; `t3dd_topology/src/class.rs` ; `t3dd_frame/src/conductor/waiter.rs` ; `t3dd_settings/src/fact.rs` ; `t3dd_command/src/jobs.rs`, dont un lot de P1 est en cours, `commandes-L13`) ; `ImageRequestHandle` : **non**, lot `frame-demande-image` (`frame.md` amendement 13, point 91), à fusionner avant `gpu-L3` |
| `gpu-L4` | rien de plus que `gpu-L3` | — |
| `metal-L1` | `t3dd_tasks` : `WorkerLocal<T>` (réservoirs natifs par worker) ; le reste passe par `t3dd_gpu` | oui |
| `gpu-L7` (premier triangle, temps GPU) | `t3dd_frame` : `FrameLoad` ; `t3dd_profiling` : les chronologies GPU (`GpuTimeline`) | oui (`t3dd_frame/src/conductor/output.rs` ; `t3dd_profiling/src/gpu.rs`) |

Un lot part quand ce qu'il emploie est fusionné dans `develop` **et** que la conduite du
chantier le permet. **Décidé** (DEC-241, question 3 du §13.4 ; DEC-242) : **les trois
crates-frontière partent avant la porte de P1**, sur deux places de plus (DEC-242), **la crate
Metal en premier** (`metal-pont-L1`, la seule que la machine de mesure exécute), puis
`vulkan-pont-L1` et `d3d12-pont-L1`, et leurs seconds jeux (`*-pont-L2`). **Tout le reste du code
de ce design** (`gpu-L1` et la suite, les réalisations, `offload-L1`, `travaux-L1`,
`noyaux-L1`) **attend la porte de P1.**

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `gpu-L1` contrat et appareil | module `gpu` (déclaration, `prepare`, `install`, `stop`), `GpuSystem`, adaptateurs, capacités, identité, planchers (règle du §3.6), table des chemins (valeurs, sélection par profil, `gpu.path.force`), traits de backend (et leur méthode `as_any`, froide, amendement 7), `DeviceOptions::runtime` et `RuntimeConstraints` (amendement 7), faits `gpu.*`, réglages de base, backend de référence (adaptateurs et ouverture), commandes `gpu.status`, `gpu.adapter.*`, `gpu.device.*`, `gpu.capability.*` | `crates/t3dd_gpu/Cargo.toml`, `src/lib.rs`, `src/module.rs`, `src/system.rs`, `src/device.rs`, `src/backend.rs`, `src/model/{handles,capability,identity,error,path}.rs`, `src/settings/base.rs`, `src/facts.rs`, `src/reference/{mod,open}.rs`, `src/commands/{mod,status}.rs` | P1 (table ci-dessus) | `gpu_off_costs_nothing`, `adapter_below_floor_is_named`, `capability_paths_follow_profiles`, `two_devices_side_by_side` ; `tools/check.sh` |
| `gpu-L2` mémoire, tables, compteurs, retrait | genres de mémoire, tas et sous-allocateur, placement, anneau d'envoi, `RangeBuffer`, budget et pression, tables de liaison (cases libres, écriture, descripteur nul au rendu), files logiques et repli, compteurs, file de retrait (ordre ; la preuve est dans les frontières et le backend de référence) ; commandes `gpu.memory.*`, `gpu.queue.list`, `gpu.resource.list`, `gpu.resource.get` ; amendement 2 : `ResourceState`, `GpuDevice::buffer_state` et `texture_state`, la méthode `DeviceBackend::is_ready` (backend de référence : toujours prête ; chaque réalisation l'écrit dans son lot L1 : Metal par F11 `is_ready`, Direct3D 12 par l'éviction, Vulkan toujours prête) | `src/memory/{kinds,heap,suballoc,upload_ring,range_buffer,budget}.rs`, `src/binding/{mod,table}.rs`, `src/queue/{mod,timeline,fold}.rs`, `src/retire.rs`, `src/settings/memory.rs`, `src/commands/{memory,queue}.rs`, `src/reference/{memory,retire}.rs` | `gpu-L1` | `retired_resource_outlives_every_queue`, `null_descriptor_after_release` (référence, sans lot encore : le backend de référence n'a pas d'époque ouverte en L2, le rendu n'y attend que les compteurs), `table_update_needs_no_heap_copy`, `folded_queue_keeps_semantics`, `retire_without_allocation`, `range_buffer_sends_only_changes`, `memory_pressure_trims` ; `rewrite_before_submit_refused_after_submission` |
| `gpu-L3` bandes, encodage natif, soumission, veille, lectures | format complet des bandes, réservoir de morceaux et refus d'une bande pleine, `PassRecorder`, coupures, bandes gardées et leur vérification avant resoumission, `NativeEncodeTask` (blocs équilibrés), `HandleTable`, `SubmitTask` et jeton de soumission, fil de veille et `arm_wake`, `wait_until` borné, `ReadbackRing` et son emprunt ; backend de référence qui exécute les bandes (copies, effacements, remplissages, lots indirects sur le processeur) ; **jeu de conformité** (option `conformance`) ; commandes `gpu.queue.wait`, `gpu.resource.read`, `gpu.texture.export` (PNG) ; **exemple `examples/p2-image-d-essai`** ; amendement 2 : au point de service, la demande d'image quand une ressource est devenue prête (amendement 3 : `ImageRequestHandle::request_all()`, au plus une fois par point de service, rien sans poignée), et le réveil par `WakeHandle` à la création d'une ressource de son allocation propre sous Metal (§3.8) | `src/tape/{format,chunk_pool,recorder,cut,kept}.rs`, `src/encode.rs`, `src/handle_table.rs`, `src/submit.rs`, `src/watch.rs`, `src/readback.rs`, `src/settings/{tape,watch}.rs`, `src/reference/execute.rs`, `src/conformance/{mod,copies,cuts,timelines,indirect,retire,readback,residency}.rs`, `src/commands/read.rs`, `examples/p2-image-d-essai/**` | `gpu-L2` ; `frame-demande-image` (amendement 3, ligne 5) | `tape_records_without_allocation`, `tape_pool_exhausted_refuses_the_pass`, `encode_blocks_follow_worker_count`, `kept_tape_after_destroy_is_not_resubmitted`, `release_refused_while_batch_open`, `double_retire_is_refused`, `wrong_device_is_refused`, `kept_batch_after_reopen_is_refused`, `submitted_batch_cannot_be_reused`, `kept_resubmit_refused_while_pending`, `wrong_layout_is_refused_in_production`, `out_of_bounds_ranges_are_refused`, `usage_mismatch_is_refused`, `epoch_advances_every_service_point_under_load`, `resubmit_crossing_release_never_frees_early`, `leaked_guard_stalls_and_is_reported`, `snapshot_ring_full_delays_but_never_frees_early` (les époques arrivent avec l'encodage, dans ce lot ; backend de référence), `kept_tape_writing_readback_is_refused`, `background_batch_survives_frame_pool_reset`, `busy_pool_is_never_reset`, `submission_without_allocation`, `no_gpu_wait_on_frame_threads`, `idle_scene_submits_nothing`, `readback_never_waits`, `readback_borrow_blocks_writer`, `readback_writer_blocks_borrow`, `dropped_slot_waits_for_its_writer_on_another_queue`, `indirect_batch_count_from_gpu` (référence), `own_allocation_named_in_its_creation_image` (cas de conformité, `residency.rs`, amendement 2) ; l'exemple écrit sa mire en PNG sur le backend de référence ; `undeclared_direct_access_is_skipped` (DEC-241) |
| `gpu-L4` surfaces | `GpuSurface` : création depuis un `SurfaceWindow` possédé, images d'un runtime, hors écran ; formats, acquisition bornée, image de sortie et `present` (chemins `compose`, `copy`, `direct`), horodatages ramenés à l'horloge monotone, comptes ; `create_surface` passe à la frontière la taille de l'historique des heures, `gpu.timing.history_images` (amendement 5, ligne 13) ; `display_link`, `DisplayLinkControl`, `DisplayLinkSink`, `link_update` et `LinkUpdate` (amendements 3, ligne 1, et 4, ligne 1 : les types publics ; bloqués par `gpu.path_blocked` hors de Metal, branchés par `metal-L1`) ; commandes `gpu.surface.list`, `gpu.surface.export` | `src/surface/{mod,present,times}.rs`, `src/settings/surface.rs`, `src/commands/surface.rs`, `src/reference/surface.rs` | `gpu-L3` | `acquire_never_inside_encoding`, `surface_owns_its_window`, `two_surfaces_one_device` (référence) ; conformité des surfaces hors écran ; `surface_moves_between_threads`, `present_target_time_is_kept_or_said_estimated` ; amendement 5, ligne 6 : la fermeture de l'appareil n'attend aucune surface, et une `GpuSurface` vit après son `GpuDevice` (P194) ; essai `surface_outlives_its_device_without_waiting` sur le backend de référence |
| `metal-pont-L1` frontière Metal, premier jeu | appareil, files Metal 4 et Metal 3, événements partagés et leurs notifications (écouteur, bloc fait une fois par file), tampons, textures, tas et placement, ensemble de résidence, command buffers, passe de rendu (effacement), copie, couche de présentation depuis une poignée de fenêtre empruntée (`WindowHandle<'_>`, sortes AppKit et UIKit, attache sur le fil principal) (réglage de `framebufferOnly`, format de pixels), image à présenter ; table des objets natifs en cases `ArcSwapOption` (aucun `unsafe` de table), les marques `Send` et `Sync` des lignes P171 à P177 (liste des types fermée au §10 ; P179 va à `metal-pont-L2`, qui crée les tables d'arguments), l'amorçage d'`arc-swap` sur chaque worker et la lecture `NativeRead` liée au jeton, rien d'autre comme `unsafe` hors des appels audités ; époques, rendu en deux temps par l'époque notée (§10, les `unsafe` de structure), compteur de retraits, emprunts des cases de lecture, jeton de soumission : les sept invariants du §10. **Seconde partie** (amendement 2, lignes 19 et 22 ; colonne « seconde partie » de la table « Les appels natifs de Metal, lot par lot », qui fait foi) : la surface (`surface.rs` : création et attache par la vue fille sous AppKit, placée sous les sous-vues, configuration, métadonnées HDR, acquisition, présentation, recréation, taille, lien d'affichage, son délégué déclaré par `define_class!` (P186 à P189), qui réveille le fil de présentation (`DisplayLinkSink`) et dont `link_update` lit le puits (amendement 4, ligne 1), et son contrôle `DisplayLinkControl` dans la table du fil principal, qui tient aussi la vue fille (amendement 3, ligne 7), ses refus `gpu.surface.link_ended` et `gpu.surface.link_out_of_bounds`, la constante `APPLE_LINK_LATENCY_FRAMES`, le refus d'une heure visée tant qu'un lien sert (`gpu.surface.target_time_with_link`, amendement 4, ligne 2), heures de présentation ; P155, P156, P169, P170, P177, P181, P185 à P189 ; amendement 3, lignes 1, 6 et 7) ; les coupures sous Metal 3 et Metal 4 (F16j, P139) ; la marque « anneau d'envoi » et la tranche `upload_slice` (F6, F12, P17, P30 à P32) ; `FramePool`, `BackgroundPool`, le réservoir de secours, l'emprunt au réservoir de fond, la croissance, le retour à l'origine en vol (F15, P114, P115, P152) ; plusieurs lots par envoi (F18) et les attentes à `submit`, avec le command buffer d'attente de Metal 3 (P74) ; la chaîne des cases de lecture (F16o, F18, `discard`) ; la résidence par le bit « prête », `is_ready` et la case réservée des vues (F7, F11, F20, P180) ; l'ouverture reprise (F2 : limites, `close_wait`, plancher des cinq systèmes d'Apple, amendement 7, table remplie de la vue neutre) et la destruction reprise (F3 : ordre, attente unique) ; les codes découpés de F13 ; le tas et le point de service lâchés en vol (P182, P183) ; les constantes imposées du §9 ; l'étape `bridge-alloc` de `tools/check.sh` et son profil (§12), qui ne nomme que `t3dd_metal_bridge` (amendement 3, ligne 3) ; le binaire d'essai de la surface sans harnais (§12 ; amendement 3, ligne 2) ; le commentaire de l'attente qui dit qui tient l'événement (P184) ; **amendement 5** : la fence par file de Metal 3 et la barrière d'encodeur de Metal 4 (P139) ; les réservoirs par `ArrayQueue` et `take_service_point` (P152, P183) ; `UploadRing`, `begin_region`, `upload_slice` en `MaybeUninit` (P190) ; `create_readback_ring` et `release_readback_ring` ; le cœur de l'appareil tenu par ses surfaces (P194) ; P158 par `CACurrentMediaTime` ; `allowsNextDrawableTimeout` posé, l'attente d'`acquire` mesurée et comptée ; `objc2-app-kit` pour les messages à `NSView` (P170) ; la fin d'une surface lâchée ailleurs par `dispatch2` ; l'espace de couleur (`objc2-core-graphics`, P191, P112) ; les heures de présentation par `presentedTime` des images gardées (P149) ; l'ensemble de résidence de la couche (P180) ; **amendement 7** : le plancher de tvOS 18 et de visionOS 2 (`APPLE_SYSTEM_FLOOR` à quatre entrées, `gpu.system_floor_undecided` retiré, P2) ; `objc2-ui-kit` 0.3.2 pour l'attache sous UIKit (P170), après le téléchargement accordé ; les textes que la quatrième conformité courte demande (P171, P190, P170, m7, la forme de `create_surface`) ; **retouches de l'amendement 7** : la version du système lue par `objc2::available!` (pour un binaire d'iOS, la version d'iOS que l'hôte porte), ses nombres écrits une fois avec `APPLE_SYSTEM_FLOOR`, et le refus d'un système sous sa version avant tout appel à Metal (§3.6, P2) ; `isLowPower`, `isRemovable`, `isHeadless` sous macOS seul, `false` ailleurs (§3.6) ; la relecture de tous les messages natifs de la crate sous l'angle de P207, et sa liste ; la variante UIKit de `window_handle_of_another_kind_is_refused`, dans la bibliothèque (§12) | `crates/t3dd_metal_bridge/Cargo.toml` (à sa table de lints propre), `src/{lib,device,queue,event,memory,residency,encode,surface,table,epoch,readback}.rs`, et pour la seconde partie `src/{upload,pool,cut,autorelease}.rs` (amendement 2, ligne 19 : la liste est fermée ; les fichiers de `metal-pont-L2` ne sont pas à ce lot) et `tests/surface.rs`, avec sa table `[[test]]` à `harness = false` dans le `Cargo.toml` de la crate (amendement 3, ligne 2), et `tests/common.rs`, les aides partagées des essais (`FAULT_DELAY`, options d'ouverture, recherche d'un adaptateur, compte des allocations), incluses par `#[path]` par les essais de `src/device.rs` et par `tests/surface.rs` (amendement 5, ligne 15) | validation de ce design ; `arc-swap` admis par `cargo deny` ; inscription par l'agent qui conduit (DEC-086) | essais de la frontière (sanitiseurs), dont `native_table_concurrent_create_encode_release`, `view_keeps_its_resource`, `heap_kept_while_resource_placed`, `null_descriptor_before_destroy`, `wrong_device_is_refused`, `batch_is_not_sync`, `resubmit_crossing_release_never_frees_early`, `readback_writer_blocks_borrow` et `upload_memory_refuses_writable_view` ; chaque bloc `unsafe` a son `// SAFETY:` ; `apple_layer_calls_need_the_main_thread`, `window_handle_of_another_kind_is_refused` ; amendement 2 : `native_read_is_neither_send_nor_clone`, `device_dropped_with_work_in_flight_frees_nothing_early`, `batch_returned_to_another_pool_is_refused`, `metal3_wait_buffer_holds_the_next_batch`, `autoreleased_objects_end_with_their_call`, `released_object_leaves_the_committed_set_first`, `watcher_outlives_its_armed_notifications`, `clear_then_copy_is_ordered_by_its_cut`, `view_case_waits_for_residency`, `own_allocation_is_named_from_the_next_image`, `metal_child_view_hosts_the_layer`, `child_view_passes_events_to_its_parent`, `child_view_stays_under_existing_subviews`, `device_visible_upload_ring_refuses_gpu_writes`, `readback_chain_across_two_rings_and_a_discarded_batch`, `apple_system_below_its_floor_is_refused_by_name` (amendement 7 ; anciennement `undecided_apple_system_is_refused_by_name`), `discarded_batch_frees_its_readback_slots`, `heap_creator_dropped_in_flight_keeps_its_heap`, `service_point_dropped_in_flight_keeps_the_set`, et un essai d'allocation par fonction du chemin d'une image, lancé par l'étape `bridge-alloc`, qui passe sur la machine de mesure ; amendement 3 : les essais de la surface dans `tests/surface.rs`, sur le fil principal, dont `display_link_control_refuses_values_out_of_bounds`, `display_link_control_ends_with_its_surface`, `display_link_control_survives_recreate`, `surface_dropped_off_main_thread_is_swept`, `display_link_wakes_the_present_thread`, `display_link_image_is_never_presented_at_a_time` (amendement 4), et les essais d'allocation d'`acquire` et de `display_link_delegate_allocates_nothing` ; les essais de compilation `display_link_control_is_send_and_sync` et `display_link_control_needs_the_main_thread` ; un essai qui demande une carte se dit sauté, sans paniquer, sur une machine sans adaptateur au plancher ; rien du contrôle des accès déclarés (il vient avec `metal-pont-L2`, §3.9) ; amendement 5 : les essais de sa ligne du §12 (`cut_orders_every_pass_before_it` et suivants), `past_target_time_presents_at_once_and_is_counted`, `surface_outlives_its_device_without_waiting`, `surface_dropped_off_main_thread_ends_without_a_later_call`, et l'essai d'allocation étendu à `reserve_frame_pools`, `upload_slice`, `present` (la lecture des heures des images gardées comprise) ; amendement 6 : sous Metal 3, des command buffers à références retenues (lots et command buffer d'attente), `metal3_command_buffers_retain_what_they_name`, `metal3_release_at_value_passes_validation`, `encoder_refusal_leaves_the_batch_unchanged`, `expired_acquisition_is_counted`, `dropped_surface_pauses_its_link_in_the_delegate`, et les deux binaires d'essai lancés sous la validation de Metal, zéro alerte, avant la fusion ; amendement 7 : `cargo check` et `cargo clippy` pour `aarch64-apple-ios` sans avertissement, la commande et le résultat au rapport (§12, « le chemin UIKit compilé ») ; le seul paquet neuf du `Cargo.lock` est `objc2-ui-kit` 0.3.2, constaté ; retouches : `cargo clippy --all-targets` pour `aarch64-apple-ios` (la variante UIKit de l'essai compilée, dite non lancée sans appareil ni simulateur) ; au rapport, la liste des messages natifs de la crate, chacun avec les systèmes où il est compilé et sa disponibilité lue dans les en-têtes des SDK (P207) ; tvOS et visionOS compilés de même si le mainteneur accorde leurs deux `rust-std` ; **amendement 8** (le premier tour de la relecture complète) : le puits d'une place où l'image la plus récente gagne, une lecture des heures par tour, un appel `commit(_:count:)` par suite de lots sous Metal 4 et son tableau dans la boîte du jeton, la coupure prise par une commande de ses étages, la coupure de tête prise ou l'attente gardée, l'entrée dans l'ensemble de ce qu'une vue tient et le bit « prête » gardé au retrait, le tampon neutre et la vue de tampon sur un tampon prêt seulement, le rang propre d'un anneau de lecture et le point de service qui ne lit qu'un mot au repos, le rendu d'un anneau dont une case abandonnée est finie, `readback_slot` et `readback_slot_in` dans F13 et `try_take`, `UPLOAD_SLICE_ALIGNMENT`, les métadonnées HDR retirées au changement d'espace, le recadrage sans animation, `missing: "gpu.family.apple7"` ; deux réglages neufs (`gpu.readback.max_rings`, `gpu.bind.neutral_buffer_bytes`) ; essais du §12 marqués « amendement 8 » |
| `metal-L1` réalisation Metal, premier jeu | ouverture (Metal 4), capacités par famille, files et compteurs, tas, `is_ready` par F11 (amendement 2), table des ressources (le tampon d'identifiants ; les tables d'arguments de Metal 4 viennent avec `metal-L2`, qui dépend de `metal-pont-L2`, amendement 2), encodage des copies, effacements et coupures, soumission, veille (notifications, repli à tranches), surface (couche ; chemin `copy` : `framebufferOnly` faux et image de sortie au format de la couche ; chemin `compose` écrit, essayé après `metal-L2` ; le lien d'affichage et son contrôle branchés sur la frontière, amendement 3 ; `link_update` et le refus de l'heure visée avec un lien, amendement 4) | `crates/t3dd_gpu_metal/{Cargo.toml,src/lib.rs,src/adapter.rs,src/device.rs,src/queue.rs,src/memory.rs,src/table.rs,src/encode_base.rs,src/surface.rs,src/watch.rs}` | `gpu-L4`, `metal-pont-L1` | jeu de conformité (sous-ensemble de base, dont `own_allocation_named_in_its_creation_image`, qui dit « sautée et comptée » sous Metal), `readiness_requests_the_next_image` (la demande d'image du point de service, amendement 2), `metal_watch_wakes_on_first_queue` et `p2-image-d-essai` sur la machine de mesure ; étape `gpu-metal` ; `mac_with_intel_processor_is_refused_by_name`, `display_link_drawable_is_held_when_not_presented` |
| `metal-pont-L2` frontière Metal, second jeu | calcul, tables d'arguments (P179), échantillonneurs, états de profondeur et de gabarit, `KeptPool` et `encode_kept`, `rewrite_before_submit` et `mailbox` (F12, P166, P167), la détection de perte et la lecture de la faute (F4, P6 ; amendement 2, ligne 18), et tout ce que la table « Les appels natifs de Metal, lot par lot » lui donne, tampons indirects (encodés par le processeur et par le GPU, plages Metal 4 et Metal 3), compilateur et archives, tas de compteurs, structures d'accélération, surfaces partagées et événements entre processus, gestionnaire de captures, état par encodeur ; le contrôle des accès déclarés (§3.9, DEC-241) : table des enregistrements d'accès, entrée des accès déclarés de `submit`, règle et refus ; la recherche des ressources de la même plage derrière `gpu.validate.aliases`, et sa mesure par `bench/gpu-alias-controle`, avec contre sans, dans le jeu livré (P168, DEC-253, retouches de l'amendement 7) | `crates/t3dd_metal_bridge/src/{compute,argument_table,indirect,compile,counters,accel,share,capture,diag,kept,mailbox,sampler,draw,depth_stencil,sparse,memoryless,budget,adapter_watch,blocked}.rs` (liste fermée ; chaque fonction a son fichier dans la table « Les appels natifs de Metal, lot par lot », amendement 2, ligne 19) | `metal-pont-L1` | essais de la frontière ; `missing_cut_is_refused_in_production`, `cross_queue_access_without_wait_is_refused`, `write_after_reads_on_two_queues_waits_both`, `declared_access_check_allocates_nothing`, `access_records_full_is_named` (listes d'accès écrites à la main) ; amendement 5, ligne 1 : la coupure dans un encodeur de calcul de Metal 3 (l'attente de la fence de la file posée à la coupure, puis la barrière mémoire), essai `compute_cut_orders_every_pass_before_it` ; DEC-253 : `alias_without_cut_is_refused_when_checked`, `alias_check_allocates_nothing`, et `bench/gpu-alias-controle` lancé, son chiffre et la décision qui en découle (dans le bruit : l'amendement qui ferme P168 ; sinon le chiffre publié) au rapport |
| `metal-L2` dessins, calcul, pilotage, temps | pipelines (création asynchrone par le compilateur de Metal 4, permission des tampons indirects), dessins, lancements, lot indirect niveaux 1 et 2 (tampon encodé par le GPU), bandes gardées en tampons indirects (`gpu.metal.kept_tape_icb`), portées de temps et étalonnage | `crates/t3dd_gpu_metal/src/{pipeline,encode_draw,indirect,kept,timing}.rs` | `metal-L1`, `metal-pont-L2`, `gpu-L6`, `gpu-L7` ; pour l'encodage par le GPU : `noyaux-L1` | conformité complète des niveaux 1 et 2 ; `kept_indirect_buffer_after_destroy_is_not_executed` ; B-GPU-6 lancé |
| `metal-L3` tuiles et Metal 3 | cibles sans mémoire, passes à phases (mélange programmable, shaders de tuile), chemin Metal 3 complet (tampon d'arguments de rang 2, fences, résidence par ensemble ou par tas, plages indirectes de 16 384 commandes) | `crates/t3dd_gpu_metal/src/{tile,metal3}.rs` | `metal-L2` | `memoryless_attachment_validates` ; conformité sous `gpu.metal.api = metal3` ; B-GPU-4 lancé |
| `metal-L4` mesh, rayons, partage, diagnostic | mesh direct (indirect écrit et bloqué sur Apple8), structures d'accélération, allocations exportables et surfaces partagées, marqueurs et état par encodeur, captures | `crates/t3dd_gpu_metal/src/{mesh,accel,share,diag}.rs` | `metal-L3`, `gpu-L8`, `gpu-L9`, `gpu-L10` | `paused_pass_is_named_by_markers` sur Metal (pause permise par l'API, §3.21 ; le lot relit la fiche de l'attente d'un événement) ; conformité complète |
| `gpu-L5` vérificateur strict | états par sous-ressource, rejeu dans l'ordre des files ; il ne juge plus que ce que le contrôle des accès déclarés de la frontière ne voit pas (sous-ressources fines, alias, accès vus par la validation des shaders) ; le réglage `gpu.validate.declared_accesses` (donné à la frontière à l'ouverture, F2) ; commandes `gpu.validate.*` | `src/verify/{mod,state,replay}.rs`, `src/settings/validate.rs`, `src/commands/validate.rs` | `gpu-L3` | `verifier_refuses_missing_cut_on_every_backend` (référence d'abord), `verifier_runs_with_parallel_recording` |
| `gpu-L6` pipelines natifs | `create_pipeline` asynchrone, états, compteurs et `mark_loading_done`, cache natif ouvert, pipelines en morceaux (capacité) ; commandes `gpu.pipeline.*` | `src/pipeline/{mod,state,cache}.rs`, `src/settings/pipeline.rs`, `src/commands/pipeline.rs` | `gpu-L3` ; la forme des artefacts : `shaders-et-pipelines.md` validé | `no_pipeline_created_after_load`, `pipeline_not_ready_is_refused`, `old_pipeline_stays_until_new_is_ready`, `unsealed_artifact_is_refused`, `unsealed_pipeline_cache_is_not_loaded`, `pipeline_cache_rejects_truncated_or_foreign_file`, `pipeline_cache_written_only_from_api_bytes`, `pipeline_cache_survives_driver_change` |
| `gpu-L7` temps GPU | portées de temps, anneaux d'horodatages, étalonnage, chronologies du profileur, `FrameLoad::gpu_ns` ; commande `gpu.timing.get` | `src/timing/{mod,calibrate}.rs`, `src/settings/timing.rs`, `src/commands/timing.rs` | `gpu-L3` | essai de temps sur le backend de référence (horloge inventée) ; zones GPU visibles dans Tracy sur Metal (étape `profiler-capture`) |
| `gpu-L8` diagnostic | anneau de marqueurs, rapport de panne, détection de blocage, politique d'appareil perdu et réouverture, captures ; commandes `gpu.marker.read`, `gpu.crash.*`, `gpu.capture.export` | `src/diag/{markers,report,hang,lost,capture}.rs`, `src/settings/diag.rs`, `src/commands/{crash,capture}.rs` | `gpu-L3` ; l'amendement « réouverture en cascade » de `core.md` (§13.6) | `hang_is_reported_within_deadline`, `provoked_fault_names_the_pass`, `fault_report_says_whether_tied`, `device_lost_reopens_modules` (référence) |
| `gpu-L9` plusieurs GPU et allocations exportables | appareils multiples, allocations et compteurs exportables, import | `src/share/{mod,export,import}.rs`, `src/reference/share.rs` | `gpu-L3` | essai à deux appareils de référence ; `shared_surface_between_processes` (référence, deux processus) |
| `gpu-L10` capacités avancées | ressources réservées (éparse), retour d'échantillonnage (capacité), `FileToGpu` (contrat), structures d'accélération (objets, construction, compaction sans attente) | `src/sparse.rs`, `src/file_to_gpu.rs`, `src/accel.rs`, `src/reference/accel.rs` | `gpu-L3` | conformité des structures (référence : construction simulée) |
| `gpu-L11` manuel | la page d'utilisation, en anglais | `docs/manual/gpu.md` | `gpu-L8` | relecture |
| `vulkan-pont-L1` frontière Vulkan, premier jeu | table des objets natifs en `AtomicU64` (poignées de valeur, aucun `unsafe` de table ni marque à poser, marques de `tracel-ash` à revérifier) ; instance et chargement de la bibliothèque, appareils physiques, appareil, familles de files, sémaphores à compteur, mémoire et liaison à un décalage, tampons, images, réserves et command buffers, rendu dynamique (effacement), copies, barrières de `synchronization2`, surface et chaîne d'images depuis une poignée de fenêtre (Win32, X11, Wayland, Android), usages permis de la surface ; table des objets natifs, époques, compteur de retraits, emprunts, jeton (les sept invariants du §10) | `crates/t3dd_vulkan_bridge/{Cargo.toml,src/lib.rs,src/instance.rs,src/device.rs,src/queue.rs,src/sync.rs,src/memory.rs,src/encode.rs,src/surface.rs,src/table.rs,src/epoch.rs,src/readback.rs}` | validation ; `tracel-ash` (DEC-241) ; inscription (DEC-086) | essais de la frontière sous lavapipe en CI (sanitiseurs sous Linux), dont `native_table_concurrent_create_encode_release`, `view_keeps_its_resource`, `heap_kept_while_resource_placed`, `null_descriptor_before_destroy`, `wrong_device_is_refused`, `batch_is_not_sync`, `resubmit_crossing_release_never_frees_early`, `readback_writer_blocks_borrow` et `upload_memory_refuses_writable_view` ; amendement 5, ligne 6 : le cœur de l'appareil (instance, chargeur, appareil, files) possédé ensemble par l'appareil et ses surfaces vivantes, la surface native détruite avant l'instance, la fin d'une surface après F3 sans file de retrait (P194) ; essai `surface_outlives_its_device_without_waiting` |
| `vulkan-pont-L2` frontière Vulkan, second jeu | tas de descripteurs EXT, tampon de descripteurs EXT, jeu à mise à jour après liaison, pipelines (cache, binaires KHR), dessin indirect à compte, commandes générées EXT, mesh EXT, requêtes d'horodatage et étalonnage, structures d'accélération KHR, mémoire et sémaphores externes, `VK_EXT_device_fault` et rapport d'adresses, marqueurs des fabricants, priorité globale, budget mémoire ; le contrôle des accès déclarés (§3.9, DEC-241) : table des enregistrements d'accès, entrée des accès déclarés de `submit`, règle et refus ; la recherche des ressources de la même plage derrière `gpu.validate.aliases`, et sa mesure par `bench/gpu-alias-controle`, avec contre sans, dans le jeu livré (P168, DEC-253, retouches de l'amendement 7) | `crates/t3dd_vulkan_bridge/src/{descriptor_heap,descriptor_buffer,descriptor_indexing,pipeline,indirect,generated_commands,mesh,query,accel,external,fault,priority,budget}.rs` | `vulkan-pont-L1` | essais de la frontière sous lavapipe pour ce qu'il porte ; le reste : essais de compilation et d'ouverture refusée par son nom ; `missing_cut_is_refused_in_production`, `cross_queue_access_without_wait_is_refused`, `write_after_reads_on_two_queues_waits_both`, `declared_access_check_allocates_nothing`, `access_records_full_is_named` (listes d'accès écrites à la main) |
| `vulkan-L1` réalisation Vulkan, premier jeu | adaptateurs et capacités (plancher 1.3, familles, types de mémoire, dont « allouée paresseusement » pour `tile_based`), ouverture, files et compteurs, tas et placement, tables (le premier chemin de la chaîne que l'appareil porte), encodage des copies, effacements et coupures, soumission, veille (attente de plusieurs sémaphores), surface (acquisition à délai nul ; chemins `copy` avec l'usage de destination de transfert lu, `direct`) | `crates/t3dd_gpu_vulkan/{Cargo.toml,src/lib.rs,src/adapter.rs,src/device.rs,src/queue.rs,src/memory.rs,src/table.rs,src/encode_base.rs,src/surface.rs,src/watch.rs}` | `gpu-L4`, `vulkan-pont-L1` | jeu de conformité (sous-ensemble de base) et `p2-image-d-essai` hors écran sous lavapipe, en CI |
| `vulkan-L2` dessins, calcul, pilotage, temps | pipelines (cache, binaires KHR), dessins, lancements, lot indirect niveau 1 avec sa chaîne de repli (compte GPU, dessins multiples mis à zéro par le GPU, boucle), niveau 2 (commandes générées EXT), bandes gardées (command buffers réexécutés), portées de temps et étalonnage | `crates/t3dd_gpu_vulkan/src/{pipeline,encode_draw,indirect,kept,timing}.rs` | `vulkan-L1`, `vulkan-pont-L2`, `gpu-L6`, `gpu-L7` ; pour la mise à zéro par le GPU : `noyaux-L1` | conformité des niveaux 1 et 2 sous lavapipe ; chaque chemin de repli par un profil simulé (`indirect_batch_count_from_gpu`) ; `kept_tape_is_not_reencoded`, `kept_tape_after_destroy_is_not_resubmitted`, `kept_batch_survives_worker_pool_resets` |
| `vulkan-L3` chaîne de liaison et tuiles | chaîne de liaison complète (tas EXT, tampon EXT, indexation) et son réglage `gpu.vulkan.binding` ; mémoire de tuile des GPU mobiles (mémoire allouée paresseusement, attachements transitoires, relecture locale du rendu dynamique, passes à phases) | `crates/t3dd_gpu_vulkan/src/{binding_chain,tile}.rs` | `vulkan-L2` | `capability_paths_follow_profiles` pour chaque chemin de liaison ; conformité sous chaque valeur de `gpu.vulkan.binding` que lavapipe porte, les autres par profil simulé |
| `vulkan-L4` mesh, rayons, partage, diagnostic, priorité | mesh EXT, structures d'accélération, mémoire et sémaphores externes (surfaces partagées), diagnostic (faute de l'appareil, rapport d'adresses, marqueurs des fabricants), crochet de capture RenderDoc s'il est présent, file de fond à priorité globale basse | `crates/t3dd_gpu_vulkan/src/{mesh,accel,share,diag,priority}.rs` | `vulkan-L3`, `gpu-L8`, `gpu-L9`, `gpu-L10` | conformité complète sous lavapipe (mesh : lavapipe le liste, K7 ; rayons : profils simulés) ; `paused_pass_is_named_by_markers` sous lavapipe (le lot relit la règle de l'attente soumise avant son signal) |
| `d3d12-pont-L1` frontière Direct3D 12, premier jeu | table des objets natifs en cases `ArcSwapOption`, comme Metal ; marques de la ligne P178 après lecture de celles de `windows` ; fabrique DXGI, adaptateurs (identifiant stable, architecture : GPU à tuiles, mémoire unifiée), appareil, files et fences (événement sur plusieurs fences), tas et ressources placées, ressources, tas de descripteurs visibles des shaders, allocateurs et listes, passes de rendu (effacement, actions de début et de fin), copies, barrières renforcées, chaîne d'échange depuis une fenêtre (modèle à bascule, objet d'attente) ; table des objets natifs, époques, compteur de retraits, emprunts, jeton (les sept invariants du §10) | `crates/t3dd_d3d12_bridge/{Cargo.toml,src/lib.rs,src/factory.rs,src/device.rs,src/queue.rs,src/memory.rs,src/descriptor.rs,src/encode.rs,src/swapchain.rs,src/table.rs,src/epoch.rs,src/readback.rs}` | validation ; inscription (DEC-086) | essais de la frontière sous WARP en CI, dont `native_table_concurrent_create_encode_release`, `view_keeps_its_resource`, `heap_kept_while_resource_placed`, `null_descriptor_before_destroy`, `wrong_device_is_refused`, `batch_is_not_sync`, `resubmit_crossing_release_never_frees_early`, `readback_writer_blocks_borrow` et `upload_memory_refuses_writable_view` ; amendement 5, ligne 6 : le cœur de l'appareil (fabrique, appareil, files) possédé ensemble par l'appareil et ses surfaces vivantes, la fin d'une surface après F3 sans file de retrait (P194) ; essai `surface_outlives_its_device_without_waiting` |
| `d3d12-pont-L2` frontière Direct3D 12, second jeu | signatures racine et états de pipeline, bibliothèque de pipelines, exécution indirecte et signatures de commandes, mesh, horodatages et étalonnage, DXR, tas et fences partagés, DRED, résidence (`MakeResident`, `Evict`, budget et sa notification), priorité dynamique, crochet de DirectStorage, ressources réservées et retour d'échantillonnage, taux d'ombrage variable ; le contrôle des accès déclarés (§3.9, DEC-241) : table des enregistrements d'accès, entrée des accès déclarés de `submit`, règle et refus ; la recherche des ressources de la même plage derrière `gpu.validate.aliases`, et sa mesure par `bench/gpu-alias-controle`, avec contre sans, dans le jeu livré (P168, DEC-253, retouches de l'amendement 7) | `crates/t3dd_d3d12_bridge/src/{pipeline,indirect,query,raytracing,share,dred,residency,priority,storage,sparse,shading_rate}.rs` | `d3d12-pont-L1` | essais de la frontière sous WARP pour ce qu'il porte (mesh, rayons : essais de compilation et refus nommé) ; `missing_cut_is_refused_in_production`, `cross_queue_access_without_wait_is_refused`, `write_after_reads_on_two_queues_waits_both`, `declared_access_check_allocates_nothing`, `access_records_full_is_named` (listes d'accès écrites à la main) |
| `d3d12-L1` réalisation Direct3D 12, premier jeu | adaptateurs et capacités (plancher : modèle 6.6 et barrières renforcées ; architecture ; palier des passes de rendu), ouverture, files et fences, tas et placement (classes de tas des paliers 1 et 2), tables par indexation directe, encodage des copies, effacements et coupures (barrières renforcées, passes de rendu toujours employées), soumission, veille (événement sur plusieurs fences), surface (chaîne d'échange, objet d'attente ; chemins `direct` et `copy`, ce dernier vérifié par le lot, §3.20) | `crates/t3dd_gpu_d3d12/{Cargo.toml,src/lib.rs,src/adapter.rs,src/device.rs,src/queue.rs,src/memory.rs,src/table.rs,src/encode_base.rs,src/surface.rs,src/watch.rs}` | `gpu-L4`, `d3d12-pont-L1` | jeu de conformité (sous-ensemble de base) et `p2-image-d-essai` hors écran sous WARP, en CI |
| `d3d12-L2` dessins, calcul, pilotage, temps | pipelines et bibliothèque, dessins, lancements, lot indirect niveau 1 (exécution indirecte à compte), niveau 2 (constantes et tampons), bandes gardées (listes réexécutées), portées de temps et étalonnage | `crates/t3dd_gpu_d3d12/src/{pipeline,encode_draw,indirect,kept,timing}.rs` | `d3d12-L1`, `d3d12-pont-L2`, `gpu-L6`, `gpu-L7` | conformité des niveaux 1 et 2 sous WARP ; `kept_tape_is_not_reencoded`, `kept_tape_after_destroy_is_not_resubmitted`, `kept_batch_survives_worker_pool_resets` |
| `d3d12-L3` résidence, files, tuiles | résidence (budget, tas évinçables), file de fond (priorité « au repos » si acceptée, sinon tranches), transfert entre deux files en disposition commune (le trou du §3.2 P-14 évité), passes de rendu pour les GPU à tuiles (rejet, suspension et reprise) | `crates/t3dd_gpu_d3d12/src/{residency,priority,handoff,tile}.rs` | `d3d12-L2` | `folded_queue_keeps_semantics` avec de vraies files sous WARP ; essai du transfert à deux files ; conformité des passes à phases |
| `d3d12-L4` mesh, rayons, partage, diagnostic | mesh, DXR, tas et fences partagés, DRED et diagnostic, crochet de capture PIX s'il est présent | `crates/t3dd_gpu_d3d12/src/{mesh,accel,share,diag}.rs` | `d3d12-L3`, `gpu-L8`, `gpu-L9`, `gpu-L10` | conformité complète sous WARP (mesh et rayons : profils simulés, WARP ne les porte pas) ; `paused_pass_is_named_by_markers` ; `provoked_fault_names_the_pass` par le retrait volontaire de l'appareil (le lot relit sa règle ; s'il ne la tient pas, `device_removed` est refusé et le critère retombe sur la pause seule, dit au rapport) |
| `vulkan-pont-xr` session d'un casque sous Vulkan (amendement 7, DEC-251) | l'option `xr` de `t3dd_vulkan_bridge` et de `t3dd_gpu_vulkan` (dépendance `openxr` 0.22.0 sans défaut) ; F33 : `xr_adapter`, `create_xr_session` (liaison sur la file principale, garde du cœur, chaînes d'images, `XrSession`, `XrFrameGate`), sous `XR_KHR_vulkan_enable` et `XR_KHR_vulkan_enable2` ; dans la réalisation, `xr_adapter`, `create_xr_session` et `XrSessionParts`, la surface de runtime (`RuntimeImages`) ; **la lecture des pages des deux extensions** (P196, P199 : qui crée quoi, versions) et la levée du blocage seulement si elles tiennent ; P113, P197, P198, P200 ; **retouches de l'amendement 7** : la porte du verrou `xr_audit_gate` et sa liste (P113, P196, P197, P199 ; P202 et P203 pour la seule voie `enable2`), vidée ligne par ligne à mesure des lectures, la ligne de l'annexe écrite au même commit ; P202 et P203 ; la fonction interne qui juge l'appareil par `GpuDevice::realization` | `crates/t3dd_vulkan_bridge/src/xr.rs`, `crates/t3dd_gpu_vulkan/src/xr.rs`, et dans les fichiers des lots L1 de ces crates : la ligne `mod` sous l'option, ses réexportations, l'option `xr` et la dépendance dans les deux `Cargo.toml` (règle de partage) ; la ligne `openxr` du `[workspace.dependencies]` racine si elle n'y est pas | la porte de P1 ; `vulkan-pont-L1`, `vulkan-L1`, `gpu-L4` ; `openxr` admis par `cargo deny` ; inscription inchangée (crate déjà inscrite) ; pas `openxr-pont-L1` : les essais qui ont besoin d'une instance prennent `openxr` avec `loaded` en dépendance d'essai (retouches de l'amendement 7) | `xr_session_refused_until_audited`, `xr_binding_absent_without_its_option` ; et, les lignes lues, `xr_queue_calls_take_the_submission_token`, `xr_session_keeps_its_device`, `xr_runtime_images_leave_before_their_chain`, `xr_image_released_in_the_expected_layout` sur un runtime sans casque là où il tourne, sinon sautés et dits ; chaque bloc `unsafe` a son `// SAFETY:` qui cite sa ligne ; `tools/check.sh` |
| `d3d12-pont-xr` session d'un casque sous Direct3D 12 (amendement 7, DEC-251) | l'option `xr` de `t3dd_d3d12_bridge` et de `t3dd_gpu_d3d12` ; F33 sous `XR_KHR_D3D12_enable` (adaptateur par l'identifiant que le runtime donne, niveau minimal, liaison de l'appareil et de la file principale) ; même contenu que `vulkan-pont-xr` pour le reste ; **la lecture de la page de l'extension** (P196) et des règles de Direct3D 12 que P197 et P200 laissent non vérifiées ; **retouches de l'amendement 7** : la porte `xr_audit_gate` et sa liste (P113, P196, P197, P200, P201), P201 (la reprise des images du runtime) | `crates/t3dd_d3d12_bridge/src/xr.rs`, `crates/t3dd_gpu_d3d12/src/xr.rs`, et les mêmes lignes dans les fichiers des lots L1 de ces crates | la porte de P1 ; `d3d12-pont-L1`, `d3d12-L1`, `gpu-L4` ; `openxr` admis par `cargo deny` ; pas `openxr-pont-L1` (dépendance d'essai `openxr` avec `loaded`, retouches de l'amendement 7) | les mêmes essais, sous Direct3D 12 ; `tools/check.sh` |
| `metal-pont-xr` le casque d'Apple, services de composition (retouches de l'amendement 7 ; DEC-251 appliquée par analogie) | l'option `xr` de `t3dd_metal_bridge` et de `t3dd_gpu_metal` (dépendance `objc2-compositor-services` 0.3.2 sans défaut, options au plus juste, après son téléchargement accordé) ; F34 : `compositor_adapter`, `create_compositor_session`, `CompositorRenderer`, `CompositorFrameGate`, la surface de la couche (textures inscrites à `acquire`, présentation encodée à `present`) ; dans la réalisation, `compositor_adapter`, `create_compositor_session` et `CompositorSessionParts` ; la porte `xr_audit_gate` de la frontière Metal et sa liste (P204, P205, P206) ; **la lecture de la documentation des services de composition** (vie de la couche, ordre de la boucle, vie des textures, file de la couche sous Metal 4) et la levée du blocage seulement si elle tient ; la relecture message par message de P207 pour ses messages | `crates/t3dd_metal_bridge/src/compositor.rs`, `crates/t3dd_gpu_metal/src/compositor.rs`, et dans les fichiers des lots L1 de ces crates : la ligne `mod` sous l'option, ses réexportations, l'option `xr` et la dépendance dans les deux `Cargo.toml` (règle de partage) ; la ligne `objc2-compositor-services` du `[workspace.dependencies]` racine | la porte de P1 ; `metal-pont-L1`, `metal-L1`, `gpu-L4` ; l'amendement 2 de `presentation.md`, qui ne l'établit pas : la voie retenue par le mainteneur pour recevoir la couche ; le téléchargement d'`objc2-compositor-services` et la compilation pour visionOS accordés par le mainteneur ; `cargo deny` | `xr_session_refused_until_audited` sous Metal ; les lignes lues, sur un casque ou son simulateur là où il tourne, sinon sautés et dits : la surface de la couche rend ses textures avant la fin de la soumission de leur image, la présentation est encodée avant la validation (Metal 3) ou après, sur la file de la couche (Metal 4) ; `cargo check` et `cargo clippy` pour `aarch64-apple-visionos` sans avertissement ; chaque bloc `unsafe` a son `// SAFETY:` qui cite sa ligne ; `tools/check.sh` |
| `travaux-L1` graphes de travail | module `gpu_work_graphs`, éteint : crate `t3dd_gpu_work_graphs` (métadonnées de module, extension de niveau 3 donnée à la réalisation Direct3D 12) | `crates/t3dd_gpu_work_graphs/**` | `d3d12-L4` | conçu, bloqué sans le matériel ; essai de sélection ; `work_graphs_off_costs_nothing` |
| `offload-L1` répartiteur | module `offload` : mesure, décision, travaux de fond, bascule et épinglage de version ; commandes `offload.*` | `crates/t3dd_offload/**` | `gpu-L7` ; l'amendement « choix de la version d'un nœud » d'`ordonnanceur.md` et l'amendement « table des modules » de `core.md` (§13.6) | essai de décision avec charges inventées ; `offload_off_costs_nothing`, `offload_variant_pin_is_obeyed` ; `bench/offload` |
| `noyaux-L1` noyaux communs | encodage d'un tampon indirect, zéros et compaction d'arguments, somme préfixe, tri par base stable | `crates/t3dd_gpu_kernels/**` | `gpu-L6` ; `shaders-et-pipelines.md` validé et son premier lot | conformité des noyaux (résultats comparés au processeur) |

**`t3dd_gpu_kernels` n'a pas de script de build** (DEC-094) : ses noyaux sont compilés par
l'outillage de `shaders-et-pipelines.md` (la même voie que tous les shaders du moteur), et la
crate n'embarque que leurs artefacts et leur forme ; si ce design-là exige un script de build,
il le justifie chez lui.

**Les appels natifs de Metal, lot par lot** (amendement 2, ligne 18 : tout appel natif est dans
la frontière, et chacun a un lot de frontière, un seul ; « bloquée » : écrite, rend
`gpu.path_blocked` ou `module_not_chosen` là où Metal ne l'a pas) :

| Fonction | `metal-pont-L1`, première partie (écrite, puis reprise par la seconde) | `metal-pont-L1`, seconde partie | `metal-pont-L2`, et son fichier |
|----------|-------------------------------------------|---------------------------------|-----------------|
| F1, F5, F11 (sauf `is_ready`), F19 | toutes | — (F19 : l'attente unique de F3 couvre les valeurs armées) ; amendement 5 : `take_service_point` (F11) | — |
| F2 | première version | les cinq limites `gpu.objects.*`, `close_wait`, le plancher des cinq systèmes d'Apple (P2 ; amendement 7 : tvOS 18 et visionOS 2 y entrent, le refus « non décidé » est retiré), la table remplie de la vue neutre | — |
| F3 | garde sans attente | l'ordre de destruction et l'attente unique bornée, le rendu des objets revenus en vol ; amendement 5 : le cœur partagé avec les surfaces vivantes, rendu par le dernier (P194) | — |
| F4 `lost`, `read_fault` | — | — | toutes (`diag.rs`) |
| F6 | tampons, textures, propres et placés | la marque « anneau d'envoi » et son refus des usages d'écriture | ressources réservées (`sparse.rs`), cibles sans mémoire (`memoryless.rs`) |
| F7 | vues de tampons et de textures | case réservée d'une vue en attente de résidence (P180) | `create_sampler` (`sampler.rs`), vues de structures (`accel.rs`) |
| F8, F27 | — | — | toutes (`compile.rs`) |
| F9 | — | — | toutes (`accel.rs`) |
| F10 | — | — | toutes (`sparse.rs`) |
| F11 `is_ready`, F20 | rendu en deux temps des ressources propres | bit « prête » du mot d'état, une validation par point de service | — |
| F12 | — | `UploadRing`, `begin_region`, `upload_slice` (amendement 5, ligne 4) | `rewrite_before_submit`, `mailbox` (`mailbox.rs`) |
| F13 | première version | codes découpés (`gpu.readback_unavailable`, `gpu.readback_not_requested`, `gpu.readback_abandoned`), pas `READBACK_SLOT_ALIGNMENT` ; amendement 5 : `create_readback_ring`, `release_readback_ring` ; amendement 8 : `readback_slot`, `readback_slot_in`, `try_take`, le rang propre d'un anneau | — |
| F14, F32 | — | — | toutes (`diag.rs`) |
| F15 | `open_batch`, `recycle`, `discard` (code `gpu.pool_mismatch`) | `reserve_frame_pools`, `FramePool`, `BackgroundPool`, secours, emprunt, croissance, retour à l'origine en vol ; amendement 5 : réservoirs en `ArrayQueue`, `reserve_frame_pools` sur le tableau de l'appelant | `KeptPool` (`kept.rs`) |
| F16 | effacement (F16a, F16i), copies (F16h), copie vers une case (F16o) | coupures (F16j) ; chaîne des cases de lecture (F16o) ; alignements de P53 | calcul et ses données poussées et pipelines (`compute.rs`) ; dessins, pose de pipeline (F16b), données poussées (F16c), mesh (F16f), tuiles et encodeur parallèle de Metal 3, P141 (`draw.rs`) ; états de profondeur et de gabarit (`depth_stencil.rs`) ; indirect, niveau 2 (F16e, F16q, F16u, `indirect.rs`) ; exécution d'un tampon gardé (F16n, `kept.rs`) ; structures (`accel.rs`) ; portées de temps (`counters.rs`) ; marqueurs et étiquettes (F16k, F16l, F16t, `diag.rs`) |
| F17 | `verify` | — | `encode_kept`, `encode_kept_icb` (`kept.rs`) |
| F18 | `submit` d'un lot | plusieurs lots par envoi, attentes à `submit`, command buffer d'attente de Metal 3, chaîne des cases suivie avant leur passage d'état ; amendement 8 : un `commit(_:count:)` par suite de lots sous Metal 4, le tableau dans la boîte du jeton | `resubmit_kept` (`kept.rs`) |
| F21 | — | `create_surface`, `configure`, `set_hdr_metadata`, `acquire`, `present`, `recreate`, `resize_layer`, `display_link` (l'essai `display_link_drawable_is_held_when_not_presented` de `metal-L1` en dépend) et les réglages de `DisplayLinkControl` (amendement 3), `presented_times` ; amendement 5 : `setAllowsNextDrawableTimeout`, `CACurrentMediaTime`, `presentedTime` des images gardées, l'espace de couleur (`setColorspace`, `NSColorSpace`, `CGColorSpace::with_name`), `residencySet`, `setPaused` du délégué, `exec_async` de la fin hors du fil principal, la taille et le format de l'image comparés à `present` | `wait_frame_latency`, `set_present_mode`, `release_unpresented`, bloquées sous Metal (`blocked.rs`) |
| F22 | — | — | `set_label` (`diag.rs`, avec les étiquettes de F16) ; `capture_begin`, `capture_end` (`capture.rs`) |
| F23 | — | — | toutes (`share.rs`) |
| F24 | — | — | toutes (`counters.rs`) |
| F25 | — | — | toutes (`budget.rs`) |
| F26 | — | — | toutes (`adapter_watch.rs`) |
| F28, F29, F30, F31 | — | — | bloquées sous Metal (`blocked.rs` ; F29 : contrat écrit, chemin en P4) |
| F34 (retouches de l'amendement 7) | — | — | — : lot `metal-pont-xr`, après la porte de P1 (`compositor.rs`, sous l'option `xr`) ; F33 n'est pas sous Metal |

Le corps qui dit « lot `metal-L1` » pour le lien d'affichage (§3.20) parle de la lecture de
ses fiches, faite pour la latence, les fils et la fin du lien par l'amendement 3 (il reste à
`metal-L1` l'image du lien non présentée, P157) ; l'appel natif, et le contrôle du lien, sont à la
seconde partie de `metal-pont-L1`.

**Le premier aperçu, au plus tôt, sans faire de Metal le cas général.** Pour qu'un exemple
montre une image d'essai dans une fenêtre sur la machine de mesure, il faut, de ce design :

1. `metal-pont-L1`, **en même temps que** `gpu-L1` (la frontière ne dépend d'aucune crate du
   moteur ; `gpu-L1` attend `t3dd_module`) ;
2. `gpu-L2`, puis `gpu-L3` (à sa fin, `p2-image-d-essai` écrit déjà sa mire en PNG sur le
   backend de référence) ;
3. `gpu-L4` (les surfaces) ;
4. `metal-L1` : `p2-image-d-essai` tourne sur Metal, hors écran.

Puis, de `presentation.md` : la fenêtre (`t3dd_platform`), le fil de présentation et l'exemple
`p2-fenetre`, qui présente la mire par `GpuSurface::present`. **Six lots de ce design** (dont un
en parallèle dès le départ), **aucun shader requis**, parce que la mire entre dans l'image de
la couche par le chemin `copy` : envoyée, effacée et **copiée** (une copie d'encodeur de copie,
pas une passe de rendu). Ce chemin a deux conditions, lues dans la documentation d'Apple (A12)
et tenues par `metal-L1` : la couche est réglée avec `framebufferOnly` faux (Apple dit que cela
coûte, `bench/gpu-presentation-copie` le chiffrera), et l'image de sortie a **le même format de
pixels** et le même nombre d'échantillons que la couche (elle est créée au format de la couche).
Le premier triangle demande en plus `gpu-L6`, `gpu-L7`, `metal-pont-L2`, `metal-L2` et le
premier lot de `shaders-et-pipelines.md` ; il permet aussi le chemin `compose`, qui rend à la
couche son réglage le plus rapide.

**Les deux autres réalisations suivent le même contrat, lot par lot** : `vulkan-pont-L1` et
`d3d12-pont-L1` peuvent partir dès la validation, en même temps que `metal-pont-L1` (une place
chacun, selon la conduite du chantier) ; `vulkan-L1` et `d3d12-L1` partent dès `gpu-L4`, comme
`metal-L1`, et jouent le même jeu de conformité en CI. Rien dans `t3dd_gpu` n'est écrit pour
Metal : la machine de mesure ne décide que de l'endroit où l'on **mesure** en premier.


## 15. Amendements

**Amendement 1 (2026-11-27)** : les lignes 1 à 9 portent les neuf réponses du mainteneur aux
questions du §13.4 (**validées par DEC-241 et DEC-242**) ; les lignes 10 à 31 sont des
précisions écrites sans question (**DEC-233** : les dix demandes du design `presentation.md`,
son §13.6, un retour de l'auteur de `metal-pont-L1`, et les précisions de la relecture de cet
amendement), à consigner dans `docs/plan/decisions.md` par l'agent qui conduit. Le statut et le
bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | Question 1 (a) : `tracel-ash` 0.39.5 à version exacte, dépendance de la seule crate-frontière Vulkan ; retour à `ash` dès qu'il publie les extensions de tête ; demande à `deny.toml` | §10, §13.1, §13.4, §13.6 |
| 2 | Question 2 (a) : `reopen` est le défaut décidé de `gpu.lost.policy` | §3.21, §9, §13.4 |
| 3 | Question 3 (a) : les trois crates-frontière partent avant la porte de P1, sur deux places de plus (DEC-242), la crate Metal en premier ; tout le reste attend la porte de P1 | §13.4, §14 |
| 4 | Question 4 (a) : famille Apple7 au moins (`APPLE_FAMILY_FLOOR`) ; un Mac à processeur Intel est refusé par son nom | §3.6, §9 (constantes), §11, §13.1, §13.4 |
| 5 | Question 5 (a) : macOS 15, iOS 18 et iPadOS 18 au moins (`APPLE_SYSTEM_FLOOR`) ; le chemin Metal 3 a toujours ses ensembles de résidence, et la déclaration des tas par encodeur n'est pas écrite | §3.6, §3.7, §3.11, §9, §13.4 |
| 6 | Question 6 (a) : `offload` actif par défaut ; la ligne de la table des modules de `core.md` §3.2 est demandée mot pour mot | §3.3, §13.4, §13.6 |
| 7 | Question 7 (a) : les deux seuils de C-5 sont fixés | §12, §13.4 |
| 8 | Question 8 (b) : le contrôle des accès déclarés, gardé en production. Il vit dans la crate-frontière, tourne dans `SubmitTask`, et garde un enregistrement d'accès par ressource (précisé ligne 21) ; il refuse par `gpu.cut_missing`, et l'encodage saute une commande qui nomme une ressource non déclarée (`gpu.access_undeclared`). Coût par image écrit, non mesuré, chiffré par `bench/gpu-soumission`. Réglage `gpu.validate.declared_accesses`, `true` : l'éteindre est une exception que le projet choisit. P58 passe au contrôle ; un accès non déclaré reste la limite connue | §1, §3.9, §3.15, §7 (D8), §8 (T-GPU-9), §9, §10 (classes, P58, P144, comptes), §12, §13.1 (écart partiel à T-GPU-9), §13.2, §13.4, §14 |
| 9 | Question 9 (a) : le cache du pilote est relu, et sa limite est déclarée | §3.14, §10, §13.4 |
| 10 | Demande 1 de `presentation.md`, acceptée : `GpuSurface` est `Send` ; sous Apple, les appels de la couche prennent un marqueur du fil principal ; recréation en deux temps | §3.20, §4, F21, P154 |
| 11 | Demande 2, acceptée : le lien d'affichage de Metal, son puits, l'image du lien non présentée (tenue), la présentation à une heure | §3.20, F21, P155 à P158 |
| 12 | Demande 3, acceptée : sous DXGI, l'objet d'attente borné, la latence k, la déchirure, les statistiques, le statut « occultée », la chaîne de composition (non vérifiée), les luminances et l'identité des sorties | §3.20, F21, P159 à P161 |
| 13 | Demande 4, acceptée : sous Vulkan, l'identifiant et l'attente de présentation, les heures de présentation, le mode FIFO « le plus récent prêt », le changement de mode sans recréer ; la libération sans présentation, écrite et bloquée jusqu'à `vulkan-L4` | §3.20, F21, P162 à P165 |
| 14 | Demande 5, acceptée : `present` à une heure visée, un ticket rattaché au numéro d'image, des heures marquées affichée, remplacée ou estimée | §3.20, §4, F21 |
| 15 | Demande 6, acceptée : F31 étendue (sommeil, mode, rapport des outils des fabricants), le sommeil refusé sur un worker de frame | §3.20, F31, P109 |
| 16 | Demande 7, acceptée : réécrire une région de l'anneau d'envoi avant la soumission ; une boîte aux lettres écrite après la soumission (non vérifiée) | §3.20, F12, P166, P167 |
| 17 | Demande 8, acceptée : `CommandTape` est `Send` | §3.20 |
| 18 | Demande 9, acceptée : `GpuAdapterInfo::displays` en `DisplayKey`, après l'amendement de `core.md` | §3.20 |
| 19 | Demande 10, **rendue au mainteneur** : les poignées natives pour OpenXR touchent l'invariant 1 du §10 ; deux voies écrites, rien d'écrit d'ici là | §3.20 |
| 20 | (retour de l'auteur de `metal-pont-L1` après le squelette de la crate, 2026-11-27 ; précision écrite par l'agent qui conduit, DEC-233) **`block2` 0.6.2 devient une dépendance directe de la crate-frontière Metal** : le bloc de notification des événements partagés (§3.11) se bâtit par ses types, que `objc2-metal` ne réexporte pas ; c'est la version que `objc2-metal` tire déjà (lue dans le cache de la machine : licence MIT, une seule dépendance, `objc2`). **La crate-frontière Metal prend `raw-window-handle`** (déjà à la table) pour recevoir la poignée de fenêtre, empruntée (`WindowHandle<'_>`, dont la construction depuis une valeur brute est `unsafe` dans cette crate), jamais une poignée brute : elle ne dépend d'aucune crate du moteur, le trait `SurfaceWindow` reste dans `t3dd_gpu`. La couche s'attache à la vue native par un message Objective-C direct (`objc2`), sans dépendance de plus (ni `objc2-app-kit` ni `objc2-ui-kit`) ; ses préconditions sont celles de l'audit (P83, P154, P169, P170) ; une poignée d'une autre sorte qu'AppKit ou UIKit est refusée par son nom (ligne 23). Lot : `metal-pont-L1` | §10 (table des dépendances), §3.11, §3.20 |
| 21 | Le contrôle des accès déclarés, précisé pour être codé : un enregistrement par ressource (le dernier écrivain, et les lectrices depuis lui, file par file), la règle de chaque cas, la coupure qui compte (celle de la frontière de la passe qui accède, demandée à `render-graph.md`), la taille (96 octets) et la table réservée (réglage `gpu.validate.access_memory_permille`, refus `gpu.access_records_full`) ; il vient avec `metal-pont-L2` (et les autres L2), jamais avec `metal-pont-L1` ; il n'est pas de la logique du moteur | §3.9, §9, §13.6, §14 |
| 22 | L'alias sans coupure `Alias` n'est pas tenu en production (P168, non tenue), et c'est dit ; la coupure donnée reste vérifiée (P60) | §3.9, §10 |
| 23 | La poignée de fenêtre de la frontière Metal : `WindowHandle<'_>` empruntée, sortes AppKit et UIKit seulement, toute autre refusée par son nom ; l'attache de la couche à la vue a ses lignes (P169, P170) | §3.20, §10, §14 |
| 24 | `MainThreadToken`, type de `t3dd_gpu` présent partout : `t3dd_gpu` ne nomme aucun type d'Apple, et la frontière refait sa propre vérification par `objc2` | §3.20, §4 |
| 25 | La table des objets natifs sans `unsafe` : des cases `ArcSwapOption` d'`arc-swap` 1.9.5 (Metal, Direct3D 12), des `AtomicU64` (Vulkan) ; la recherche et les pistes écartées sont écrites ; la case `UnsafeCell` n'est pas prise, et ne reviendrait que par un banc (DEC-086) | §10 (invariant 5, dépendances, les `unsafe` de structure), §6, §14 |
| 26 | Les marques `Send` et `Sync` posées à la main, une ligne d'audit chacune (P171 à P178), avec la règle d'Apple lue ou dite non vérifiée et ce qui la tient ; la voie « tout sur un fil » est écartée | §10, annexe, §14 |
| 27 | Le rendu en deux temps par l'époque notée après le nul (`K ≥ n`), sans relevé par case : exact contre le §3.12, jusqu'à deux points de service de plus | §3.12 point 6, §10 |
| 28 | Les règles d'emploi d'`arc-swap` sur l'encodage : amorçage de chaque worker hors image (demandé à `ordonnanceur.md`), une lecture tenue le temps d'un appel natif et jamais plus que les places rapides de la bibliothèque (`ARC_SWAP_FAST_SLOTS`, imposée par `arc-swap` 1.9.5), ni `load_full` ni `Arc` gardé ; la lecture `NativeRead` emprunte le jeton d'époque | §10 (invariant 5, constantes), §12, §13.6, §14 |
| 29 | Un objet rangé dans la table n'est changé qu'avant sa publication ou après son retrait (`Arc::get_mut`, `Arc::try_unwrap`), sinon refusé (`gpu.object_shared`) ; les tas, l'ensemble de résidence, les allocateurs, les tables d'arguments et les blocs ne sont pas dans la table et passent de main en main ; le bloc de notification est possédé par le fil de veille (`Send` seul) | §3.11, §10, P171, P172, P176 |
| 30 | La liste des types de `metal-pont-L1` est fermée (fences de Metal 3, états de profondeur et de gabarit, tables d'arguments de Metal 4, P179), et celle de `metal-pont-L2` (tas de compteurs, compilateur, archives) | §10, P171, P179 |
| 31 | P177 lue par `metal-pont-L1` ; « sept invariants » | §10, §14 |

Essais ajoutés (§12) :
- `missing_cut_is_refused_in_production`, `cross_queue_access_without_wait_is_refused`,
  `undeclared_direct_access_is_skipped`, `declared_access_check_allocates_nothing` ;
- `mac_with_intel_processor_is_refused_by_name` ;
- `surface_moves_between_threads`, `apple_layer_calls_need_the_main_thread` (essai de
  compilation), `display_link_drawable_is_held_when_not_presented`,
  `present_target_time_is_kept_or_said_estimated`, `rewrite_before_submit_refused_after_submission`,
  `vendor_sleep_refused_on_frame_workers`.

Réglage ajouté : `gpu.validate.declared_accesses`. Aucune question ouverte au §13.4 ; la demande 10
de `presentation.md` est rendue au mainteneur.

**Amendement 2 (2026-11-27)** : ce que l'écriture de la première partie de `metal-pont-L1`, sa
conformité courte, les deux conformités de cet amendement et le retour de l'auteur sur son
premier jeu de corrections ont montré. Les lignes 2, 4, 5 et 9 écrivent ce que l'agent qui
conduit a déjà décidé et envoyé à l'auteur, et la ligne 23 ce qu'il a décidé ensuite. **La
ligne 1 en diffère** : il avait demandé la même attente bornée pour une réserve ou un lot lâchés
en vol que pour la destruction de l'appareil ; le design dit qu'une réserve ou un lot lâchés en
vol **n'attendent pas** (cela peut arriver sur un worker de frame) et reviennent à leur origine,
et que seule la destruction de l'appareil attend. Les autres lignes sont tranchées ici, toujours
pour l'option la plus performante, après lecture des pages d'Apple le 2026-11-27. Toutes sont
des précisions sans question (**DEC-233**), à consigner dans `docs/plan/decisions.md` par
l'agent qui conduit, **sauf trois décisions laissées au mainteneur**, les questions 10, 11 et 12
du §13.4 (lignes 12, 17 et 11), dont l'option recommandée s'applique d'ici sa réponse (sauf la
question 10, où c'est l'option (b), le plancher validé). Le statut et le bloc « Validation » ne
changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | Détruire l'appareil : une seule attente, au plus `gpu.device.close_wait_ms` (réglage neuf, défaut : la valeur de `gpu.watch.hang_ms`), que chaque file atteigne sa dernière valeur soumise, puis tout est rendu, bloc et écouteur du veilleur en dernier ; sinon, ou après une perte (sans attente), les objets sont gardés jusqu'à la fin du processus. Un lot ou une réserve lâchés en vol ne font rien attendre et n'allouent rien : ils reviennent à leur origine (événement `gpu.pool_dropped_in_flight`, compté dans `gpu.status`). **Diffère de la demande de l'agent qui conduit** (en-tête) | §3.10, §3.11, §9, F3, P4, P81 |
| 2 | Un lot porte l'identité de sa réserve et ne se rend qu'à elle, par `recycle` (lot soumis) ou `discard` (lot encodé qu'on ne soumet pas), un seul code `gpu.pool_mismatch` ; la dernière valeur d'une réserve se note à la soumission ; `open_batch` rend `PoolRefused` (`gpu.pool_busy`, `gpu.pool_exhausted`) | §3.10, F15, P38, table de recoupement |
| 3 | Les attentes d'un envoi se donnent à `submit`, jamais à l'ouverture d'un lot ; sous Metal 3, un command buffer qui ne contient que les attentes est validé juste avant les lots, sous le même jeton, et gardé par le premier lot jusqu'à sa valeur ; sous Metal 4, l'attente de la file ; coût : un command buffer de plus par envoi qui attend une autre file, rien sinon ; la voie qui garde l'attente dans le lot est écartée par écrit | §3.11, §4, F15, F18, P74 |
| 4 | Les objets que Metal rend « à libérer plus tard » : une réserve de libération **par appel d'une fonction de la frontière** (F15, F16, F18, F21 sur le chemin d'une image ; F1, F2, F8, F27 hors image), retenue contre la réserve par appel natif, plus chère ; page amorcée par la tâche d'amorçage, gardée d'après le code source d'`objc4` (lu, pas un contrat) ; allocations du système relevées par les bancs ; ligne d'audit neuve P181 | §3.11, §12, §13.6, P181 |
| 5 | Le rendu d'un objet : tous les retraits de l'ensemble de résidence, une seule validation par point de service, puis le rendu | §3.12 (table des liens), P82 |
| 6 | Le veilleur ne rend bloc et écouteur qu'après l'attente unique de F3, sinon les garde ; rien ne dépend de la copie du bloc par Metal, que la fiche ne dit pas | §3.11, P81 |
| 7 | Les coupures sous Metal (fences de Metal 3, barrières de Metal 4) : règles d'Apple lues et écrites ; l'étage des attaches d'une passe de rendu reste non vérifié ; données à la seconde partie de `metal-pont-L1` | §3.9, P139, §13.3, §14 |
| 8 | La règle de l'invariant 2 s'écrit par **région** : aucune région qu'une tranche du processeur peut écrire n'est écrite par la carte, où que vive l'anneau. La marque « anneau d'envoi » se pose par F6, et un tampon marqué qui demande un usage d'écriture de la carte est refusé à sa création ; P17 et l'invariant 2 le disent ; `upload_slice` à la seconde partie de `metal-pont-L1`, `rewrite_before_submit` et `mailbox` à `metal-pont-L2` | §3.8, §3.13, §10 invariant 2, F6, P17, P30, §14 |
| 9 | Une seule façade publique dans une crate-frontière : F1 à F32 et leurs types, le reste `pub(crate)` ; le lot L2 y ajoute ses réexportations | §10 annexe, §14 (règle de partage) |
| 10 | Les réservoirs (`FramePool`, `BackgroundPool`, secours, emprunt, croissance) restent dans la frontière, raison écrite ; `KeptPool` et `encode_kept` à `metal-pont-L2` ; `gpu.pool_busy` gardé au sens restreint | §3.10, §14 |
| 11 | Sous Metal, une ressource n'est nommée qu'une fois résidente : placée dans un tas résident, tout de suite ; de son allocation propre, après le point de service qui l'a rendue résidente, sinon commande sautée et comptée (`gpu.not_resident_yet`) ; une case de vue sur une ressource pas encore prête garde la vue neutre (la table est remplie de la vue neutre à l'ouverture), puis est écrite par ce point de service ; contrôle par un bit du mot d'état, sans lecture de plus ; l'appelant lit l'état (`ResourceState`, `buffer_state`, `texture_state`, `DeviceBackend::is_ready`, F11 `is_ready` ; lots `gpu-L2`, `gpu-L3`, `metal-L1`) ; une création propre sous Metal demande le point de service qui la rendra prête, et le point de service qui rend prête une ressource demande l'image suivante, par la demande d'image du système que `frame.md` prévoit déjà (ce qui lui manque est demandé au §13.6). La voie d'un ensemble porté par le lot est étudiée et ne tient pas (lecture par indice ; rendu des ressources ajoutées) ; la voie d'un ensemble par fil créateur est écartée. Limite dite, **question 12 du §13.4** ; ligne d'audit neuve P180 | §3.8, §4, §13.2, §13.4, §13.6, F11, P180 |
| 12 | Constantes imposées lues et écrites au §9 : plus grand côté d'une texture 2D par famille (et la règle quand `objc2-metal` ne nomme pas une famille), alignement des copies de tampon (4 octets sur tous les systèmes d'Apple), alignement d'une copie vers un tampon, cibles de couleur par passe ; noms `APPLE_FAMILY_FLOOR` et `APPLE_SYSTEM_FLOOR` tenus par le code. **Le plancher reste celui de DEC-241** ; tvOS et visionOS : ouverture refusée par son nom (`gpu.system_floor_undecided`, F2, P2, son essai, vu par `gpu.adapter.list` et `module.blocked`), sans constante de version, **question 10 du §13.4** | §3.6, §9, §13.1, §13.4, F2, P2, P9, P40, P53 |
| 13 | L'essai de compilation refusée `native_read_cannot_outlive_its_guard` est remplacé par l'argument écrit et par `native_read_is_neither_send_nor_clone`, sans dépendance neuve | §10 invariant 5 (c), §12 |
| 14 | Les seize codes de refus nés de `metal-pont-L1` : gardés, renommé (`gpu.not_watch_thread`), retirés (`gpu.waits_full`, `gpu.readback_marks_full`) ou découpé ; codes neufs `gpu.pool_mismatch` (seul nom, le code de l'auteur s'y range), `gpu.readback_unavailable`, `gpu.readback_abandoned`, `gpu.system_floor_undecided` | §9 |
| 15 | P7 sous Metal (aucune limite de tas lue : non vérifiée sur ce point) ; les cinq limites `gpu.objects.*` passées séparément ; P171 et P173 nomment tout ce que leurs marques couvrent ; la liste de P171 s'accorde au §14 ; **la ligne 30 de l'amendement 1 est renversée** : les états de profondeur et de gabarit, et les tables d'arguments (P179), passent à `metal-pont-L2` | P7, F2, P171, P173, P179, §10 |
| 16 | P53 : la règle d'alignement des copies entre tampon et texture lue chez Apple ; le pas des cases de lecture `READBACK_SLOT_ALIGNMENT` nommé, au §3.13 aussi ; les cases qu'un lot écrit se chaînent dans les cases elles-mêmes (lien qui nomme l'anneau et la case, lu avant tout changement d'état, à la soumission comme au jet), sans capacité ni refus | P53, §3.13 |
| 17 | Pages d'Apple lues : P170 passe de « non vérifiée » à « contrôle » (sous AppKit, une vue fille de la frontière, au cadre de la vue reçue, sous ses sous-vues, héberge la couche, sans toucher la vue reçue ; sous UIKit, une sous-couche ; fil principal) ; la vue qui héberge déjà une couche est la **question 11 du §13.4** ; P33, P74, P81, P82 sourcées ; P139 sourcée sauf l'étage des attaches ; P171, P174, P177 et P179 restent « non vérifiées », avec ce qui manque ; P172 garde sa possession ; P88 lue pour Metal | §3.13, §3.20, §10, §13.3, §13.4 |
| 18 | Tout appel natif de Metal a un lot de frontière, un seul, et un fichier : table « Les appels natifs de Metal, lot par lot », avec la part de la seconde partie dans ce que la première a écrit ; F4 à `metal-pont-L2` ; le lien d'affichage à la seconde partie de `metal-pont-L1` ; `metal-L1` ne fait que la table des ressources | §14 |
| 19 | La ligne de `metal-pont-L1` dit sa seconde partie, sa liste fermée de fichiers et ses essais ; celle de `metal-pont-L2` ses ajouts et sa liste fermée complète ; la règle de partage des fichiers s'étend aux réexportations, aux options d'`objc2-metal` du lot L2, à l'étape `bridge-alloc` et à son profil ; le cas de conformité neuf est au lot `gpu-L3` (`residency.rs`) | §14 |
| 20 | P40 : l'indice d'une attache de couleur est borné par `APPLE_COLOR_TARGETS_PER_PASS` | P40, §9 |
| 21 | **Ce qui bouge face au design validé**, en entier : (a) réglage neuf `gpu.device.close_wait_ms` ; (b) l'arrêt du module peut être retenu **une fois**, au plus `gpu.device.close_wait_ms` (2 s par défaut), et après une perte les objets de l'appareil perdu sont gardés jusqu'à la fin du processus, soit au plus ceux de `gpu.lost.max_reopens` + 1 appareils ; (c) sous Metal seulement, une ressource de son allocation propre n'est nommable qu'après le point de service suivant, une vue posée sur elle lit la vue neutre pendant une image, et l'image suivante est demandée (limite neuve, question 12) ; (d) sous AppKit, la couche vit dans une vue fille de la frontière, sous les sous-vues de la vue reçue : une vue reçue qui héberge déjà une couche ne doit pas la recevoir (limite neuve, non détectable, question 11) ; aucune vue n'est plus refusée pour ses sous-vues ; (e) sous iOS, une copie de tampon à un décalage non multiple de 4 est refusée ; (f) P7 sous Metal ne compare plus la taille à une limite lue (non vérifiée sur ce point) ; P139 garde une part non vérifiée ; P170 passe à « contrôle » ; P180, P181, P182 et P183 sont neuves ; (g) sous Metal 3, un command buffer de plus par envoi qui attend une autre file ; (h) la surface validée change : les options d'ouverture (F2 : cinq limites séparées, attente de fermeture), la marque « anneau d'envoi » de la description d'un tampon (F6), `recycle` et `discard` dans F15 et le type d'erreur d'`open_batch`, `is_ready` dans F11, `buffer_state` et `texture_state` dans `GpuDevice` (§4) ; (i) F2, F3, F6, F7, F11, F12, F13, F15, F16, F17, F18, F20 et F21 sont partagées entre les lots de la frontière Metal, part par part (table du §14), et `metal-pont-L1` gagne trois critères : un essai d'allocation par fonction du chemin d'une image, les essais sautés sans carte, l'étape `bridge-alloc` ; (j) la ligne 30 de l'amendement 1 est renversée (ligne 15) ; (k) codes et événement : ligne 14 et `gpu.pool_dropped_in_flight` ; (l) tvOS et visionOS refusés en attendant la question 10 ; (m) demandes aux autres designs : à `frame.md`, une image de plus sur la demande d'image du système même sans nouveauté de la simulation ; à `ordonnanceur.md`, l'amorçage de la réserve de libération et, si les bancs le demandent, une réserve englobante ; à `render-graph.md`, lire l'état d'une ressource propre avant de la nommer ; à `workspace.md`, l'étape `bridge-alloc` dans la liste des étapes et dans `.github/workflows/ci.yml`, et son écriture par `metal-pont-L1` dans `tools/check.sh` et le `Cargo.toml` racine ; (n) trois questions ouvertes au §13.4 (10, 11, 12) ; (o) la commande validée `gpu.status` rend deux champs de plus : les lots et réserves lâchés en vol, les commandes sautées faute de résidence ; (p) la preuve « zéro allocation » de la frontière Metal est tenue par le contrôle complet d'avant fusion sur une machine qui a une carte, pas par la CI | toutes les sections citées |
| 22 | Ce que l'auteur a remonté de son premier jeu : `discard` entre dans F15 (ligne 2) ; la réserve de libération autour de chaque création d'encodeur et la garde des pièces d'un lot en vol **restent** (Apple ne garantit ni la reprise rapide, ni qu'une file retienne un command buffer ou un allocateur en vol) ; un tas lâché par son créateur et un point de service lâché en vol ont leur règle (P182, P183) | §3.10, §3.11, P182, P183 |
| 23 | Les essais d'allocation des crates-frontière tournent dans l'étape par défaut `bridge-alloc` de `tools/check.sh` (profil sans assertions de mise au point ; la plateforme choisie par `cfg` dans les crates, pas dans le script) ; les essais ordinaires gardent la vérification des messages d'`objc2`. Le contrôle complet la lance sur une machine qui a une carte ; sur une machine sans carte, CI comprise, ses essais disent « skipped » : la preuve est tenue avant fusion, pas par la CI. Lot : la seconde partie de `metal-pont-L1` écrit l'étape et le profil, sans toucher la CI ; la liste des étapes et `ci.yml` sont demandés à `workspace.md` ; l'en-tête du design le dit | en-tête, §12, §13.2, §13.6, §14 |

Essais ajoutés (§12) : `native_read_is_neither_send_nor_clone`,
`device_dropped_with_work_in_flight_frees_nothing_early`, `batch_returned_to_another_pool_is_refused`,
`metal3_wait_buffer_holds_the_next_batch`, `autoreleased_objects_end_with_their_call`,
`released_object_leaves_the_committed_set_first`, `watcher_outlives_its_armed_notifications`,
`clear_then_copy_is_ordered_by_its_cut`, `view_case_waits_for_residency`,
`own_allocation_is_named_from_the_next_image`, `metal_child_view_hosts_the_layer`,
`child_view_passes_events_to_its_parent`, `child_view_stays_under_existing_subviews`,
`device_visible_upload_ring_refuses_gpu_writes`, `readback_chain_across_two_rings_and_a_discarded_batch`,
`readiness_requests_the_next_image`, `undecided_apple_system_is_refused_by_name`,
`discarded_batch_frees_its_readback_slots`, `heap_creator_dropped_in_flight_keeps_its_heap`,
`service_point_dropped_in_flight_keeps_the_set` ; cas de conformité
`own_allocation_named_in_its_creation_image` ; un essai d'allocation par fonction du chemin d'une
image de la frontière Metal, dans l'étape `bridge-alloc` ; les essais qui demandent une carte se
disent sautés sur une machine sans adaptateur au plancher. Essai retiré :
`native_read_cannot_outlive_its_guard`.

Réglage ajouté : `gpu.device.close_wait_ms`. Questions ouvertes : 10, 11 et 12 du §13.4.

**Amendement 3 (2026-11-28)** : cinq précisions venues de l'écriture de la seconde partie de
`metal-pont-L1` et du design `presentation.md`, toutes sans question (**DEC-233**), à consigner dans
`docs/plan/decisions.md` par l'agent qui conduit. Les lignes 6 à 8 viennent
d'une seconde passe, demandée par l'agent qui conduit. Ce qu'il change pour le mainteneur : sous macOS
et iOS, régler le rythme de l'affichage en cours de jeu (pause, latence, cadences) ne fait plus
sauter d'image. Pages d'Apple, de docs.rs, de Cargo et de la bibliothèque standard lues le
2026-11-28 ; ce qu'elles ne disent pas est écrit « non vérifié ». Le statut, le bloc « Validation »
et les questions 10 à 12 du §13.4 ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Régler le lien d'affichage sans prêter la surface** (demande restante 1 de `presentation.md`, dépendance ferme de `presentation-L2`). `GpuSurface::display_link` entre au §4 et rend un `DisplayLinkControl` (`set_paused`, `set_latency`, `set_rate_range`), sur le fil principal (`gpu.not_main_thread` ailleurs : les fiches lues ne disent rien des fils, voie prudente). Le lien vit dans **une table du fil principal** de la frontière (`thread_local!`), avec son délégué ; le contrôle n'en tient que le rang et la génération : `Send` et `Sync` **sans marque posée par nous** (recherche écrite au §10 : marque sur le lien, `MainThreadBound` de `dispatch2`, contrôle réservé au fil principal, toutes écartées). La latence est 1 ou 2 images, imposée par l'API (`APPLE_LINK_LATENCY_FRAMES`), la plage contrôlée par voie prudente (`gpu.surface.link_out_of_bounds`). Le lien finit avec la surface, détruite sur le fil principal (`invalidate()`), et tout réglage ensuite est refusé par son nom (`gpu.surface.link_ended`) ; `recreate` et `resize_layer` ne le touchent pas ; une surface lâchée ailleurs lève un drapeau, et le premier appel de la frontière sur le fil principal finit son lien (limite dite). Coût : un message au lien par réglage, rien par image. La fiche dit que le lien livre par un **délégué** qu'il ne retient pas, pas par un bloc : P156 et le §3.20 le disent (sa déclaration : ligne 6) ; le puits est un canal borné de la bibliothèque standard, dont le délégué tient l'envoi et la surface la réception. Lot : seconde partie de `metal-pont-L1` (`surface.rs`) ; le type public à `gpu-L4`, branché par `metal-L1` ; ligne d'audit neuve P185 | §3.20 demande 2, §4, §9 (codes, constante), §10 (dépendances, le contrôle sans marque, recoupement, F21, P154 à P156, P185, comptes), §12, §13.3, §13.6, §14 |
| 2 | **Les essais de la surface tournent dans un binaire d'essai sans harnais** (décidé par l'agent qui conduit, ligne du plan) : `crates/t3dd_metal_bridge/tests/surface.rs`, `harness = false`, parce que les appels de la couche exigent le fil principal et que le harnais standard lance chaque essai sur un autre fil, même avec `--test-threads=1` (documentation de `nextest`, lue). Il dit le nom et le résultat de chaque essai, sort en échec au premier échec, accepte les arguments des étapes (`--ignored`) et d'un lancement à la main, refuse un argument inconnu, dit « skipped » sans carte ou sans session graphique, ne laisse aucune fenêtre ni aucun processus. `libtest-mimic` écarté. Lot : seconde partie de `metal-pont-L1`, un fichier de plus à sa liste fermée | §12, §13.3, §14 |
| 3 | **L'étape `bridge-alloc` ne nomme que les crates-frontière qui existent** (aujourd'hui `t3dd_metal_bridge` seule : `cargo` refuse un paquet absent) ; `vulkan-pont-L1` et `d3d12-pont-L1` y ajoutent chacun son `-p` dans le commit qui crée la crate. La demande à `workspace.md` est **tenue** par son amendement 18 : la ligne de `.github/workflows/ci.yml` et celle de `--help` sont à `levee-tooling`, ou à `metal-pont-L1`, dans le même commit que l'étape, s'il fusionne après lui | en-tête, §12, §13.6, §14 (règle de partage, ligne de `metal-pont-L1`) |
| 4 | **Ligne d'audit neuve P184** (proposée par l'auteur de `metal-pont-L1`) : l'événement qu'une attente **ou un signal** nomme vit jusqu'à la fin de l'attente. Sources relues : la fiche de `commandBufferWithUnretainedReferences` parle de ressources, celles d'`encodeWaitForEvent(_:value:)` et de `waitForEvent(_:value:)` (Metal 4) ne disent rien de la garde de l'événement, et un command buffer de Metal 4 ne retient pas non plus : non écrit, la ligne vaut sous Metal 3 **et** Metal 4. Elle tient pour tout événement qu'une attente peut nommer : seulement ceux des files de l'appareil (`NativeWait` ne porte qu'un rang de file ; aucun événement donné par l'appelant ; un compteur importé n'est jamais attendu par la carte, P145). Statut `possession` | §3.11, §10 (recoupement, P184, comptes), §13.3 |
| 5 | **La demande d'image adressée à la boucle est écrite** (`frame.md` amendement 13, point 91) : `ImageRequestHandle::request_all()`, au plus une fois par point de service qui a rendu une ressource prête, appelée par `gpu-L3` ; la poignée vient de `FrameConductor::image_requests`, à l'installation ; sans poignée, aucune image demandée, la ressource est nommable à l'image suivante quand elle vient. `gpu-L3` dépend en plus de `frame-demande-image` | §3.8, §4, §13.6, §14 (table des emplois de P1, `gpu-L3`) |
| 6 | **Le délégué du lien et ses marqueurs `unsafe`** (seconde passe, demandée par l'agent qui conduit). Recherche écrite au §10, datée : aucun rappel par bloc chez `CAMetalDisplayLink` ni chez la couche ; `CADisplayLink` demande la même classe et donne moins ; `CVDisplayLink` est déprécié dans macOS 15.0, le plancher ; aucune crate du `Cargo.lock` de la branche n'offre ce délégué de façon sûre ; se passer du lien perd l'heure visée donnée par le système et la plage de cadences, d'où plus de latence et moins de régularité : il reste le repli. **L'`unsafe` reste**, le plus petit : cinq marqueurs de `define_class!` (classe mère, son `init`, deux protocoles, la signature), une classe `MainThreadOnly` sans `Drop` ni méthode redéfinie, des ivars `Sync` seulement ; quatre lignes d'audit neuves, P186 à P189 (sa durée de vie face au lien reste P156) ; son corps ne fait qu'écrire dans le puits (réserve de libération, drapeau, `try_send`), sans allocation, sans verrou, sans accès à la table ; essai `display_link_delegate_allocates_nothing` | §3.20 demande 2, §10 (le délégué, recoupement, P156, P186 à P189, comptes), §12, §13.3, §14 |
| 7 | **La vue fille sous AppKit est tenue par la table du fil principal** (et, sous UIKit, la référence de la sous-couche à retirer), sans marque : créée, recadrée et retirée sur ce fil ; la surface n'en tient que le rang et la génération, et le drapeau « fini », désormais par entrée de surface. **La marque `Send` de la couche (P177) reste** : la surface garde la couche pour `nextDrawable` et la présentation depuis le fil de présentation (chemin sans lien), `objc2-quartz-core` 0.3.2 la marque ni `Send` ni `Sync`, et la forme « rang et génération » coûterait un aller-retour par le fil principal et une attente possible par image. Lâchée hors du fil principal, la surface laisse sa vue fille, et sa dernière image visible, jusqu'au premier appel de la frontière sur ce fil (limite dite) | §3.20 demandes 1 et 2, P170, P177, P185, §14 |
| 8 | **« Sans session graphique »** : aucune voie sans dépendance neuve ni `unsafe` de plus trouvée ; la seule piste lue (`SessionGetInfo`, bit `sessionHasGraphicAccess`, cadre Security, macOS) n'a pas de liaison dans le `Cargo.lock` de la branche : **non vérifié**, l'auteur s'arrête sur ce point | §12, §13.3 |
| 9 | **Ce qui bouge face au design validé**, en entier : (a) l'API publique de `t3dd_gpu` gagne `GpuSurface::display_link` (jusqu'ici à la seule frontière, F21), `DisplayLinkDesc`, `FrameRateRange` et `DisplayLinkControl` ; F21 gagne trois réglages ; toujours 32 fonctions ; (b) le lien d'affichage et la vue fille ne vivent plus dans la surface mais dans une table du fil principal de la frontière ; le lien livre par un délégué (le mot « bloc » de P156 est corrigé), déclaré par `define_class!` avec cinq marqueurs `unsafe` audités (P186 à P189) ; le puits est un canal borné de la bibliothèque standard ; la marque `Send` de la couche (P177) reste ; (c) sous Apple, la surface d'une fenêtre se détruit sur le fil principal (ce que la vue fille exigeait déjà) ; lâchée ailleurs, son lien et sa vue fille ne sont finis qu'au premier appel suivant de la frontière sur le fil principal, et sa dernière image reste visible d'ici là (limite neuve, dite) ; (d) codes neufs `gpu.surface.link_ended` et `gpu.surface.link_out_of_bounds` ; constante imposée neuve `APPLE_LINK_LATENCY_FRAMES` : la latence du lien n'admet que 1 ou 2 images ; aucun réglage neuf ; (e) P184 à P189 neuves ; P154, P155, P156, P170 et P177 précisées ; 189 préconditions, dont treize `unsafe` de structure : 32 tenues par le compilateur (13 type, 19 possession), 32 par la frontière, 102 par un contrôle, 0 en développement, 5 non tenues, 16 non vérifiées, 2 sans objet ; P155, P184 et P189 rejoignent P7 et P139 parmi les lignes tenues qui gardent une part non vérifiée ; (f) `metal-pont-L1` gagne un fichier (`tests/surface.rs`, et sa table `[[test]]` dans le `Cargo.toml` de la crate), le contrôle du lien, le délégué et ses cinq marqueurs `unsafe`, la table du fil principal qui tient aussi la vue fille, la constante, deux codes et sept essais ; (g) l'étape `bridge-alloc` ne nomme plus les trois crates-frontière, seulement celles qui existent ; `vulkan-pont-L1` et `d3d12-pont-L1` ajoutent chacun une ligne à `tools/check.sh` ; `metal-pont-L1` peut écrire la ligne de `ci.yml` s'il fusionne après `levee-tooling` ; (h) `gpu-L3` dépend en plus de `frame-demande-image` ; (i) `gpu-L4` gagne le type public du lien et son contrôle, `metal-L1` les branche ; (j) `objc2-quartz-core` prend deux options de plus (`CAMetalDisplayLink`, `CAFrameRateRange`), aucune dépendance neuve ; (k) les demandes de l'amendement 2 à `frame.md` et à `workspace.md` sont tenues ; à `presentation.md`, une ligne de plus au §13.6 (régler par le contrôle, détruire la surface sur le fil principal) ; (l) aucun chiffre mesuré, aucune question neuve ; le « sans session graphique » du binaire d'essai reste non vérifié | toutes les sections citées |

Essais ajoutés (§12) : `display_link_control_refuses_values_out_of_bounds`,
`display_link_control_ends_with_its_surface`, `display_link_control_survives_recreate`,
`surface_dropped_off_main_thread_is_swept`, `display_link_delegate_allocates_nothing` (dans le binaire d'essai de la surface, avec les
essais de surface déjà nommés et l'essai d'allocation d'`acquire`) ; essais de compilation
`display_link_control_is_send_and_sync`, `display_link_control_needs_the_main_thread`.

Codes ajoutés : `gpu.surface.link_ended`, `gpu.surface.link_out_of_bounds`. Constante ajoutée :
`APPLE_LINK_LATENCY_FRAMES`. Réglage ajouté : aucun. Questions ouvertes : 10, 11 et 12 du §13.4,
inchangées.

**Amendement 4 (2026-11-28)** : deux défauts que le troisième contrôle de `presentation.md` a
trouvés dans l'amendement 3 (ses écarts M1 et M2), précisions sans question (**DEC-233**), à
consigner dans `docs/plan/decisions.md` par l'agent qui conduit. Ce qu'il change pour le
mainteneur : sous macOS et iOS, chaque image donnée par l'écran réveille à l'heure le fil qui
présente, au lieu de le laisser dormir jusqu'à sa borne ; et le jeu ne peut plus s'arrêter sur une
assertion d'Apple en présentant à une heure une image du lien. Pages lues le 2026-11-28. Le statut,
le bloc « Validation », les questions 10 à 12 du §13.4, le §13.6 et la ligne 9 de l'amendement 3 ne
changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le lien réveille le fil de présentation** (M1). `display_link` reçoit un `DisplayLinkSink` (type à nous, concret, `Send + Sync`, défini au §4) qui ne porte que le fil à réveiller, `std::thread::Thread` ; le délégué, après chaque mise à jour, déposée ou refusée, l'`unpark` : un échange atomique, et un signal du sémaphore si le fil dort, sans allocation ni verrou (code source lu, pas un contrat) ; aucun code de l'appelant ne tourne sur le fil principal. Le fil de présentation lit la mise à jour la plus récente par `GpuSurface::link_update()`, qui garde l'image, tenue, pour `acquire`, et rend ses deux heures (`LinkUpdate` : échéance de rendu et heure d'affichage estimée, ramenées à l'horloge monotone). Entrelacement écrit : `try_send` puis `unpark` d'un côté, « `link_update`, autres sources, `park_timeout` » de l'autre ; aucun réveil perdu, par le jeton et la synchronisation de `park` et `unpark` (fiche `std::thread::park`, lue) ; l'appelant tient la règle « chaque `park` du fil relit le puits ». Comparé à un fil qui attendrait sur le canal : le verrou du canal pris à chaque image sur le fil principal, et une seule source attendue ; écarté. Non mesuré (`bench/pacing`). P156 et P189 précisées ; essais `display_link_wakes_the_present_thread` (un fait, pas un délai) et `display_link_delegate_allocates_nothing` (réveil compris). Lots : seconde partie de `metal-pont-L1` (le délégué, `link_update`), `gpu-L4` (les types publics), `metal-L1` | §3.20 demande 2, §4, §10 (recoupement, F21, le délégué, P156, P189), §12, §13.3, §14 |
| 2 | **Jamais une présentation à une heure tant qu'un lien sert la surface** (M2). Source : fiche `metalDisplayLink(_:needsUpdate:)`, https://developer.apple.com/documentation/quartzcore/cametaldisplaylinkdelegate/metaldisplaylink(_:needsupdate:), lue le 2026-11-28 : « employer, à la place de `present()`, des méthodes qui visent la présentation à une heure donnée provoque une assertion quand on les emploie avec un `CAMetalDisplayLink` ». Ce qu'elle ne dit pas (une image prise par `nextDrawable` sur une couche qui a un lien ; la durée minimale) est non vérifié : voie prudente, `present` (F21) refuse **toute** heure visée et toute durée minimale tant que la surface a un lien vivant, avant l'appel natif, par `gpu.surface.target_time_with_link` ; l'image est tenue. La surface le sait par un booléen à elle, sans que l'image ait à porter son origine. Coût : une comparaison par présentation. Essai `display_link_image_is_never_presented_at_a_time`. P158 précisée | §3.20 demande 2, §4, §9 (code), §10 (P158), §12, §13.3, §14 |
| 3 | **Ce qui bouge face au design validé**, en entier : (a) `display_link` prend un `DisplayLinkSink` défini (le fil à réveiller) ; `GpuSurface::link_update` et `LinkUpdate` entrent au §4 et à F21 ; toujours 32 fonctions ; (b) le délégué réveille le fil de présentation à chaque mise à jour : par image, sur le fil principal, un échange atomique et, si le fil dort, un signal du sémaphore ; (c) le fil de présentation, sous Apple, tient une règle de plus : chaque `park` de ce fil relit le puits ; (d) `present` refuse une heure visée ou une durée minimale tant qu'un lien sert la surface (code neuf `gpu.surface.target_time_with_link`) : sous Apple, avec le lien, aucune présentation à une heure ; (e) aucune ligne d'audit neuve : P156, P158 et P189 précisées ; toujours 189 préconditions, aux mêmes sortes ; (f) deux essais neufs à `metal-pont-L1` ; (g) aucun réglage, aucune dépendance, aucun `unsafe` neuf ; aucun chiffre mesuré ; aucune question neuve | toutes les sections citées |

Essais ajoutés (§12) : `display_link_wakes_the_present_thread`,
`display_link_image_is_never_presented_at_a_time`. Code ajouté : `gpu.surface.target_time_with_link`.
Réglage ajouté : aucun. Questions ouvertes : 10, 11 et 12 du §13.4, inchangées.

**Amendement 5 (2026-11-28)** : ce que la seconde partie de `metal-pont-L1` (premier temps et
surface), ses deux conformités courtes et le design `presentation.md` ont demandé ; précisions
sans question (**DEC-233**), à consigner dans `docs/plan/decisions.md` par l'agent qui conduit.
Ce qu'il change pour le mainteneur : sous Metal 3, une copie ne peut plus lire une image pas
encore effacée ; la fermeture du jeu ne détruit jamais la carte sous une fenêtre encore ouverte,
sans rien attendre ; et quelques dizaines d'`unsafe` de la couche Metal disparaissent derrière des
liaisons sûres. Pages d'Apple, sources des crates du cache et de la bibliothèque standard lues le
2026-11-28. Le statut, le bloc « Validation » et les questions 10 à 12 du §13.4 ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Ce qu'une coupure ordonne sous Metal** (majeur 1 et limite du point 6). Metal 3 : **une fence par file native**, possédée par l'appareil, mise à jour par **chaque passe en se fermant** ; une coupure la fait attendre à la passe suivante, du même lot ou du lot suivant de la file. Elle ordonne donc tout ce que le lot, et les lots d'avant de la file, ont encodé avant elle. Apple : une attente attend « toutes les mises à jour encodées pour la même fence », les passes d'autres command buffers d'une même file comprises, et sans fence deux passes s'exécutent en même temps (*Synchronizing passes with a fence*, lue). Cette lecture est **interprétée** (le mot « relevant » ; voie prudente écrite : chaque passe attend aussi la fence à son ouverture, au prix du parallélisme). Deux encodeurs qui mettent à jour la même fence : non vérifié, voie prudente écrite (une fence par worker). Les files repliées : **la couche** change l'attente disparue en une coupure au début du lot qui attendait (un message), aucun code appelant ne change. Metal 4 (**après son contrôle**, qui a vu que la barrière d'encodeur seule n'attend pas les passes d'avant) : une coupure dans une passe est **une barrière de file, puis une barrière d'encodeur**, la passe restant ouverte (deux messages, contre une fin, une création d'encodeur et une barrière de file), d'après la documentation des deux méthodes, lue et interprétée ; voie prudente si elle tombe : fermer la passe, puis la barrière de file. Metal 3, dans un encodeur de calcul : l'attente de la fence de la file, puis la barrière mémoire. Coût : un message par passe et un par coupure (Metal 3), deux par coupure dans une passe (Metal 4) ; plus de fence par lot. La fence d'un lot lâché en vol (majeur 2) disparaît avec elle. Essais sur les deux chemins | §3.9 (table, règles, files repliées), P139, §12, §13.3, §14 |
| 2 | **Ce que le code fait et que le design ne disait pas.** Le retour d'un tas lâché (P182) : un canal borné, une place par tas permis ; le créateur envoie par `try_send`, le point de service reçoit par `try_recv` ; `release_heap` n'envoie rien (majeur 4) ; un canal plein, impossible par la capacité, garde et compte le tas ; un point de service qui meurt rend tout à l'appareil, la réception, les tas encore dans le canal et ceux en cours de rendu, et le suivant finit leur rendu (majeur 3 ; une seule règle, au §3.10, à P182, à P183 et dans la liste de l'auteur). La table de liaison : 20 octets par case (§6). La réserve de libération : la règle du §3.11 tient telle quelle, une par appel de F16 `encode(block)`, rien par commande ; d'ici `encode(block)`, une seulement là où une commande crée un encodeur, et **c'est le code qui se corrige** (majeur 5). Majeur 2 : tenu par la ligne 1 (la fence est à l'appareil) ; majeurs 3 et 4 : la règle de P182 existait, la forme est écrite ici, le code se corrige ; majeur 5 : le design porte la règle, le code se corrige | §3.10, §6, P182 |
| 3 | **Les réservoirs de réserves et le point de service lâché** : une `ArrayQueue` de `crossbeam-queue` 0.3.14 (clé du workspace, MIT OR Apache-2.0, admise), `Sync` pour des éléments `Send` seuls, réservée à sa création **à la borne de croissance du réservoir** ; une prise ou un rendu : une comparaison-échange, une lecture et une écriture atomiques ; sous concurrence, une boucle qui cède le cœur (`yield_now`), sans verrou ni sommeil (source lu). Les voies sans dépendance de plus sont écartées (un seul receveur ; des éléments `Sync` exigés ; un verrou ou une `UnsafeCell` par case). La famille d'une réserve sous Metal est le rang de sa file native (P152). `reserve_frame_pools(&self, pools: &mut [FramePool]) -> Result<(), PoolExhausted>` : chaque case tient la réserve de son worker ; une réserve occupée est échangée, et part à la file de retour de l'appareil ; une prise qui échoue défait ses échanges, puis `gpu.pool_exhausted`. Un fil qui meurt lâche ses réserves en déroulant sa pile : elles reviennent à leur réservoir. `take_service_point() -> Option<ServicePoint>` (F11) ; ce qu'un point de service lâché rend revient par une `ArrayQueue` d'une place (P183) | §3.10, §6, §10 (dépendances, F11, F15, P152, P183), §12, §14 |
| 4 | **`upload_slice` et les régions** : un `UploadRing` de la frontière, un tampon marqué « anneau d'envoi », coupé en régions, une par image en vol ; `begin_region(&mut self, device: &BridgeDevice, region, after: Option<NativeWait>)` refuse, sans attendre, tant que la valeur `after` n'est pas atteinte (P32) ; une tranche se prend par un ajout atomique, comparée à la fin de la région (`gpu.upload_full`) ; elle est de `MaybeUninit<u8>`, parce qu'un tampon placé dans un tas n'est pas remis à zéro et que la fiche de `contents()` ne dit rien du contenu de départ (lue). **L'`unsafe` reste**, un seul, `slice::from_raw_parts_mut` (P190, ligne neuve). Recherche : l'accès qui copie garde un `unsafe` (`copy_nonoverlapping` vers le même pointeur) et coûte une copie de plus de chaque octet envoyé, contre DEC-080 ; aucune crate du `Cargo.lock` ne donne une tranche sûre de la mémoire d'un tampon ; `objc2-metal` ne donne que le pointeur (`contents()`). Le pointeur est lu une fois par `contents()` et gardé dans un `AtomicPtr<u8>` (aucune marque) ; `begin_region` prend l'appareil pour lire la valeur atteinte. Coût : une lecture atomique, un ajout atomique et une comparaison par tranche ; aucun message, aucune copie | §3.8, §10 (F12, P190), §12, §14 |
| 5 | **Plusieurs anneaux de lecture** : un anneau est **un objet de la table**, créé hors image par `create_readback_ring(slots, slot_bytes) -> ReadRingId` (F13), compté dans `gpu.objects.max_buffers` (un anneau est un tampon) ; son rang tient dans le lien d'une case ; l'anneau de l'ouverture est le premier ; `release_readback_ring` ne le rend que quand aucune case n'est `Writing`, `Written` ni `Borrowed` (sinon `gpu.readback_in_use`), et son rendu suit l'époque : un lien ne nomme jamais un anneau rendu ; aucun réglage neuf (`gpu.readback.slots` reste le défaut d'un anneau) | §3.13, §6, F13, §12 |
| 6 | **L'arrêt ordinaire de l'appareil sous une surface vivante** (`presentation.md`) : F3 n'attend pas la surface ; le cœur natif de l'appareil est possédé ensemble par l'appareil et ses surfaces vivantes, et la dernière le rend sans rien attendre ; la proposition d'étendre l'attente de F3 est écartée (elle retiendrait chaque fermeture). **Après F3**, la fin d'une surface retire et rend directement, sans attente, ce que la file de retrait aurait rendu, si l'attente de F3 a été atteinte ; sinon, ou après une perte, tout est gardé. Sous Vulkan, le cœur comprend l'instance et le chargeur. Coût : deux opérations atomiques par surface ; après une perte, inchangé. Ligne neuve P194 ; essai `surface_outlives_its_device_without_waiting` (une surface qui a présenté sous Metal 4). Lots, chacun le porte dans sa ligne du §14 : `metal-pont-L1`, `vulkan-pont-L1`, `d3d12-pont-L1`, `gpu-L4`. Phrases à accorder dans `presentation.md` (non touché ici), portées par l'agent qui conduit : là où sa chaîne « part à la file de retrait », « ; si l'appareil est déjà fermé, la fin de la surface la rend directement quand l'attente de F3 a été atteinte, et la garde jusqu'à la fin du processus sinon (`gpu.md` P194) » ; là où il demande que l'attente de F3 couvre les surfaces, qu'elle ne les couvre pas (P194) | §3.10, P180, P194, §12, §14 |
| 7 | **P158, l'heure passée** : `CACurrentMediaTime()` est une fonction sûre d'`objc2-quartz-core` 0.3.2 (option `CABase`, lue) ; la frontière lit l'heure une fois par présentation à une heure, dans la même horloge que Metal, et présente tout de suite une heure passée, en la comptant ; rien sans heure visée. Essai `past_target_time_presents_at_once_and_is_counted` | P158, §10 (options), §12 |
| 8 | **F21 sous Metal** : `acquire` ne prend pas de délai (Metal n'en laisse donner aucun) ; `create_surface` pose `setAllowsNextDrawableTimeout(true)` (sûr) : « s'il vaut vrai, `nextDrawable()` rend nul s'il ne peut pas donner d'image en une seconde ; s'il vaut faux, elle attend sans fin » (fiche lue) ; la frontière mesure l'attente (deux lectures de `CACurrentMediaTime`) et compte une acquisition expirée ; le délai ignoré est dit par `gpu.surface.list` (« borne : celle de la couche ») ; avec un lien, `acquire` n'attend jamais. Le délai de `t3dd_gpu` reste celui des autres chemins (Vulkan : délai de l'acquisition ; DXGI : attente de l'objet de latence) et, sous Metal, il est ignoré et dit (DEC-148). `recreate` relit la taille que `resize_layer` a posée (la recréation en deux temps) ; `present` se fait sur un lot (`NativeBatch::present`), présenté à la soumission | §4, F21 |
| 9 | **Les messages aux vues par une liaison sûre** (DEC-083) : `objc2-app-kit` 0.3.2 (dans le cache, Zlib OR Apache-2.0 OR MIT), options au plus juste ; tous les messages de P170 sous AppKit et les constantes typées passent en Rust sûr (source généré lu) ; `superview` passe aussi en Rust sûr, par une référence faible à la vue reçue (`objc2::rc::Weak`, après son contrôle) ; restent `unsafe` `nextResponder` (le binaire d'essai) et la conversion de P169. Compte attendu : environ onze `unsafe` de moins dans la crate (le lot donne le compte exact), neuf de moins dans le binaire d'essai. Sous iOS, `objc2-ui-kit` 0.3.2 n'est pas dans le cache : **rien ne se télécharge sans l'accord du mainteneur** ; d'ici là, le chemin UIKit garde ses messages directs | §10 (dépendances, P169, P170) |
| 10 | **La fin d'une surface lâchée hors du fil principal** : le délégué qui voit le drapeau met son lien en pause (sûr) ; `Drop` demande le balayage à la file principale par `DispatchQueue::main().exec_async` de `dispatch2` 0.3.1, sûr et sans attente (source lu), devenu dépendance directe ; ce qui reste en vie jusqu'au tour suivant de la file principale : la vue fille, sa dernière image visible, et le lien en pause. Essai `surface_dropped_off_main_thread_ends_without_a_later_call` | §3.20, §10 (dépendances, P185, P189) |
| 11 | **Ce que le §4, le §9 et le §10 ne disaient pas** : une image d'une autre surface ou d'une chaîne recréée est refusée par **`gpu.stale_handle`** (une génération qui ne correspond pas), et une image dont la **taille ou le format** ne correspondent plus garde `gpu.surface.image_stale` (code neuf, ligne 15) ; les options de liaison prises sont nommées (§10) ; l'ensemble de résidence de la couche sous Metal 4 est posé sur les files à `create_surface` et en sort par la file de retrait (P180) ; `display_link` et la fin d'une surface ouvrent leur réserve de libération (P181) ; `LinkUpdate` de la frontière donne des secondes de Core Animation, que `metal-L1` convertit à l'horloge monotone (§4) ; la lecture de `NSRunLoopCommonModes` est rangée sous P155 (un `static` extérieur, aucune voie sans `unsafe`) ; les formats de la couche sont lus (P111 : neuf formats, dont `bgr10a2Unorm` et `rgb10a2Unorm`, 10 bits, pour le lot qui ajoutera HDR10) ; la cadence préférée absente donnée comme 0, et AppKit chargé après l'ouverture de l'appareil : non vérifiés (§13.3) | §4, §9, §10, §13.3 |
| 12 | **« Sans session graphique »** : les essais de la surface ne demandent pas de session (aucune vue dans une fenêtre, constaté) ; seuls les essais du lien disent « skipped » quand `NSScreen::screens` (sûr, `objc2-app-kit`, dépendance d'essai) ne voit aucun écran ; sur une machine sans session : non vérifié. Le chemin UIKit est écrit et jamais compilé : non vérifié, compilé avant la fusion si le mainteneur accorde la cible, sinon au premier lot pour lequel le mainteneur accorde la cible | §12, §13.3 |
| 13 | **`presented_times`, après son second contrôle : la voie sûre** (DEC-083, DEC-086 ; tranché par l'agent qui conduit). `presentedTime()`, sûre, est l'heure même qu'un bloc lirait : une image présentée reste à son lot jusqu'à sa valeur, puis revient à sa surface par une file sans verrou de `maximumDrawableCount` places ; le fil de présentation la garde jusqu'à ce que `presentedTime()` ne soit plus nulle, ou qu'une image plus tardive en ait une (elle est alors dite sautée, `Replaced`) ; il les lit à chaque `acquire` (avant `nextDrawable`), `link_update` et `present`, un message par image gardée, et lâche d'abord celles qui ont leur heure ; **la garde est bornée à `maximumDrawableCount`**, la plus ancienne lâchée sans heure, dite `Estimated` et comptée ; `presented_times()` ne lit rien de natif (`&self`) ; Apple : les images « can be safely held for post-presentation property queries » (*Metal Best Practices Guide*, lu) ; réglage `gpu.metal.presented_times` (`keep`, `estimate`) pour la mesure, demandée à `presentation.md` (§13.6) ; l'historique de la surface a `gpu.timing.history_images` places, passées par `t3dd_gpu` dans la description de la surface (la frontière ne lit aucun réglage), la plus ancienne remplacée et comptée quand il est plein ; secondes de Core Animation, converties par `metal-L1`. **Ce qu'on y perd** : la garde des images jusqu'à leur heure, un message par image gardée et par lecture, une image sautée sue une image plus tard. P192, P193 et P195 sont retirées (numérotation gardée), avec la ligne de la table des marques. **Le bloc d'`addPresentedHandler:` ne revient que si `bench/pacing` montre que la garde coûte une image à la couche** (au plus grand nombre d'images de la couche : acquisitions qui attendent ou expirent, garde contre sans garde), par un amendement, la mesure à l'appui | §4, §9 (`gpu.timing.history_images`, `gpu.metal.presented_times`), §12, §13.6, §14, §10 (marques, recoupement, F21, P149, P192, P193, P195, comptes) |
| 14 | **L'espace de couleur de la couche** : retenu, parce que sans lui la couche ne gère aucune couleur (une image sRGB trop saturée sur un écran P3), et que PQ et HLG ne s'expriment pas (DEC-069) ; sous macOS, sRGB, Display P3 et sRGB étendu par `NSColorSpace` d'`objc2-app-kit`, sans `unsafe` (après son contrôle) ; sRGB linéaire étendu, PQ et HLG, et sous iOS les six, par `objc2-core-graphics` 0.3.2 (`CGColorSpace::with_name`, sûr) et la lecture `unsafe` de leur nom (P191, rangée sous `configure`) : trois lectures sous macOS, six sous iOS (sRGB étendu compris) ; d'ici son écriture, les métadonnées HDR10 et HLG sont refusées (`gpu.path_blocked`, P112) | §10 (dépendances, P112, P191) |
| 15 | **Ce que le code de la surface fait et que le design ne disait pas** ; **après son contrôle, les retouches de l'auteur sont admises** (`bf8c9189`, `5024772f`) : une image dont la taille ou le format ne correspondent plus est lâchée, jamais tenue ni copiée, par `gpu.surface.image_stale`, `present` comparant taille et format (un message de plus, P84 passe au contrôle), `recreate` et `configure` vidant le puits (P84, P150) ; le lien et la présentation à une heure s'excluent par deux mots atomiques, `display_link` refusé par `gpu.surface.target_time_with_link` tant qu'une présentation à une heure attend (P158, §4, §9) ; les essais de présentation tournent sur les deux chemins, `acquire_allocates_nothing` remplace `present_without_link_allocates_nothing`, et le délégué compte ses appels hors du fil principal (`SurfaceCounters::delegate_off_main`, nul) ; `tests/common.rs` est accordé à la liste des fichiers (§14) ; aucune n'est refusée ; la résidence des images de la couche (ligne 11) ; l'option `CAEDRMetadata` (ligne 11) ; `NSRunLoopCommonModes` sous P155 (ligne 11) ; les `unsafe` du binaire d'essai sont couverts par l'audit sous les lignes des mêmes appels (P169, P170), aux mêmes conditions, et passent presque tous en Rust sûr par la ligne 9 ; le chemin iOS non compilé (ligne 12) | §4, §9, §10 (P84, P150, P158), §12, §14 |
| 16 | **Ce qui bouge face au design validé**, en entier : (a) sous Metal 3, une fence par file mise à jour par chaque passe (un message par passe), plus de fence par lot ; sous Metal 4, une coupure dans une passe pose une barrière de file puis une barrière d'encodeur, et la garde ouverte ; une attente entre files repliées devient une coupure que la couche pose elle-même ; (b) dépendances neuves de `t3dd_metal_bridge` : `crossbeam-queue` 0.3.14, `objc2-app-kit` 0.3.2, `objc2-core-graphics` 0.3.2, `dispatch2` 0.3.1 (toutes dans le cache, licences de la liste blanche ; rien téléchargé) ; options nommées ; (c) les signatures de F12 (`begin_region`, tranche de `MaybeUninit<u8>`), F13 (`create_readback_ring`, `release_readback_ring`), F15 (`reserve_frame_pools` sur un tableau de l'appelant), F11 (`take_service_point`), F21 (`create_surface(target, desc)`, `present(batch, …)`, `acquire` et `recreate` sous Metal) ; toujours 32 fonctions ; (d) F3 n'attend aucune surface, le cœur de l'appareil vit jusqu'à la dernière ; (e) `acquire` sous Metal ignore le délai de `t3dd_gpu`, borné à une seconde par la couche ; (f) une présentation à une heure passée part tout de suite et se compte ; (g) une surface lâchée hors du fil principal finit au tour suivant de la file principale, sans attendre un appel ; (g bis) `gpu.timing.history_images` dit aussi la taille de l'historique des heures de chaque surface, prise à `create_surface` ; `gpu.pools.max_growth_factor` prend effet au rechargement du module ; `SurfaceCounters` gagne des champs (acquisitions expirées, heures passées, images du lien refusées, images tenues remplacées, images sautées, heures remplacées dans l'historique plein, `delegate_off_main`) et `gpu.surface.list` les montre, avec la borne d'acquisition ; (h) les couleurs de la couche portées par un espace ; HDR10 et HLG refusés d'ici là ; une image de taille ou de format périmés est lâchée, et `display_link` est refusé tant qu'une présentation à une heure attend ; (i) lignes neuves P190, P191 et P194, et P192, P193, P195 écrites puis retirées (la voie sûre des heures), et une valeur neuve de la colonne « Statut », `retirée` ; précisées : P84 (qui passe au contrôle), P111, P112, P139, P149, P150, P152, P155, P158, P169, P170, P180, P181, P182, P183, P185, P189 ; 195 lignes, dont 192 préconditions et 3 retirées, et treize `unsafe` de structure : 33 tenues par le compilateur (13 type, 20 possession), 32 par la frontière, 104 par un contrôle, 0 en développement, 5 non tenues, 16 non vérifiées, 2 sans objet ; huit lignes tenues gardent une part non vérifiée ; (j) un code de refus neuf, `gpu.surface.image_stale` (taille ou format périmés), un réglage neuf, `gpu.metal.presented_times` ; `unsafe` attendus dans la crate : 49 aujourd'hui, moins environ 11 (ligne 9), plus 1 (P190), plus 3 sous macOS ou 6 sous iOS (P191), soit environ 42 sous macOS (les trois du bloc des heures ne sont pas écrits), le lot donnant le compte exact ; dans le binaire d'essai : 12 moins 9, soit 3 ; (k) `metal-pont-L1` gagne ce que les lignes 1 à 15 lui donnent, et ses essais (§12) ; (l) aucun chiffre mesuré, aucune question neuve | toutes les sections citées |
| 17 | (précision de texte, 2026-11-28, demandée par la cinquième conformité de `presentation.md` ; DEC-233) **Le banc nommé** : là où ce design écrivait « `bench/pacing` (B2) », il nomme `bench/pacing`, le banc du critère C-6 de `presentation.md` (où son B4 est fondu) ; le B2 de `presentation.md` est un autre banc. Rien d'autre ne change | §3.20, §13.6 |
| 18 | (précisions, 2026-11-28, après l'écriture de la moitié du lot `metal-pont-L1` ; DEC-233) **(a) Qui pose la coupure d'une attente entre files repliées** (ligne 1 ; §3.9) : les attentes d'un lot n'arrivent à la frontière qu'à `submit`, quand ses passes sont déjà encodées ; c'est donc **la couche du dessus** (`t3dd_gpu_metal`, lot `metal-L1`), qui connaît les attentes d'un lot avant de l'encoder, qui pose la coupure par `NativeBatch::cut` avant sa première passe ; **la frontière laisse tomber, à `submit`, une attente vers la file native où le lot est soumis seulement si ce lot a commencé par une coupure** (un booléen du lot, posé par `cut` avant la première passe) : l'ordre ne dépend jamais d'un oubli de la couche ; sinon elle garde l'attente de l'événement de la file, juste et plus lente, et la compte. Essai `folded_queue_wait_becomes_a_cut`, dans la frontière : un lot qui commence par une coupure et attend sa propre file n'attend aucun événement et lit ce que le lot d'avant a écrit ; le même lot sans coupure garde son attente. **(b) L'espace de couleur de la couche** (ligne 14) a un nom : `LayerDesc::color_space: LayerColorSpace`, six valeurs (sRGB, Display P3, sRGB étendu, sRGB linéaire étendu, PQ et HLG de la recommandation BT.2100) ; `configure` le pose sur la couche par la voie de la ligne 14 ; des métadonnées HDR10 ou HLG données sans l'espace qui leur correspond sont refusées (`gpu.path_blocked`, P112). **(c) Le `Cargo.lock`** note une troisième crate, `objc2-io-surface` 0.3.2 : une dépendance facultative d'`objc2-core-graphics` que le verrou écrit sans qu'elle soit compilée (`cargo tree` ne la montre pas) ; déjà dans le cache, rien téléchargé, licence de la liste blanche (`cargo deny` passe) ; la ligne 16 (b) disait deux crates. **(d) Sous Metal 4, la barrière d'encodeur d'une coupure dans une passe de copie ne nomme que les étages de copie** : la validation de Metal refuse tout autre étage sur un encodeur de copie. Lots : `metal-pont-L1`, `metal-L1` | §3.9, §3.20, §4, §10 |

Essais ajoutés (§12) : `cut_orders_every_pass_before_it`, `cut_at_batch_start_orders_the_previous_batch`,
`copy_cut_keeps_the_pass_open`, `released_heap_never_fills_the_way_back`,
`service_point_dropped_keeps_its_heaps`, `pools_are_reserved_without_allocation`,
`pool_of_a_dead_thread_returns_to_its_reservoir`, `upload_slices_never_overlap`,
`upload_region_opens_only_after_its_value`, `readback_ring_is_created_and_released_after_its_cases`,
`past_target_time_presents_at_once_and_is_counted`, `surface_outlives_its_device_without_waiting`,
`surface_dropped_off_main_thread_ends_without_a_later_call`, `image_of_a_resized_layer_is_presented`, `image_of_a_reformatted_layer_is_presented`, `no_link_while_a_presentation_at_a_time_waits`, `acquire_allocates_nothing` ; retiré : `present_without_link_allocates_nothing`. Code ajouté : `gpu.surface.image_stale`. Réglage ajouté : aucun. Questions
ouvertes : 10, 11 et 12 du §13.4, inchangées.

**Amendement 6 (2026-11-29)** : le défaut sur lequel la seconde moitié de `metal-pont-L1` s'est
arrêtée, et les écarts que son auteur a dits ; précisions sans question (**DEC-233**), à consigner
dans `docs/plan/decisions.md` par l'agent qui conduit. Ce qu'il change pour le mainteneur : sur les
systèmes d'Apple sans Metal 4, la couche ne rend plus un objet que Metal tient encore pour employé
(la validation de Metal arrêtait ses essais 11 fois sur 80) ; cela coûte à Metal une retenue par
objet nommé directement, rien sous Metal 4 ; aucun `unsafe`, aucun réglage, aucune dépendance de
plus. Pages d'Apple et source d'`objc2-metal` 0.3.2 (cache de la machine) lues le 2026-11-29. Le
statut, le bloc « Validation » et les questions 10 à 12 du §13.4 ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Sous Metal 3, des command buffers à références retenues.** Le défaut : la frontière rend un objet (tampon, texture ; la fence de la file à F3) dès que l'événement de la file a atteint sa valeur ; or le signal de Metal 3 est une commande du command buffer, mise à jour « après que la carte a fini les commandes d'avant » (fiche `encodeSignalEvent(_:value:)`), et l'état `completed` vient ensuite (fiche `status`) ; un command buffer sans références retenues exige que l'application garde « toutes les ressources qu'il emploie jusqu'à ce qu'il ait fini sur la carte », et « relâcher une ressource avant que ses commandes soient finies peut provoquer une erreur ou un comportement erratique » (fiches `makeCommandBufferWithUnretainedReferences()` et `retainedReferences`). Du code sûr atteignait donc un appel que Metal dit invalide (validation : 11 fois sur 80 sous Metal 3 ; 0 sur 60 avec des command buffers à références retenues, essai de l'auteur retiré depuis). **La règle** : les trois créations de command buffer de Metal 3 de la frontière (lot, command buffer d'attente, pièces d'un lot) passent par `commandBuffer()` (sûre) ; Metal tient lui-même jusqu'à `completed` ce qu'il nomme (« les objets dont il a besoin pour s'exécuter », en-tête) ; le protocole des époques ne change pas et reste la preuve pour ce que Metal ne voit pas (lu pour le signal, interprété pour l'objet invisible, §13.3). **Ce que paie chaque voie, par image** : la voie retenue, une retenue et un relâchement atomiques par objet nommé directement par une commande (attaches, copies, tampons et textures posés, la fence de la file à chaque passe, l'événement signalé, l'image présentée), payés par Metal, plus ce qu'il fait en interne (non publié) ; rien par objet atteint par la table ; rien sous Metal 4 ; un objet rendu vit au plus jusqu'à `completed`. La voie du suivi (garder les références non retenues, lire `status()`, sûre, de chaque command buffer validé, et ne rendre une époque qu'une fois ses command buffers finis) : par command buffer validé, une retenue, une poussée sans verrou, une lecture `status()` (un message) et un relâchement, plus une file bornée par file native et un point de service qui la lit même au repos ; au retrait, l'attente de chaque époque sur ses command buffers ; et une **marque `Send` neuve** (le command buffer serait tenu à la fois par ses pièces et par la file de suivi, hors de P173). Les deux coûts sont de quelques opérations atomiques par image, aucun n'est mesuré : la voie du suivi demande un `unsafe` pour un gain non montré, refusé (DEC-083, DEC-086). Écartées aussi : le rappel de fin (`addCompletedHandler`, `unsafe` dans `objc2-metal` 0.3.2, un bloc alloué par command buffer) ; un rendu retardé d'une époque de plus (aucune fiche ne lie le signal d'un command buffer suivant à la fin du précédent) ; P27 « non tenue sous Metal 3 » (un appel invalide atteint par du code sûr). Le suivi ne revient que par `bench/gpu-soumission` (retenues contre sans, ligne neuve du §12), au-delà du bruit, par un amendement, la mesure à l'appui | §2 (Q-12), §3.11, §3.12, §10 (P4, P27, P184), §11, §12, §13.3, §14 |
| 2 | **Metal 4** : le même écart n'y a pas de prise. Un command buffer de Metal 4 n'a pas d'état de fin à lui (ni `status`, ni retenue : *Understanding the Metal 4 core API*, lu) ; le signal est posé par la file après la validation, « une fois fini tout le travail de la carte d'avant ce point » (fiche `signalEvent(_:value:)` de `MTL4CommandQueue`, lue) ; un allocateur se remet à zéro « quand la carte a fini le travail de l'image » (même page) ; c'est donc le signal que la règle du §3.12 lit. Ce qui manque : aucune fiche ne dit en toutes lettres qu'une ressource peut être rendue à ce signal, et le rappel de `MTL4CommitOptions` ne dit pas quand il part (interprété, §13.3) ; la validation n'a rien relevé sur ce chemin (0 fois sur 52) ; les essais sous la validation de la ligne 1 tournent aussi sur le chemin Metal 4 | §3.11, §3.12, §13.3 |
| 3 | **`unsafe`** : aucun neuf ; la voie retenue n'en demande pas (`commandBuffer()`, `retainedReferences()` et `status()` sont sûres dans `objc2-metal` 0.3.2, source lu). La recherche d'une voie qui garde les références non retenues sans `unsafe` est à la ligne 1 et au §3.12 : la lecture de l'état est sûre, son transport jusqu'au point de service ne l'est pas | §3.12 |
| 4 | **Les écarts dits par l'auteur, tous admis**. (a) `NativeBatch::present(&mut self, device: &BridgeDevice, surface: &mut BridgeSurface, output: NativeSlot, image: SurfaceImage, at: Option<f64>) -> Result<(), BridgeError>` : la surface en modification, parce que `present` lit les images gardées (P149) ; le fil de présentation la tient seul, rien n'y perd. (b) `upload_slice(&self, region: usize, bytes: usize) -> Result<UploadSlice<'_>, UploadFull>`, par une comparaison-échange qui n'avance la position que si la tranche tient : un ajout atomique refusé avancerait quand même, et des refus répétés de tailles données par l'appelant pourraient la faire boucler jusqu'à recouvrir une tranche vivante ; la preuve de P190 reste exacte, sans borne sur le nombre de fils ; `UploadSlice<'r>` porte `bytes(&mut self) -> &mut [MaybeUninit<u8>]` et `offset(&self) -> u64` (une fonction qui rend `&mut` depuis `&self` est refusée par clippy) ; tranches alignées sur `APPLE_BUFFER_COPY_ALIGNMENT`. La forme « lecture, puis ajout » ne revient que si `bench/gpu-enregistrement` la montre plus rapide, avec sa preuve. (c) `begin_region(&mut self, device: &BridgeDevice, region: usize, after: Option<NativeWait>) -> Result<RegionOutcome, BridgeError>`, `RegionOutcome::{Opened, NotYet}` : une valeur pas encore atteinte n'est pas une faute, comme `NotYet` de `release` et de `try_take` ; les fautes restent des refus (`gpu.wrong_device`, `gpu.out_of_bounds`, `gpu.wait_not_submitted`). (d) `gpu.pools.spare` et `gpu.pools.background` valent **par famille de files** (`PoolSizes { spare, background, max_growth_factor }`, passé par `OpenOptions::pools`) : une réserve ne sert que sa famille (P152). (e) `presented_times(&self) -> [&[PresentedTime]; HISTORY_PARTS]` dans la frontière, l'historique circulaire en deux morceaux, le plus ancien d'abord, sans copie (`HISTORY_PARTS = 2`, de structure) ; le §4 de `t3dd_gpu` garde `&[PresentedTime]`, que `metal-L1` tient d'un seul morceau (chaque heure écrite deux fois dans un tableau du double de l'historique) en ne convertissant que les heures neuves. L'auteur ne refait rien | §3.8, §4, §9, §10 (F12, F21) |
| 5 | **Les trois essais que l'auteur a dits impossibles** : (a) le refus de Metal à la création d'un encodeur, par un point d'injection réservé aux essais, privé, sans `unsafe`, devant la seule fonction qui change un nul en `NativeRefused` (`encoder_refusal_leaves_the_batch_unchanged`) ; le nul de Metal lui-même : lecture seulement ; (b) l'acquisition expirée : la décision séparée de l'appel natif, essayée par valeurs (`expired_acquisition_is_counted`) ; l'expiration réelle, non gardée par un essai, gardée par la fiche, `examples/p2-fenetre` et `bench/pacing` ; (c) la pause du lien par le délégué : son corps séparé et appelé par l'essai sur le fil principal (`dropped_surface_pauses_its_link_in_the_delegate`) ; l'ordre réel entre le système et le tour de la file principale, non gardé par un essai, gardé par la lecture et `examples/p2-fenetre` | §12 |
| 6 | **Ce que l'auteur de `metal-pont-L1` change**, sur sa branche : (a) les trois `commandBufferWithUnretainedReferences()` de `encode.rs` deviennent `commandBuffer()`, et les commentaires qui disent « sans références » (le §3.11, P184 dans `commit_waits`) suivent ; (b) `metal3_command_buffers_retain_what_they_name`, qui échoue aujourd'hui sans validation ; (c) `metal3_release_at_value_passes_validation`, qui passe sans validation et **tombe aujourd'hui sous `MTL_DEBUG_LAYER=1`**, et passe après ; (d) les deux binaires d'essai lancés sous la validation, zéro alerte, la commande et le compte écrits au rapport ; (e) les trois essais de la ligne 5 ; (f) aucun `unsafe`, aucune marque, aucune dépendance de plus, le compte inchangé ; `bridge-alloc` passe comme avant (une retenue de Metal n'alloue rien que l'allocateur du moteur voie) | §12, §14 |
| 7 | **Ce qui bouge face au design validé**, en entier : (a) sous Metal 3, les command buffers de la frontière tiennent ce qu'ils nomment directement jusqu'à leur fin, au prix d'une retenue par objet payée par Metal ; la question Q-12 de `rhi.md` est tranchée autrement pour Metal 3 ; (b) les signatures de F12 (`RegionOutcome`, `UploadSlice`) et de F21 (`present` sur une surface en modification, `presented_times` en deux morceaux dans la frontière), la comparaison-échange de `upload_slice` ; (c) `gpu.pools.spare` et `gpu.pools.background` valent par famille ; (d) P4, P27 et P184 précisées, aucune ligne neuve ; toujours 195 lignes, aux mêmes sortes, et 32 fonctions ; (e) cinq essais neufs, et le lancement sous la validation de Metal au contrôle d'avant fusion de la frontière Metal ; une ligne de plus à `bench/gpu-soumission` ; (f) aucun réglage, aucun code de refus, aucune dépendance, aucun `unsafe` neuf ; aucun chiffre mesuré ; aucune question neuve | toutes les sections citées |

Essais ajoutés (§12) : `metal3_command_buffers_retain_what_they_name`,
`metal3_release_at_value_passes_validation`, `encoder_refusal_leaves_the_batch_unchanged`,
`expired_acquisition_is_counted`, `dropped_surface_pauses_its_link_in_the_delegate`. Code ajouté :
aucun. Réglage ajouté : aucun. Questions ouvertes : 10, 11 et 12 du §13.4, inchangées.

**Amendement 7 (2026-11-29)** : les trois réponses du mainteneur aux questions 10, 11 et 12 du §13.4
(questionnaire du 2026-11-29, **DEC-252**), la liaison d'OpenXR dans les crates-frontière de Vulkan
et de Direct3D 12 (sa réponse 8 au design `presentation.md`, **DEC-251**, qui tranche la demande 10
que l'amendement 1, ligne 19, lui avait rendue), le chemin d'iOS de la couche Metal par la liaison
sûre d'UIKit (téléchargement d'`objc2-ui-kit` 0.3.2 et cible iOS de Rust accordés par le mainteneur
le 2026-11-29), et ce que la quatrième conformité courte de `metal-pont-L1` demande au design
(précisions sans question, **DEC-233**, à consigner dans `docs/plan/decisions.md` par l'agent qui
conduit). Ce qu'il change pour le mainteneur : la couche graphique s'ouvre aussi sur Apple TV et
sur le casque d'Apple, conçue sans être mesurée faute d'appareil ; un jeu qui prend le module du
casque sous Windows ou Linux a une voie écrite pour sa session, bloquée tant que ses règles ne sont
pas lues, et un jeu qui ne le prend pas ne compile rien d'OpenXR ; sous iPhone, iPad, Apple TV et
casque, un `unsafe` de moins dans la couche. Pages d'Apple, de la spécification OpenXR 1.1, de
docs.rs et de crates.io lues le 2026-11-29 ; rien téléchargé ni installé. Le statut et le bloc
« Validation » ne changent pas ; au §13.4, les trois réponses datées sont écrites, l'en-tête dit
les questions 10, 11 et 12 tranchées, et chacune garde son « Avant la réponse » ; leurs titres
sont accordés par les retouches (ligne 10).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Question 10 (a) : tvOS 18 et visionOS 2 au plancher, sous la famille Apple7.** Fiches `MTLResidencySet` (tvOS 18.0, visionOS 2.0), `CAMetalLayer` et `CAMetalDisplayLink`, lues : tout ce que le plancher suppose y existe. La colonne de Metal de la table des chemins devient « macOS, iOS, iPadOS, tvOS et visionOS », leur part conçue sans être mesurée ; la sorte UIKit est acceptée sous tvOS et visionOS, avec la même attache en sous-couche (P169, P170) ; `APPLE_SYSTEM_FLOOR` a quatre entrées (macOS 15, iOS et iPadOS 18, tvOS 18, visionOS 2) ; `APPLE_BUFFER_COPY_ALIGNMENT` ne change pas (déjà la plus stricte) ; **le code `gpu.system_floor_undecided` est retiré** : un système sous sa version est refusé par `gpu.adapter_below_floor { missing: "system.version" }` ; les passages « non décidé » sont repris ; l'essai `undecided_apple_system_is_refused_by_name` devient `apple_system_below_its_floor_is_refused_by_name`. Le chemin de tvOS et de visionOS est le code d'iOS, **ni compilé ni mesuré** (ligne 10 : ces cibles sont au niveau 2 de Rust, et non au niveau 3 comme cette ligne le disait ; deux `rust-std` à télécharger, écart déclaré au §13.1) ; la numérotation que visionOS rend, et quels appareils portent Apple7, non vérifiées | §3.3, §3.5, §3.6, §3.20, §9, §12, §13.1, §13.3, §13.4, §14, F2, P2, P169, P170 |
| 2 | **Question 11 (a)** : la limite d'une vue de fenêtre macOS qui héberge déjà une couche est acceptée, telle que le §3.20 et le §13.2 la disent ; rien d'autre ne change | §13.4 |
| 3 | **Question 12 (a)** : le délai d'une image pour une grande ressource créée à part sous Metal est gardé, tel que le §3.8 le dit (`buffer_state`, `texture_state`) ; rien d'autre ne change | §13.4 |
| 4 | **La session d'un casque (OpenXR), dans les frontières de Vulkan et de Direct3D 12** (DEC-251). Option Cargo `xr` des deux crates-frontière et de leurs réalisations, que seule `t3dd_xr` active (non choisi, le module ne compile rien d'OpenXR, DEC-101) ; dépendance `openxr` 0.22.0 sans défaut (MIT OR Apache-2.0 ; `openxr-sys` 0.14.0, `libc`). Fonction neuve **F33** : `xr_adapter` (l'adaptateur que le runtime impose ; sous Vulkan, l'appareil physique lu sur l'instance de F1) et `create_xr_session` (hors image : liaison graphique sur la **file principale**, `create_session_with_guard` avec une part du cœur de l'appareil dans la garde, chaînes d'images inscrites comme une surface de runtime). `XrSessionParts`, un type concret par réalisation : `session: XrSession` (enveloppe sans création de chaîne ni début ou fin d'image), `waiter: openxr::FrameWaiter`, `frames: XrFrameGate` (début et fin d'image sous le **jeton de soumission** de la file principale, `gpu.queue_busy` s'il est tenu), `surface: GpuSurface` (`SurfaceTarget::Runtime` : `acquire` prend puis attend l'image, refusé sur un worker de frame ; `present` la passe dans la disposition attendue puis la rend). Ordre de destruction : images, chaînes, session, cœur. Les contraintes du runtime passent à `t3dd_gpu` en simples valeurs (`DeviceOptions::runtime`, `RuntimeConstraints`) ; l'allumage du module `xr` peut rouvrir une fois le module `gpu`. Lignes d'audit neuves **P196** (exigences de l'extension, `non vérifiée`), **P197** (synchronisation de la file, `contrôle`), **P198** (l'appareil survit à la session, `possession`), **P199** (appels non sûrs de la voie Vulkan, `non vérifiée`), **P200** (disposition de l'image rendue au runtime, `contrôle`) ; **P113** passe de `non vérifiée` à `possession`. **Code de refus** tant que les lignes que la fonction engage ne sont pas lues, carte par carte (précisé par la ligne 10 : P196 et P199 ne suffisaient pas sous Direct3D 12) : `gpu.path_blocked { capability: "xr_session", reason: "liaison non auditée" }`, avant tout appel natif. Sous Metal, pas de F33 : la voie du casque d'Apple est F34 (ligne 10) ; la ligne `[xr_session]` de la table des chemins se lit bloquée par son nom là où le casque n'a pas de voie (exception dite à la règle « une fonction dans les trois frontières », §13.1 et annexe du §10). Le module `xr` reste éteint (DEC-182) | §3.3, §3.5, §3.20 (point 10 et « la session d'un casque »), §4, §8, §10 (frontières, dépendances, recoupement, F33, P113, P196 à P200, comptes), §12, §13.1, §13.3, §13.6, §14 |
| 5 | **Ce qui diffère du texte proposé par l'architecte de `presentation.md`**, et pourquoi : (a) pas de méthode `GpuDevice::create_xr_session` dans `t3dd_gpu` : elle ferait d'`openxr` une dépendance de tout jeu qui prend `gpu`, et mettrait la liaison dans la table virtuelle de chaque réalisation ; la fonction est à la réalisation, sous l'option `xr`, trouvée par `as_any` ; (b) **la session ne sort pas telle quelle** : dans la crate `openxr`, créer une chaîne, prendre et rendre une image, commencer et finir une image sont **sûrs**, alors que la spécification les dit capables de toucher la file de la liaison, à synchroniser de l'extérieur (page *concurrency* de `XR_KHR_vulkan_enable`, lue) : donnés tels quels, ils laisseraient du code sûr faire une course contre `SubmitTask` ; d'où l'enveloppe, le flot derrière le jeton, et la fin d'image construite dans la frontière, qui seule tient les chaînes (FX4 ne pouvait pas construire ses couches sans elles) ; (c) `create_session_with_guard` au lieu de `create_session` : la garde, lâchée après la destruction de la session (fiche et source lus), tient l'appareil par la possession, sans contrat ; (d) la création non auditée est `non vérifiée` et bloquée, pas `non tenue` : aucun appel n'est atteignable ; (e) le refus est `gpu.path_blocked`, un code de cette couche, pas `xr.blocked` ; (f) la liaison nomme la file principale, celle qui rend et présente : l'image appartient ainsi à la file de la liaison sans transfert ; (g) `XR_KHR_vulkan_enable` préférée, qui laisse la frontière créer seule son instance et son appareil. Ce que `t3dd_openxr_bridge` garde ou reçoit, et l'appel de `XrFrameGate` par FX4, sont demandés à `presentation.md` (§13.6), à porter par l'agent qui conduit | §3.20, §4, §13.6 |
| 6 | **La surface d'UIKit par `objc2-ui-kit` 0.3.2** (iOS, iPadOS, tvOS, visionOS ; DEC-083, DEC-086, comme `objc2-app-kit` sous macOS par l'amendement 5, ligne 9). Lu sur docs.rs le 2026-11-29 : `UIView` y est une classe réservée au fil principal, sous l'option `UIResponder` ; `layer(&self) -> Retained<CALayer>` y est **sûre**, sous l'option `objc2-quartz-core`. Elle retire **l'`unsafe` du message `layer`** (P170) et la recherche de la classe par son nom : la vue se vérifie par `downcast_ref::<UIView>()`, sûr. **Restent `unsafe`** sous UIKit : la conversion de la poignée (P169, commune aux deux bibliothèques) et les six lectures des noms d'espaces de couleur (P191) : UIKit n'a pas d'équivalent de `NSColorSpace` (pistes écartées : fabriquer une couleur pour lire son espace, ce n'est pas un contrat ; l'espace « de l'appareil » n'est pas sRGB nommé ; le nom écrit à la main n'est pas un contrat). Options, **au plus juste**, sans défaut : `UIResponder`, `UIView`, `objc2-quartz-core` ; pas `std`, pas `objc2-core-foundation`. Ces options n'activent que `bitflags` et `objc2-quartz-core`, déjà au verrou, et aucune forme faible : **le seul paquet neuf du `Cargo.lock` est `objc2-ui-kit` 0.3.2** (métadonnées de crates.io lues ; à constater par l'auteur au premier `cargo`). Licence Zlib OR Apache-2.0 OR MIT. Comptes des `unsafe` de la crate, refaits par script sur `46cec319` (commentaires exclus) : **48 écrits**, 41 compilés sous macOS, **45** sous iOS (le message `layer` et les six P191 ; les trois P191 de macOS en moins) ; après ce changement : **47 écrits, 41 sous macOS, 44 sous iOS, iPadOS, tvOS et visionOS** ; binaire d'essai inchangé (3, macOS seul). Le chemin UIKit est compilé pour `aarch64-apple-ios` (`cargo check` et `cargo clippy`) avant la fusion de `metal-pont-L1` ; tvOS et visionOS, non | §3.20, §10 (dépendances, P169, P170), §12, §14 |
| 7 | **Ce que la quatrième conformité courte de `metal-pont-L1` demande au design**, chaque point vérifié dans le code de `46cec319` : (M4) la marque P171 couvre aussi **le tampon que tient un anneau d'envoi** (`SharedBuffer` dans `UploadRing`, `src/upload.rs`, et son `SAFETY` dans `src/memory.rs`) : la liste fermée le nomme, la table des marques aussi, et le §3.8 ne dit plus « aucune marque » mais « aucune marque neuve » ; (m7) le §12 dit que `dropped_surface_pauses_its_link_in_the_delegate` tourne sur le fil de l'essai de la bibliothèque, et pourquoi c'est sûr (un drapeau atomique lu, `setPaused`, sûre, sur un lien qu'aucune boucle ne sert ; P189) ; (m12) P190 dit « une comparaison-échange » (`try_update` dans `upload_slice`) ; P170 et le §3.20 disent la fin d'une surface lâchée hors du fil principal telle que le code la fait (`Drop` : drapeau `Release`, `exec_async` de la fin vers la file principale, lien mis en pause par le délégué, vue fille, dernière image et lien vivants jusqu'au tour suivant de la file principale ; rien si la table du fil principal n'existe plus) ; P149 compte aussi un `drawableID` par image revenue ; (m6) le design écrit la forme du code : `create_surface` reçoit la taille de l'historique dans `SurfaceTimes`, à part de la description (F21). M1, M2, M3 et les autres mineurs, dont m8 et m9, sont des corrections du code ; le design n'en change pas (P149 dit déjà la règle de m8 ; **c'est le code qui a bougé** : depuis `79d055f0`, sur `lot/P2-metal-pont-L1`, l'image qu'un retour plein lâche entre dans l'historique `Estimated` à la lecture suivante, essai `a_full_way_back_enters_its_oldest_estimated`, et non plus comptée sans entrée ; précisé par la ligne 10) | §3.8, §3.20, §10 (table des marques, P149, P170, P171, P190, F21), §12 |
| 8 | **Ce que l'auteur de `metal-pont-L1` change**, sur sa branche : **(a) tvOS et visionOS** : `APPLE_SYSTEM_FLOOR` prend `(TvOs, 18.0.0)` et `(VisionOs, 2.0.0)` ; le plancher d'un système se lit sans voie « absent » (une correspondance sur `AppleSystem`, qui ne peut pas manquer un système) ; `FloorVerdict::Undecided`, `BridgeError::SystemFloorUndecided` et le code `gpu.system_floor_undecided` sont retirés, avec leurs commentaires ; l'ouverture d'un système sous sa version rend `BridgeError::BelowFloor` (`gpu.adapter_below_floor`, sans champ), et la liste des adaptateurs le verdict `FloorVerdict::Below { missing: "system.version" }` (précisé par la ligne 10) ; l'essai devient `apple_system_below_its_floor_is_refused_by_name` : chacun des quatre systèmes du tableau à sa version plancher passe, à la version d'avant (macOS 14, iOS 17, tvOS 17, visionOS 1) est refusé par `BelowFloor`. **(b) iOS** : après le téléchargement accordé, `objc2-ui-kit` au `[workspace.dependencies]` (`version = "0.3.2", default-features = false`) et au `Cargo.toml` de la crate sous `cfg(any(target_os = "ios", target_os = "tvos", target_os = "visionos"))`, options `UIResponder`, `UIView`, `objc2-quartz-core` ; `attach_uikit` : `view.downcast_ref::<UIView>()` (sinon `WindowKindUnsupported`), `UIView::layer`, sans `unsafe` ; `is_of_class`, `VIEW_CLASS` et les importations `CStr` et `AnyClass` retirés ; les commentaires du chemin UIKit (« jamais compilé ») accordés ; `cargo check` et `cargo clippy -p t3dd_metal_bridge --target aarch64-apple-ios`, sans avertissement, la commande et le résultat au rapport ; le `Cargo.lock` ne gagne qu'`objc2-ui-kit`, constaté ; le compte des `unsafe` au rapport (47 écrits, 41 sous macOS, 44 sous iOS). **(c) La quatrième conformité** : rien à changer dans le code pour M4, m7 et m12 (le design s'accorde au code) ; pour m6, rien (le design prend la forme du code) ; les autres points (M1, M2, M3, m1 à m5, m8 à m11) restent à l'auteur, comme la conformité le dit. Aucune marque, aucun réglage neuf ; un `unsafe` de moins. **(d) Ce que la ligne 10 y ajoute** : la version lue par `objc2::available!` et le refus avant tout appel à Metal ; les trois faits de la carte sous macOS seul ; la relecture de tous les messages natifs (P207) ; la variante UIKit de l'essai de la poignée, dans la bibliothèque | §12, §14 |
| 9 | **Ce qui bouge face au design validé**, en entier : (a) le plancher d'Apple a cinq systèmes, tvOS 18 et visionOS 2 compris, conçus sans être mesurés ; un code de refus retiré (`gpu.system_floor_undecided`), aucun neuf ; un essai renommé ; (b) une fonction neuve de la frontière, F33, dans deux crates-frontière seulement, sous une option Cargo `xr` (33 fonctions) ; une dépendance neuve, `openxr` 0.22.0, sous cette option ; `t3dd_gpu` gagne `as_any` sur ses deux traits de backend et `DeviceOptions::runtime` ; les réalisations Vulkan et Direct3D 12 gagnent `xr_adapter`, `create_xr_session` et `XrSessionParts` sous leur option `xr` ; une ligne de plus à la table des chemins (`[xr_session]`) ; (c) l'allumage du module `xr` peut rouvrir une fois le module `gpu`, une coupure d'image comme une réouverture ; (d) cinq lignes d'audit neuves (P196 à P200), P113 passe à la possession ; P2, P149, P169, P170, P171 et P190 précisées ; **200 lignes, dont 197 préconditions et 3 retirées ; 35 tenues par le compilateur (13 type, 22 possession), 32 par la frontière, 106 par un contrôle, 0 en développement, 5 non tenues, 17 non vérifiées, 2 sans objet** (après la ligne 10 : 207 lignes, 204 préconditions, 24 non vérifiées, le reste inchangé) ; onze lignes tenues gardent une part non vérifiée ; toujours treize `unsafe` de structure ; (e) une dépendance neuve de `t3dd_metal_bridge`, `objc2-ui-kit` 0.3.2 (iOS, iPadOS, tvOS, visionOS), un `unsafe` de moins ; (f) deux lots neufs, `vulkan-pont-xr` et `d3d12-pont-xr`, après la porte de P1 ; `gpu-L1` gagne `as_any` et `RuntimeConstraints` ; `metal-pont-L1` gagne la ligne 8 ; (g) des demandes à `presentation.md` (§13.6) ; (h) aucun réglage neuf, aucun chiffre mesuré, aucune question neuve (la ligne 10 ajoute ce qu'elle dit en (j)) | toutes les sections citées |
| 10 | **Retouches de la relecture de conformité de l'amendement 7** (2026-11-29 ; aucun bloquant, neuf majeurs, neuf mineurs ; précisions sans question, DEC-233, et la réponse du mainteneur sur P168, DEC-253). (a) **Le verrou du casque, carte par carte** (M1) : chaque frontière tient la liste des lignes que sa fonction engage et qui ne sont pas lues pour son API ; F33 et F34 refusent tant qu'elle n'est pas vide, par `xr_audit_gate`, avant de toucher à leurs arguments ; sous Direct3D 12, la liste nomme aussi P197 et P200, qui laissaient le verrou s'ouvrir dès la lecture de P196. (b) **Les `unsafe` de la voie du casque, chacun sa ligne** (M2) : P201 (reprise des images du runtime sous Direct3D 12, pointeurs bruts de la crate `openxr`), P202 (le point d'entrée du chargeur Vulkan passé au runtime, conversion de pointeur de fonction justifiée à part), P203 (les tables de l'instance et de l'appareil faits par le runtime) ; `non vérifiée`, dans la liste du verrou ; la voie `XR_KHR_vulkan_enable2` se verrouille seule. (c) **L'accès à la réalisation** (M3) : `GpuDevice::realization` et `GpuSystem::realization`, qui ne rendent que `&dyn Any` ; le type de l'appareil d'une réalisation est privé à sa crate ; la comparaison inexacte avec les graphes de travail est corrigée. (d) **L'essai du verrou** (M4) tourne sans instance ni runtime (la porte, et la fonction qui juge l'appareil) ; l'essai avec une instance tourne sur le runtime de simulation, sinon sauté ; une dépendance d'essai `openxr` avec `loaded` (m9), sans `openxr-pont-L1`. (e) **La liste de l'auteur** (M5, m6) : refus d'un système sous sa version avant tout appel à Metal ; variante UIKit de l'essai de la poignée, dans la bibliothèque ; `BelowFloor` sans champ ; quatre systèmes pour le compilateur. (f) **Le binaire d'iOS sur un Mac ou sur le casque** (M6) : la version se lit par `objc2::available!`, qui lit pour lui la version d'iOS que l'hôte porte ; ce que rend `operatingSystemVersion` là, non vérifié (§13.3) ; aucun refus à tort. (g) **Le casque d'Apple** (M7) : DEC-251 appliquée par analogie ; F34, les services de composition, dans la frontière Metal sous l'option `xr`, avec `objc2-compositor-services` 0.3.2 ; P204 à P206 `non vérifiée` ; lot `metal-pont-xr`, après la porte de P1 ; la scène qui donne la couche, à écrire par amendement de `presentation.md` (m8 : `visionos-pont-L1` n'est qu'un nom prévu). (h) **Le dossier d'`openxr`** (M8) écrit en entier sous le tableau des frontières, avec celui des services de composition. (i) **tvOS et visionOS** (M9) : niveau 2 de Rust, et non 3 ; écrits, ni compilés ni mesurés ; écart à DEC-142 (3) déclaré au §13.1, levé par deux `rust-std` à télécharger, sur accord. (j) **Les mineurs** : titres des questions 10 à 12 (m1) ; la reprise après `gpu.queue_busy`, réglage et compte demandés à `presentation.md` (m2) ; l'exception à la règle des trois frontières écrite à sa place (m3) ; P149 : le code a rejoint le design (m4) ; `objc2-ui-kit` dans le cache, le verrou constaté (m5) ; les huit lignes à part non vérifiée, dont P194 hors de Metal (m7). (k) **P168, DEC-253** : la recherche des alias écrite derrière un réglage neuf, `gpu.validate.aliases` (défaut `false`), et mesurée par `bench/gpu-alias-controle` au lot `metal-pont-L2` et ses pendants ; dans le bruit, un amendement ferme la limite ; sinon le chiffre est publié. (l) **Les messages natifs d'Apple, système par système** (relecture complète de `metal-pont-L1`) : `isLowPower`, `isRemovable`, `isHeadless` sous macOS seul, `false` ailleurs ; règle générale à l'annexe du §10 et ligne **P207**, `non vérifiée`, tenue par la frontière et vérifiée par une relecture message par message, la liaison ne portant pas la disponibilité. **Comptes, refaits par script** : 34 fonctions ; 207 lignes, dont 204 préconditions et 3 retirées ; 13 type, 22 possession, 32 frontière, 106 contrôle, 0 développement, 5 non tenues, 24 non vérifiées, 2 sans objet ; toujours treize `unsafe` de structure ; un réglage neuf ; aucun code de refus neuf (`gpu.path_blocked`, `gpu.cut_missing` existent) | §3.3, §3.5, §3.6, §3.9, §3.20, §4, §8, §9, §10 (frontières, dossier, dépendances, règle de l'annexe, recoupement, F33, F34, P2, P113, P168, P196, P197, P200 à P207, comptes), §12, §13.1, §13.3, §13.4, §13.6, §14 |
| 11 | **Ce que l'amendement 2 de `presentation.md` et DEC-254 font dire à ce design** (2026-11-29 ; précisions sans question, DEC-233). (a) §13.6 : une crate-frontière n'emploie aucune crate du moteur, c'est donc `t3dd_xr` qui commence et finit l'image sur `XrFrameGate` ; `t3dd_openxr_bridge` garde l'attente d'image. (b) §13.6, le chemin visionOS : `presentation.md` amendement 2 l'écrit (§3.17, lot `xr-L2`) sans établir comment une application en Rust reçoit la couche ; le chemin reste bloqué par son nom. (c) Deux demandes neuves de `presentation.md` reçues, au lot `metal-pont-xr` : la couche reçue est tenue par la frontière Metal, qui en offre un accès sûr ; la pose de l'appareil sous visionOS est prise et posée sur l'image par la frontière, qui la rend en nombres ; leurs lignes d'audit s'écrivent avant le code de ce lot, `non vérifiées`. (d) §14 : `metal-pont-xr` dépend de la voie que le mainteneur retiendra pour recevoir la couche. (e) **DEC-254** : le mainteneur a accordé les deux bibliothèques standard de Rust (`aarch64-apple-tvos`, `aarch64-apple-visionos`), installées le 2026-11-29 ; le critère « le chemin UIKit compilé » de `metal-pont-L1` couvre maintenant iOS, tvOS et visionOS (`cargo check` et `cargo clippy` pour les trois cibles, sans avertissement, la commande et le résultat au rapport) ; l'écart du §13.1 est levé pour la compilation, ces deux systèmes restent conçus sans être exécutés ni mesurés | §12, §13.1, §13.3, §13.6, §14 |

Essais ajoutés (§12) : `xr_session_refused_until_audited` (venu de `presentation.md`),
`xr_binding_absent_without_its_option`, `xr_queue_calls_take_the_submission_token`,
`xr_session_keeps_its_device`, `xr_runtime_images_leave_before_their_chain`,
`xr_image_released_in_the_expected_layout` ; essai renommé : `undecided_apple_system_is_refused_by_name`
devient `apple_system_below_its_floor_is_refused_by_name` ; critère neuf de `metal-pont-L1` : le
chemin UIKit compilé pour `aarch64-apple-ios`. Code retiré : `gpu.system_floor_undecided`. Code
ajouté : aucun. Réglage ajouté : aucun. Questions ouvertes : aucune (10, 11 et 12 du §13.4
tranchées, DEC-252). Par la ligne 10 : essais ajoutés `alias_without_cut_is_refused_when_checked`
et `alias_check_allocates_nothing`, la variante UIKit de `window_handle_of_another_kind_is_refused`
dans la bibliothèque, `xr_session_refused_until_audited` réécrit (sans instance, et sous Metal) ;
banc annoncé `bench/gpu-alias-controle` ; réglage ajouté `gpu.validate.aliases` ; lot ajouté
`metal-pont-xr` ; aucune question écrite au design (celle de la compilation de tvOS et de
visionOS est posée au mainteneur par l'agent qui conduit).

**Amendement 8 (2026-11-29)** : ce que le premier tour de la relecture complète de `metal-pont-L1`
(branche du lot à `d77a10ed` ; cinq zones ; 2 graves, 15 moyens, 30 faibles) demande au design ;
précisions sans question (**DEC-233**), à consigner dans `docs/plan/decisions.md` par l'agent qui
conduit. Ce qu'il change pour le mainteneur : sous macOS, **une image de latence de moins** chaque
fois que le fil de présentation prend du retard (l'image la plus récente du lien gagne au lieu de
la plus ancienne) ; moins de travail du processeur à chaque image (un seul appel à la file par
envoi sous Metal 4 au lieu d'un par lot ; une lecture des heures de présentation par image au lieu
de deux ou trois ; un point de service qui ne lit qu'un mot quand aucune lecture n'est abandonnée,
au lieu d'une lecture par case de la table) ; plus d'image fausse ni de faute de la carte sur les
deux graves ; aucune règle laissée dans le flou pour l'auteur. Aucun `unsafe` neuf, aucune marque
neuve, aucune dépendance neuve (une option de plus d'`objc2-quartz-core`, sans paquet neuf), deux
réglages neufs. Pages d'Apple (`makeBuffer(length:options:)`, `edrMetadata`, `commit:count:`,
`MTL4RenderEncoderOptions`, `waitForDrawable(_:)`, `signalDrawable(_:)`), de docs.rs
(`crossbeam-queue` 0.3.14, `objc2-quartz-core` 0.3.2 : `CATransaction`, `CAMetalLayer`, ses options)
et de Microsoft (copie de textures par un tampon) lues le 2026-11-29 ; source de `crossbeam-queue`
0.3.14 lu dans le cache ; rien téléchargé ni installé. Le code de la branche lu par `git show`.
Apple TV et le casque d'Apple : rien de neuf (DEC-256). Le statut et le bloc « Validation » ne
changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le puits du lien : l'image la plus récente gagne** (zone B, M2 ; le code suivait le §3.20). Le canal d'une place gardait l'image la plus ancienne et jetait la neuve : à chaque retard du fil de présentation, une image dont l'échéance était passée, une période d'écran de latence de plus. **La règle** : une `ArrayQueue` d'une place de `crossbeam-queue` (déjà une dépendance), où le délégué met chaque mise à jour par `force_push` ; la place prise, l'image d'avant est rendue, lâchée sur le fil principal dans la réserve de libération du délégué et comptée ; la surface prend par `pop`. **Gardé** : la mise à jour la plus récente. **Jeté** : celle d'avant, non présentée (P157, non vérifiée, comme l'image jetée d'avant). **Compté** : `link_replaced`, un compte pour l'image remplacée dans le puits et pour l'image tenue que remplace une mise à jour plus récente (avant : `link_refused`). **Coût** : une comparaison-échange et, place prise, une libération d'image par mise à jour, sur le fil principal, ce que le canal payait déjà ; un `pop` par tour sur le fil de présentation ; ni allocation ni verrou. Le réveil ne change pas. Vulkan et Direct3D 12 n'ont pas de lien qui livre des images | §3.20 (« le puits », « le délégué », « comment l'image arrive », coûts), §4 (`link_update`, `SurfaceCounters`, `DisplayLinkSink`), §10 (P189), §11, §12 |
| 2 | **Une lecture des heures présentées par tour** (zone B, faible de performance). Un tour commence à `link_update` (avec un lien) ou à `acquire` (sans lien, ou avec un lien sans `link_update` depuis le dernier `acquire`) ; ce premier appel lit les images revenues et l'heure des images gardées ; `acquire` après `link_update` et `present` ne relisent pas. Avant : deux ou trois lectures par image, un message `presentedTime` par image gardée chaque fois. Ce qui ne change pas : quand une image gardée est lâchée, et `nextDrawable` après la lecture du tour. Ce qui change : une image revenue entre l'acquisition et la présentation entre dans l'historique au début du tour suivant, quand le rythme se décide. Coût : un booléen par appel ; une ou deux lectures de moins par image. Vulkan et Direct3D 12, même règle | §3.20, §4, §12 |
| 3 | **Les alternatives écartées**, chacune pesée : garder l'image la plus ancienne du lien ; un appel à la file par lot, ou des morceaux de tableau sur la pile ; une place d'anneau de lecture par case de la table des objets ; une case de vue de tampon mise en attente comme celle d'une texture | §11 |
| 4 | **P176, la justification de la marque `Send` du bloc de notification** (zone C, F7) : le bloc se déplace **deux fois**, chacune par possession (de l'ouverture au fil de veille ; du fil de veille au fil qui détruit l'appareil, par la case de retour du veilleur) ; Metal l'appelle par sa propre référence pendant que le veilleur le tient ; `Send` seul, toujours. La marque ne change pas, sa justification dans le code dit les deux déplacements | §10 (P176) |
| 5 | **Un appel à la file par envoi sous Metal 4** (zone C, F5). Les lots d'un envoi partent par un seul `commit(_:count:)` ; un lot qui présente coupe l'envoi (lots d'avant ; attente de l'image, lot qui présente, signal et présentation de l'image ; lots d'après) ; le signal de la valeur après le dernier appel. Apple l'exige même pour une passe recousue d'un command buffer à l'autre (fiche `MTL4RenderEncoderOptions`) : c'est aussi une condition de justesse du §3.10. Le tableau de l'appel vit dans **la boîte du jeton de soumission** de la file (une `ArrayQueue` d'une place, prise et rendue comme le jeton l'était), en adresses (`usize`, provenance exposée, sûre), capacité au nombre de réserves de la famille, agrandie à chaque création de réserve, hors image ; sans marque ni `unsafe` neufs (P72 précisée). Coût : N − 1 appels de moins pour N lots ; une écriture du tableau par lot ; aucune allocation. Le design disait « deux messages par lot » (fin, validation) : désormais une fin par lot et un appel par suite. Metal 3 : un appel par lot (aucune forme groupée). Vulkan et Direct3D 12 : même règle, un appel par envoi | §3.11, §10 (invariant 6, P72, F18, table lot par lot), §11, §12 |
| 6 | **Les anneaux de lecture** (zone E, M2, F1, F4, N1 ; zone A, M1, F1). (a) **Un rang d'anneau à lui**, dans une table de `gpu.readback.max_rings` places (réglage neuf, 64, réservée à l'ouverture) ; avant, une place par case de la table des objets (16 octets chacune, plus de 130 000 places). (b) **Le point de service ne parcourt rien au repos** : un compte des cases `Dropped` ; nul, une lecture ; sinon, les seuls anneaux vivants qui ont des cases abandonnées. Avant : une lecture d'`arc-swap` par place à chaque point de service, de une à plusieurs millisecondes par image sur une grande table. (c) **Rendre un anneau dont une case abandonnée est finie** : la case passe d'abord à `Free` (la transition du point de service), le refus ne vaut que pour `Writing`, `Written`, `Borrowed` et un `Dropped` pas fini ; deux rendus simultanés, l'un refusé (`gpu.stale_handle`). (d) **F13 nomme** `readback_slot(index)` et `readback_slot_in(ring, index)` (autre appareil, anneau périmé sur une seule lecture de sa place, indice hors de l'anneau, dans cet ordre), et `try_take` (le nom de `t3dd_gpu`) au lieu de `try_borrow`. Aucun appel natif : aucune ligne d'audit | §3.13, §9 (réglages), §10 (F13, recoupement, table lot par lot), §11, §12 |
| 7 | **L'alignement d'une tranche de l'anneau d'envoi** (zone C, M5). Il ne vient ni d'un réglage ni d'une limite lue sur l'appareil : c'est une contrainte de l'API, **calculée** : `UPLOAD_SLICE_ALIGNMENT`, la plus grande de `APPLE_BUFFER_COPY_ALIGNMENT` (4) et de la taille d'un pixel, ou d'un bloc compressé, des formats que la frontière admet (16 aujourd'hui), par une fonction constante sur la table des formats ; une tranche est ainsi la source de toute copie, d'un tampon ou vers une texture. Coût : au plus 12 octets de bourrage de plus par tranche. Vulkan : même règle (non relue) ; Direct3D 12 : 512 octets vers une texture, l'alignement par sorte de tranche à son lot | §3.8, §9 (constantes), §12 |
| 8 | **Ce qui entre dans l'ensemble de résidence, et le bit « prête »** (zone D, G1 et M3). Entre tout objet publié depuis le point de service d'avant dont la case le tient encore, **vivant ou déjà en retrait** (une vue peut tenir une ressource retirée avant son premier point de service) ; « prête » n'est levé que sur ce qui est entré, après la validation ; un mot qui passe en retrait garde son bit « prête ». Coût : rien par image | §3.8, §10 (P180), §12 |
| 9 | **La valeur neutre d'une vue de tampon** (zone D, G2 ; le §3.8 disait déjà « la texture ou le tampon neutre »). Un tampon neutre de l'appareil, de `gpu.bind.neutral_buffer_bytes` octets (réglage neuf, 64 Kio), mis à zéro par sa création (fiche lue), résident avec la table, gardé à F3 ; la case que rend une vue de tampon reçoit son adresse. Et **une vue de tampon ne se crée que sur un tampon prêt** (`gpu.not_resident_yet` sinon) : un shader lit un tampon par son adresse jusqu'à la taille du vrai tampon, qu'aucun tampon neutre ne peut avoir ; la case d'une vue de tampon n'est donc jamais lue avant de tenir sa ressource. Coût : rien par image ; une allocation par appareil à l'ouverture ; pour l'appelant, le délai d'un point de service qu'il a déjà pour nommer un grand tampon créé à part | §3.8, §9 (réglages), §10 (P180), §11, §12 |
| 10 | **Quelle commande prend une coupure en attente** (zone C, M1, M2, F3). La première commande dont la sorte a ses étages dans `after` ; sous Metal 4 elle porte la barrière de file, qui nomme tous les étages de `after` et retient aussi les passes suivantes ; sous Metal 3, chaque passe d'une sorte de `after` encore à servir attend la fence (trois bits de reste). **La coupure de tête** ne remplace l'attente vers la propre file d'un lot que si sa première commande l'a prise ; un lot vide garde son attente, comptée. Une coupure sans commande après elle dans son lot n'est pas écrite, et c'est dit. Coût : rien sous Metal 4 ; au plus trois messages d'attente par coupure sous Metal 3, seulement quand des passes de plusieurs sortes la suivent | §3.9, §12 |
| 11 | **La surface** (zone B, M1, M3, F7). `configure` qui change l'espace ou la plage **retire les métadonnées HDR** posées avant (`setEDRMetadata(None)`, sûre), et `set_hdr_metadata` refuse une luminance maximale ou une échelle de sortie nulle ; le cadre et l'échelle de la couche se posent **sans animation**, dans une transaction de Core Animation sans actions, sur les deux chemins (option `CATransaction` d'`objc2-quartz-core`, sans paquet neuf). Coût : hors image, un message par changement d'espace, trois par recadrage | §3.20, §10 (dépendances, P112), §12 |
| 12 | **Le nom de ce qui manque** sous le plancher : `missing: "gpu.family.apple7"`, la forme du code, gardée : un chemin pointé comme `system.version`, qui nomme le fait publié (`gpu.family`) puis la valeur demandée ; `"apple7"` seul ne disait pas de quel fait il s'agit ; et le code n'a rien à changer | §3.6 |
| 13 | **Les constats graves et moyens que le design tient déjà** (le code se corrige, la section fait foi) : zone A, M2 (trois faits de la carte sous macOS seul) : amendement 7, ligne 10 (l), règle de l'annexe du §10 et P207 ; zone C, M3 (une attente rendue « délai passé » avant le délai) : §3.11, « attentes bornées », et F19 `wait_any` (P80 : un délai, borné ; « délai passé » veut dire l'échéance atteinte, réveils sans cause compris) ; zone C, M4 (une réserve dont les pièces sont dehors dite libre) : §3.10, « une réserve occupée est remplacée » (la réserve est occupée tant qu'un lot d'elle vit, pièces comprises), et l'essai `steady_state_never_takes_a_spare` ; zone D, M1 (`release` qui indexe avant de comparer l'appareil) : §10 invariant 7 et la classe « appareil d'origine » (`gpu.wrong_device`, jamais un plantage) ; zone D, M2 (format de profondeur sans cible de rendu) : P9 (« format admis pour l'usage », vérifié avant l'appel natif) ; zone E, M1 (aides d'essai mortes hors des systèmes d'Apple) : §10, la crate vide hors d'Apple, et §12, les étapes de `tools/check.sh` jouées par la CI sous Linux et Windows | §3.10, §3.11, §10, §12 |
| 14 | **Ce que l'auteur de `metal-pont-L1` change**, sur sa branche, fichier par fichier : la liste est rendue à l'agent qui conduit avec cet amendement (lignes 1, 2, 4 à 12) ; aucun `unsafe`, aucune marque, aucune dépendance neuve ; le compte des `unsafe` de la crate reste 47 écrits, 41 sous macOS, 44 sous iOS | §12, §14 |
| 15 | **Ce qui bouge face au design validé**, en entier : (a) sous Metal, l'image la plus récente du lien gagne ; une lecture des heures par tour ; un appel à la file par envoi sous Metal 4, le tableau dans la boîte du jeton ; (b) un compte renommé (`link_replaced`) ; (c) deux réglages neufs, `gpu.readback.max_rings` et `gpu.bind.neutral_buffer_bytes` ; une constante calculée, `UPLOAD_SLICE_ALIGNMENT` ; (d) un refus neuf d'un code existant (`gpu.not_resident_yet` pour une vue de tampon sur un tampon pas prêt) ; aucun code de refus neuf ; (e) F13 nomme deux appels de plus et prend le nom `try_take` ; (f) une option de plus d'`objc2-quartz-core` (`CATransaction`), aucun paquet neuf ; (g) P72, P112, P176, P180 et P189 précisées ; **comptes refaits par script** : 34 fonctions ; 207 lignes, dont 204 préconditions et 3 retirées ; 13 type, 22 possession, 32 frontière, 106 contrôle, 0 développement, 5 non tenues, 24 non vérifiées, 2 sans objet ; toujours treize `unsafe` de structure ; (h) seize essais neufs (§12) ; (i) aucun chiffre mesuré ; aucune question neuve | toutes les sections citées |

Essais ajoutés (§12) : `late_present_thread_takes_the_newest_link_update`,
`presented_times_read_once_per_turn`, `color_space_change_clears_hdr_metadata`,
`layer_frame_changes_without_animation`, `single_commit_per_submission`,
`submission_array_never_grows_in_an_image`, `pending_cut_waits_for_a_command_of_its_stages`,
`empty_batch_with_a_head_cut_keeps_its_wait`,
`retired_before_service_resource_held_by_a_view_becomes_resident`,
`buffer_view_case_holds_the_neutral_buffer`, `buffer_view_on_a_buffer_not_ready_is_refused`,
`ring_ranks_do_not_follow_the_object_table`, `service_point_reads_one_word_without_dropped_slots`,
`ring_with_a_finished_dropped_slot_is_released`, `readback_slot_of_another_device_is_refused`,
`upload_slice_feeds_a_wide_texture_copy`. Code ajouté : aucun. Réglages ajoutés :
`gpu.readback.max_rings`, `gpu.bind.neutral_buffer_bytes`. Questions ouvertes : aucune.

**Amendement 9 (2026-11-29, DEC-258, décision du mainteneur)** : la fenêtre d'abord. Au §14, « attend la porte de P1 » ne vaut plus pour les lots du chemin de la première fenêtre que ce design possède : `gpu-L1` à `gpu-L4` et `metal-L1`. Chacun part dès que ce qu'il emploie est fusionné dans `develop`, ou depuis la branche du lot dont il dépend une fois ce lot passé par un tour de relecture complète (il ne fusionne alors qu'après lui). Les autres lots de ce design attendent toujours la porte de P1. Rien d'autre ne change : chaque lot garde sa relecture complète, sa conformité et ses contrôles ; l'ordre et l'état de chaque lot du chemin sont dans `docs/plan/P2-lots.md`.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-27
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-27 (DEC-241) ; lignes écrites à sa demande par l'agent qui conduit (DEC-225). Ses réponses aux neuf questions du §13.4, toutes par questionnaire le même jour : 1 (a) `tracel-ash` ; 2 (a) rouvrir et continuer ; 3 (a) les crates-frontière seules avant la porte de P1, sur deux places de plus (DEC-242) ; 4 (a) famille Apple7 au moins, Mac à processeur Intel refusés ; 5 (a) macOS 15 et iOS 18 au moins ; 6 (a) `offload` actif par défaut ; 7 (a) les deux seuils de C-5 ; 8 (b) le contrôle des accès déclarés gardé en production ; 9 (a) le cache du pilote relu. Un amendement porte ces réponses au corps du design. Limites connues du mainteneur à la validation : quatre préconditions non tenues en production (ce qu'un shader fait lui-même sur la carte), sept non vérifiées en attendant leurs lots, aucun gain mesuré avant les bancs.
