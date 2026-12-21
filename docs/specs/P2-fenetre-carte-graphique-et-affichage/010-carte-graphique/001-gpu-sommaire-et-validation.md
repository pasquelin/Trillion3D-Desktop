# Design — Couche d'accès à la carte graphique (`gpu`)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-27 |
| **Specs d'entrée** | `docs/specs/000-etudes/010-gpu/etude-reference.md` (relue le 2026-11-27, commit `b6c5c42b`) ; pour ce qu'elles demandent à cette couche : `docs/specs/000-etudes/012-render-graph/etude-reference.md`, `docs/specs/000-etudes/013-shaders-et-pipelines/etude-reference.md`, `docs/specs/000-etudes/011-affichage-a-l-ecran-et-latence/etude-reference.md` |
| **Crates concernées** | `t3dd_gpu` (le modèle unique et le module `gpu`), `t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12` (les trois réalisations) ; six neuves, demandées par ce design, toutes en couche 2 : `t3dd_metal_bridge`, `t3dd_vulkan_bridge`, `t3dd_d3d12_bridge` (crates-frontière, §10), `t3dd_offload` (le répartiteur processeur et carte graphique, DEC-173, §3.22), `t3dd_gpu_work_graphs` (le module des graphes de travail, §3.3), `t3dd_gpu_kernels` (les noyaux de calcul communs, §3.15 ; son code attend `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`) |
| **Designs dont celui-ci dépend** | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (tous `VALIDÉ` ; pris tels quels, rien n'y est modifié ; ce qui leur est demandé est au §13.6 ; seule exception, par le amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md) : la seconde partie de `metal-pont-L1` ajoute l'étape `bridge-alloc` à `tools/check.sh` et son profil au `Cargo.toml` racine, deux fichiers des lots de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, à qui la liste des étapes et `.github/workflows/ci.yml` sont demandés au §13.6 ; demande tenue par `workspace.md` amendement [`017-essais-d-allocation-des-crates-frontiere-de-la-carte`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/017-essais-d-allocation-des-crates-frontiere-de-la-carte.md), et, par `002-boucle-d-image` A3 de ce design, chaque lot qui crée une crate-frontière ajoute son paquet à l'étape) |

Ce que ce design change pour le mainteneur, en une phrase : le moteur parle aux trois API
graphiques (Metal, Vulkan, Direct3D 12) par **un seul modèle**, écrit une fois en Rust sûr,
où rien n'attend la carte graphique pendant une image, où rien n'est envoyé quand rien ne
change, et où une panne de la carte graphique se lit jusqu'à la passe qui l'a causée.


## Parties du document

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [03-01-p1-3-architecture.md](002-gpu-architecture.md) | 221 | 3. Architecture … 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148) |
| [03-01-p2-3-5-table-des-chemins-dec-142-dec-14.md](003-gpu-table-des-chemins-dec-142-dec-14.md) | 232 | 3.5 Table des chemins (DEC-142, DEC-148, T-EFX-28) … 3.7 Le modèle de liaison unique (T-GPU-1, R1, EX-6, Q-4, Q-11) |
| [03-02-p1-3-8-memoire-gpu-genres-tas-sous-allo.md](004-gpu-memoire-gpu-genres-tas-sous-allo.md) | 274 | 3.8 Mémoire GPU : genres, tas, sous-allocation, alias, mémoire séparée |
| [03-02-p2-3-9-files-compteurs-coupures-de-sync.md](005-gpu-files-compteurs-coupures-de-sync.md) | 391 | 3.9 Files, compteurs, coupures de synchronisation (T-GPU-3, T-GPU-9, R2, R3, EX-4, EX-5, EX-15) |
| [03-03-3-10-bandes-de-commandes-enregistrer-e.md](006-gpu-bandes-de-commandes-enregistrer-e.md) | 441 | 3.10 Bandes de commandes : enregistrer, encoder, garder (EX-2, Q-1, Q-2, RHI-F1, RHI-F3, RHI-F7) |
| [03-04-p1-3-11-soumission-fil-de-veille-attent.md](007-gpu-soumission-fil-de-veille-attent.md) | 305 | 3.11 Soumission, fil de veille, attentes bornées (EX-1, EX-18, RHI-F4, RHI-F9, RHI-F20) |
| [03-04-p2-3-12-duree-de-vie-rendre-apres-le-co.md](008-gpu-duree-de-vie-rendre-apres-le-co.md) | 273 | 3.12 Durée de vie : rendre après le compteur (EX-3, Q-12, RHI-F12, RHI-F16, CL-14) |
| [03-05-p1-3-13-lectures-gpu-vers-processeur-ex.md](009-gpu-lectures-gpu-vers-processeur-ex.md) | 437 | 3.13 Lectures GPU vers processeur (EX-8, T-GPU-6, RHI-F4, CL-13) … 3.17 Éparse, retour d'échantillonnage, lecture directe vers la carte (T-IO-8, T-IO-9) |
| [03-05-p2-3-18-rayons-t-gpu-17-p-11.md](010-gpu-rayons-t-gpu-17-p-11.md) | 148 | 3.18 Rayons (T-GPU-17, P-11) … 3.19 Plusieurs GPU, allocations exportables, surfaces partagées entre processus (T-GPU-15, T-EDI-1, R8) |
| [03-06-p1-3-20-surfaces-de-presentation-la-par.md](011-gpu-surfaces-de-presentation-la-par.md) | 11 | 3.20 Surfaces de présentation : la part de la carte graphique (Q-6, CL-5, EX-5, EX-15) |
| [03-06-p2-suite-la-surface-ne-peut-pas-survivr.md](012-gpu-suite-la-surface-ne-peut-pas-survivr.md) | 384 | suite : La surface ne peut pas survivre à sa fenêtre, par construction. create_surface ne prend |
| [03-06-p3-suite-regler-le-lien-sans-preter-la.md](013-gpu-suite-regler-le-lien-sans-preter-la.md) | 269 | suite : Régler le lien sans prêter la surface (demande de presentation.md, dépendance ferme de |
| [03-06-p4-suite-la-session-d-un-casque-openxr.md](014-gpu-suite-la-session-d-un-casque-openxr.md) | 181 | suite : La session d'un casque (OpenXR ; `002-boucle-d-image` A7, DEC-251). Le module xr de presentation.md |
| [03-07-3-21-temps-gpu-marqueurs-diagnostic-en.md](015-gpu-temps-gpu-marqueurs-diagnostic-en.md) | 179 | 3.21 Temps GPU, marqueurs, diagnostic en trois étages, appareil perdu (T-GPU-16, T-GPU-7, T-EFX-24, EX-10, EX-11, EX-17, Q-7, Q-8) … 3.24 Le contrat d'une réalisation WebGPU (chemin 2 de l'export, T-WEB-12 à T-WEB-14) |
| [04-01-4-api-publique.md](016-gpu-api-publique.md) | 263 | 4. API publique |
| [09-01-p1-9-surface-de-commande.md](017-gpu-surface-de-commande.md) | 116 | 9. Surface de commande |
| [09-01-p2-reglages.md](018-gpu-reglages.md) | 114 | Réglages |
| [09-01-p3-suite-constantes-gardees-en-dur-et-p.md](019-gpu-suite-constantes-gardees-en-dur-et-p.md) | 25 | suite : Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage. |
| [09-01-p4-dans-l-editeur.md](020-gpu-dans-l-editeur.md) | 11 | Dans l'éditeur |
| [10-01-p1-frontieres-non-rust.md](021-gpu-frontieres-non-rust.md) | 311 | Frontières non Rust |
| [10-01-p2-suite-toute-maniere-dont-un-appelant.md](022-gpu-suite-toute-maniere-dont-un-appelant.md) | 78 | suite : Toute manière dont un appelant en Rust sûr pourrait provoquer un appel natif invalide, et ce |
| [10-01-p3-les-unsafe-de-structure-amendement-1.md](023-gpu-les-unsafe-de-structure-amendement-1.md) | 141 | Les unsafe de structure (`002-boucle-d-image` A1, lignes 25 à 27) |
| [10-02-p1-annexe-du-10-la-surface-des-crates-f.md](024-gpu-annexe-du-10-la-surface-des-crates-f.md) | 144 | Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif et de chaque unsafe de structure (dossier DEC-086) |
| [10-02-p2-suite-l-audit-une-ligne-par-precondi.md](025-gpu-suite-l-audit-une-ligne-par-precondi.md) | 14 | suite : L'audit. Une ligne par précondition de l'appel natif que fait la fonction et, depuis |
| [10-02-p3-suite-p1-f2-l-adaptateur-existe-et-n.md](026-gpu-suite-p1-f2-l-adaptateur-existe-et-n.md) | 94 | suite : P1 / F2 / l'adaptateur existe et n'a pas été retiré (D, V, M ; non vérifiée pour le retrait à chaud, lot *-L1) / … |
| [10-02-p4-suite-p90-f22-etiquette-et-capture-c.md](027-gpu-suite-p90-f22-etiquette-et-capture-c.md) | 73 | suite : P90 / F22 / étiquette et capture : chaînes valides, capture permise au lancement (M : gestionnaire de captures) / … |
| [10-02-p5-suite-p158-f21-present-a-une-heure-m.md](028-gpu-suite-p158-f21-present-a-une-heure-m.md) | 41 | suite : P158 / F21 present à une heure (M) / présentation à une heure, ou après une durée minimale, offerte au command buffer … |
| [10-02-p6-suite-p194-f3-et-surfaces-amendement.md](029-gpu-suite-p194-f3-et-surfaces-amendement.md) | 24 | suite : P194 / F3 et surfaces (`002-boucle-d-image` A5, ligne 6) / l'appareil natif n'est détruit qu'après ses enfants (V : une chaîne … |
| [10-02-p7-suite-les-comptes-apres-la-relecture.md](030-gpu-suite-les-comptes-apres-la-relecture.md) | 82 | suite : Les comptes (après la relecture contre la table de recoupement, refaits par le amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md), |
| [12-01-p1-12-plan-de-tests-et-de-mesures.md](031-gpu-plan-de-tests-et-de-mesures.md) | 41 | 12. Plan de tests et de mesures |
| [12-01-p2-suite-essais-unitaires-dans-chaque-c.md](032-gpu-suite-essais-unitaires-dans-chaque-c.md) | 7 | suite : Essais. Unitaires dans chaque crate ; le jeu de conformité (§3.23) joué par chaque |
| [12-01-p3-suite-essai-ce-qu-il-prouve.md](033-gpu-suite-essai-ce-qu-il-prouve.md) | 93 | suite : Essai / Ce qu'il prouve / |
| [12-01-p4-suite-ring-ranks-do-not-follow-the-o.md](034-gpu-suite-ring-ranks-do-not-follow-the-o.md) | 16 | suite : ring_ranks_do_not_follow_the_object_table, service_point_reads_one_word_without_dropped_slots, … |
| [12-01-p5-suite-exemple-examples-p2-image-d-es.md](035-gpu-suite-exemple-examples-p2-image-d-es.md) | 38 | suite : Exemple. examples/p2-image-d-essai : ouvre l'appareil hors écran (gpu.headless = |
| [13-01-p1-13-ecarts-risques-questions-ouvertes.md](036-gpu-ecarts-risques-questions-ouvertes.md) | 241 | 13. Écarts, risques, questions ouvertes … 13.3 Ce qui n'a pas pu être vérifié dans la documentation des plateformes |
| [13-01-p2-13-4-questions-pour-le-mainteneur.md](037-gpu-questions-pour-le-mainteneur.md) | 288 | 13.4 Questions pour le mainteneur … 13.5 Questions pour le lecteur de specs |
| [13-02-13-6-ce-que-ce-design-demande-aux-autr.md](038-gpu-ce-que-ce-design-demande-aux-autr.md) | 285 | 13.6 Ce que ce design demande aux autres designs |
| [14-01-p1-14-decoupage-en-lots.md](039-gpu-decoupage-en-lots.md) | 32 | 14. Découpage en lots |
| [14-01-p2-suite-ce-que-les-lots-emploient-de-p.md](040-gpu-suite-ce-que-les-lots-emploient-de-p.md) | 25 | suite : Ce que les lots emploient de P1, et où c'en est le 2026-11-27. Les crates-frontière |
| [14-01-p3-suite-lot-contenu-fichiers-possedes.md](041-gpu-suite-lot-contenu-fichiers-possedes.md) | 9 | suite : Lot / Contenu / Fichiers possédés / Dépend de / Critère de fin / |
| [14-01-p4-suite-metal-pont-l1-frontiere-metal.md](042-gpu-suite-metal-pont-l1-frontiere-metal.md) | 19 | suite : metal-pont-L1 frontière Metal, premier jeu / appareil, files Metal 4 et Metal 3, événements partagés et leurs … |
| [14-01-p5-suite-gpu-l8-diagnostic-anneau-de-ma.md](043-gpu-suite-gpu-l8-diagnostic-anneau-de-ma.md) | 28 | suite : gpu-L8 diagnostic / anneau de marqueurs, rapport de panne, détection de blocage, politique d'appareil perdu et … |
| [14-01-p6-suite-t3dd-gpu-kernels-n-a-pas-de-sc.md](044-gpu-suite-t3dd-gpu-kernels-n-a-pas-de-sc.md) | 74 | suite : t3dd_gpu_kernels n'a pas de script de build (DEC-094) : ses noyaux sont compilés par |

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
| Déclarer les passes, déduire les coupures de synchronisation, choisir l'alias des transitoires, fusionner les passes sur un GPU à tuiles, choisir l'asynchrone | `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` (P2) ; ce design fournit les primitives et les mesures |
| Compiler les shaders, l'inventaire des pipelines, la politique d'un pipeline imprévu, le préchauffage et ses commandes | `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (P2) ; ce design crée l'objet natif, compte et met en cache |
| La fenêtre, les entrées, le rythme, le nombre d'images en vol, le limiteur, le mode de présentation, la mesure de latence | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (P2) ; ce design fournit la surface native et ses horodatages |
| Le renderer, la scène GPU, le culling | `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (P3) |
| La lecture des fichiers (io_uring, `pread`, et la lecture directe vers la carte côté fichier) | `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` (P4, `t3dd_io`) ; ce design fournit le côté carte graphique de la lecture directe (§3.17) |
| La réalisation WebGPU (chemin 2 de l'export) | `export-web-webgpu.md` (P8b, DEC-215) ; ce design en écrit le contrat et le profil simulé (§3.24) |
| Les panneaux de l'éditeur | P3b, P8 (« Dans l'éditeur », §9) |

**En quoi ce système fait mieux que l'app de référence.** L'app de référence est le minimum (DEC-069). Cette couche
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
| `Q-5` mémoire transitoire sur Metal | Tas de placement (Metal les offre dès Apple2, A1, §3.2 P-6) et coupures d'alias ; le choix des recouvrements est à `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` (§3.8) |
| `Q-6` où vit l'acquisition de l'image à présenter | Hors de l'encodage natif et du rendu : l'image se rend dans une image du moteur, et la surface la recopie (ou la compose) dans l'image acquise, au dernier moment, sur le fil que `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` choisit (§3.20) |
| `Q-7` granularité du fil d'Ariane en livraison | Une marque par passe, au début et à la fin, toujours active ; plus fin en développement (§3.21) |
| `Q-8` validation hors développement | Les contrôles de poignée (génération) et de bornes faits au moment de l'enregistrement restent actifs ; les couches de validation des API et le vérificateur strict sont éteints dans un jeu livré (§3.21) |
| `Q-9` ce que D3D12 et Vulkan garantissent de plus que Metal | Rien n'est garanti à l'appelant : une file logique repliée a le même sens ; ce qui change est la vitesse, mesurée (§3.9, table des chemins) |
| `Q-10` actions de chargement et de stockage suffisent-elles pour la tuile ? | **Non** (§3.2 P-5 : la tuile ne survit pas d'une passe à l'autre) : il faut des **phases d'une même passe** qui relisent la tuile, et des cibles sans mémoire ; la machine de mesure est traitée comme un GPU à tuiles, par capacité lue (§3.16) |
| `Q-11` éviter la copie du tas à chaque mise à jour | Une case n'est réécrite que libre (rendue au compteur) ; on écrit directement dans la table visible du GPU, sans copie (§3.7) |
| `Q-12` références non retenues dans les command buffers Metal | Metal 4 ne retient jamais (§3.2) : la sûreté vient du retrait au compteur, dont la preuve est dans la crate-frontière (§3.12, §10). Metal 3 : command buffers **à références retenues** (amendement [`006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1`](amendements/006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1.md)), parce que la valeur atteinte précède la fin du command buffer, jusqu'à laquelle Metal 3 exige que ses objets vivent ; le retrait au compteur reste la preuve pour tout le reste |

### Ce que les trois autres specs demandent à cette couche

| Exigence ou question | Prise en compte |
|----------------------|-----------------|
| `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` `EX-4` alias sur Metal | §3.8 : tas de placement Metal, coupures d'alias |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` `EX-11` détection d'accès non déclaré en enregistrement parallèle | §3.9 : le vérificateur juge les bandes à la soumission, après l'enregistrement parallèle |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` `EX-12` modèle qui reflète Metal sans calcul d'états inutiles | §3.9 : en production, aucun état déduit ; la couche ne garde que la disposition des images là où l'API en a et l'enregistrement d'accès qui vérifie les coupures déclarées (DEC-241, écart partiel du §13.1) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` `EX-13` rien ne dépend de l'asynchrone | §3.9 : les files repliées |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` `Q-4`, `Q-10` placement sur les tas Metal | §3.8, §3.2 (placement heap Apple2, placement sparse Apple8) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` `Q-5` fusion et asynchrone exclusifs ? | La couche n'impose aucune exclusion : une passe fusionnée reste sur une file, l'asynchrone se décide par paire mesurée (B-GPU-3, B-GPU-4) ; la décision est à `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` `EX-6`, `EX-14` création hors des fils critiques, politique d'un pipeline non prêt | §3.14 |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` `EX-15` invalidation du cache détectée | §3.14 : identité du pilote, du système et du GPU fournie par la couche (`DriverIdentity`) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` `EX-16`, `Q-9` table des capacités par classe de plateforme, un seul mode bindless | §3.5, §3.6, §3.7 (un mode, une réalisation par API ; le tier « liaison bornée » ne sert qu'au chemin WebGPU) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` `Q-5`, `Q-6`, `Q-10` mise à jour du pilote, archive Metal, pipelines gardés | §3.14 et §3.2 (P-10) |
| `presentation-et-latence.md` `EX-5`, `Q-7` aucune attente de présentation sans délai | §3.20 : acquisition à délai borné, ou sans attente là où l'API l'offre |
| `presentation-et-latence.md` `EX-15` image perdue comptée | §3.20 : la surface compte les acquisitions manquées et les présentations jetées |
| `presentation-et-latence.md` `Q-4` horloge d'affichage | §3.20 : heure de présentation rapportée par chaque API, reliée à l'horloge monotone ; §3.21 : horloge GPU étalonnée |

### Ce que le brief et les études verrouillées imposent ici

Chaque ligne de la table « Études d'entrée obligatoires » du brief a sa réponse au §8
(« Techniques appliquées ») ; les décisions DEC-142, DEC-148, DEC-155 à DEC-158, DEC-173,
DEC-174, DEC-182, DEC-184, DEC-207 et DEC-215 sont reprises là où elles s'appliquent.


## 3. Architecture
[03-01-p1-3-architecture.md](002-gpu-architecture.md)
### 3.1 Vue d'ensemble
[03-01-p1-3-architecture.md](002-gpu-architecture.md)
### 3.2 Ce que la documentation des plateformes établit (étape 2 du déroulé)
[03-01-p1-3-architecture.md](002-gpu-architecture.md)
### 3.3 Module au choix ou socle (DEC-101)
[03-01-p1-3-architecture.md](002-gpu-architecture.md)
### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)
[03-01-p1-3-architecture.md](002-gpu-architecture.md)
### 3.5 Table des chemins (DEC-142, DEC-148, T-EFX-28)
[03-01-p1-3-architecture.md](002-gpu-architecture.md)
### 3.6 Appareils, adaptateurs, capacités, faits
[03-01-p1-3-architecture.md](002-gpu-architecture.md)
### 3.7 Le modèle de liaison unique (T-GPU-1, R1, EX-6, Q-4, Q-11)
[03-01-p1-3-architecture.md](002-gpu-architecture.md)
### 3.8 Mémoire GPU : genres, tas, sous-allocation, alias, mémoire séparée
[03-02-p1-3-8-memoire-gpu-genres-tas-sous-allo.md](004-gpu-memoire-gpu-genres-tas-sous-allo.md)
### 3.9 Files, compteurs, coupures de synchronisation (T-GPU-3, T-GPU-9, R2, R3, EX-4, EX-5, EX-15)
[03-02-p1-3-8-memoire-gpu-genres-tas-sous-allo.md](004-gpu-memoire-gpu-genres-tas-sous-allo.md)
### 3.10 Bandes de commandes : enregistrer, encoder, garder (EX-2, Q-1, Q-2, RHI-F1, RHI-F3, RHI-F7)
[03-03-3-10-bandes-de-commandes-enregistrer-e.md](006-gpu-bandes-de-commandes-enregistrer-e.md)
### 3.11 Soumission, fil de veille, attentes bornées (EX-1, EX-18, RHI-F4, RHI-F9, RHI-F20)
[03-04-p1-3-11-soumission-fil-de-veille-attent.md](007-gpu-soumission-fil-de-veille-attent.md)
### 3.12 Durée de vie : rendre après le compteur (EX-3, Q-12, RHI-F12, RHI-F16, CL-14)
[03-04-p1-3-11-soumission-fil-de-veille-attent.md](007-gpu-soumission-fil-de-veille-attent.md)
### 3.13 Lectures GPU vers processeur (EX-8, T-GPU-6, RHI-F4, CL-13)
[03-05-p1-3-13-lectures-gpu-vers-processeur-ex.md](009-gpu-lectures-gpu-vers-processeur-ex.md)
### 3.14 Pipelines natifs (EX-7, EX-14, D6, C-3, RHI-F10)
[03-05-p1-3-13-lectures-gpu-vers-processeur-ex.md](009-gpu-lectures-gpu-vers-processeur-ex.md)
### 3.15 Pilotage par le GPU, mesh, noyaux communs (D7, T-GPU-11, T-GPU-12, EX-12, T-EFX-1)
[03-05-p1-3-13-lectures-gpu-vers-processeur-ex.md](009-gpu-lectures-gpu-vers-processeur-ex.md)
### 3.16 Mémoire de tuile (T-GPU-8, Q-10, P-4, P-5, RHI-F21)
[03-05-p1-3-13-lectures-gpu-vers-processeur-ex.md](009-gpu-lectures-gpu-vers-processeur-ex.md)
### 3.17 Éparse, retour d'échantillonnage, lecture directe vers la carte (T-IO-8, T-IO-9)
[03-05-p1-3-13-lectures-gpu-vers-processeur-ex.md](009-gpu-lectures-gpu-vers-processeur-ex.md)
### 3.18 Rayons (T-GPU-17, P-11)
[03-05-p1-3-13-lectures-gpu-vers-processeur-ex.md](009-gpu-lectures-gpu-vers-processeur-ex.md)
### 3.19 Plusieurs GPU, allocations exportables, surfaces partagées entre processus (T-GPU-15, T-EDI-1, R8)
[03-05-p1-3-13-lectures-gpu-vers-processeur-ex.md](009-gpu-lectures-gpu-vers-processeur-ex.md)
### 3.20 Surfaces de présentation : la part de la carte graphique (Q-6, CL-5, EX-5, EX-15)
[03-06-p1-3-20-surfaces-de-presentation-la-par.md](011-gpu-surfaces-de-presentation-la-par.md)
### 3.21 Temps GPU, marqueurs, diagnostic en trois étages, appareil perdu (T-GPU-16, T-GPU-7, T-EFX-24, EX-10, EX-11, EX-17, Q-7, Q-8)
[03-07-3-21-temps-gpu-marqueurs-diagnostic-en.md](015-gpu-temps-gpu-marqueurs-diagnostic-en.md)
### 3.22 Le répartiteur processeur et carte graphique (module `offload`, DEC-173, DEC-174)
[03-07-3-21-temps-gpu-marqueurs-diagnostic-en.md](015-gpu-temps-gpu-marqueurs-diagnostic-en.md)
### 3.23 L'interface d'un backend, la console (DEC-148 point 4)
[03-07-3-21-temps-gpu-marqueurs-diagnostic-en.md](015-gpu-temps-gpu-marqueurs-diagnostic-en.md)
### 3.24 Le contrat d'une réalisation WebGPU (chemin 2 de l'export, T-WEB-12 à T-WEB-14)
[03-07-3-21-temps-gpu-marqueurs-diagnostic-en.md](015-gpu-temps-gpu-marqueurs-diagnostic-en.md)
## 4. API publique
[04-01-4-api-publique.md](016-gpu-api-publique.md)
## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| ouverture de l'appareil, lecture des capacités, création des tables, tas, anneaux, fil de veille | tâche de préparation du module (`prepare`, bande `Deferred`), puis `install` (nœud S3 du lot de service) | au démarrage et à la réouverture | aucune avec l'image |
| création, retrait et rendu d'objets natifs | création : tâches de fond ; retrait : le fil qui détruit ; rendu : point de service | hors image | file de retrait sans verrou ; cases par file sans verrou ; table des objets natifs de la frontière sans verrou (§10, invariant 5) ; les informations d'une case et les blocs des tas sous un verrou court chacun, pris à la création, au rendu et dans les commandes, jamais pendant l'enregistrement ni l'encodage ; les points de service, un à la fois, sans jamais s'attendre (§6 ; amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 194) |
| création de pipelines | tâches de fond (`Deferred`) ; file de qualité de service du compilateur de Metal 4 | au chargement | état atomique du pipeline |
| enregistrement des bandes | workers de frame, une tâche par passe ou par lot de passes (render graph) | dans le lot d'image | aucune : chaque tâche possède sa bande |
| encodage natif des bandes | workers de frame, nœud parallèle `NativeEncodeTask` (blocs équilibrés, §3.10) | dans le lot d'image, après l'enregistrement | réservoirs natifs par worker (`WorkerLocal`) *(précisé le 2026-12-02, amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 218 ; écrit par l'architecte, validé par DEC-233 après sa conformité : une réserve d'image par part du nœud, par file native et par région d'image, choisie par la région de l'image et par le rang de la part qu'`encode` reçoit (retouché le 2026-12-02 après la troisième conformité de ces retouches, m1, écrit par l'architecte, validé par DEC-233 après sa conformité), sans `WorkerLocal` ; la cellule et l'appel qui fait prendre les réserves au début de l'image se tranchent avant le code de `metal-L1`)* |
| vérification stricte (développement) | nœud exclusif, avant la soumission | dans le lot d'image | sérielle par nature (ordre des files) |
| soumission | nœud exclusif `SubmitTask` | fin du lot d'image | jeton de soumission par file native (atomique) |
| veille des compteurs, détection de panne | fil `t3dd-gpu-watch-<n>` (un par appareil, `Sleeping`) | quand une valeur armée est atteinte ou une échéance de panne passe | atomiques ; `WakeHandle::wake` |
| rendu des objets retirés, lecture des horodatages, budget mémoire | point de service (lot de service) | entre deux lots | entrée possédée du lot |
| acquisition et présentation | le fil que `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` choisit | au dernier moment | jeton de soumission |
| répartiteur (`offload`) | nœud du lot de service | au point de service | — |

**Place dans le recouvrement des étages (D3).** Pendant que la piste calcule les pas de
l'image N+1 et que le lot d'image prépare et enregistre l'image N, le GPU exécute l'image N-1 :
la couche n'ajoute **aucune** attente entre ces étages. La borne d'images en vol est tenue par
la présentation à partir des compteurs (`completed`) : le conducteur ne lance pas l'image
N+2 tant que le compteur de N n'est pas atteint, et il est réveillé par le fil de veille quand
il l'est (`arm_wake`). La couche ne se sert pas du port de fin des lots de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` : la
capacité de ce port ne change pas (réponse à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §6).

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
| morceaux de bandes | réservoir de l'appareil, `gpu.tape.chunks` morceaux de `gpu.tape.chunk_bytes`, réservés à l'ouverture (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) lignes 205 et 209, accordé en place le 2026-12-01, validé par DEC-233 : 19,25 Mio aux défauts ; des segments de plus au point de service, jusqu'à `gpu.tape.max_growth_factor` fois *(porté en place le 2026-12-03 depuis le amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 224, validée ; le report écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité, ses écarts versés)* et sous `gpu.tape.reservoir_max_bytes` (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 224), gardés jusqu'à la fermeture ; la file des libres réservée à sa borne de croissance) ; file de morceaux libres `BoundedQueue` | une bande ; gardée tant que la passe est inchangée | une prise et un rendu atomiques par morceau ; **aucune allocation** |
| anneau d'envoi | région `Upload` ou `DeviceVisible` par image en vol | jusqu'au compteur de l'image | par tranche, ses octets exacts, trois écritures et trois lectures atomiques (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), lignes 135 et 162) |
| anneaux de lecture | cases `Readback` réservées à leur création ; sous Metal, chaque anneau est un objet de la table, créé hors image par `create_readback_ring` (`002-boucle-d-image` A5, ligne 5) | jusqu'à la lecture ; l'anneau, jusqu'à ce que ses cases soient libres | aucune allocation |
| table de liaison de la frontière Metal | 20 octets par case, en trois tableaux réservés à l'ouverture (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md), ligne 2) | l'appareil | aucune allocation |
| réservoirs de réserves de la frontière Metal | une `ArrayQueue` par réservoir, réservée à sa création (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md), ligne 3) | l'appareil | une prise et un rendu atomiques ; aucune allocation |
| tables de liaison | une allocation GPU à l'ouverture ; file de cases libres réservée | appareil | écriture de descripteur hors image ou au point de service |
| métadonnées des tas | `Pool` par tas, réservé à sa création ; les listes libres d'un numéro de bloc (`Lists`, environ 4,2 Kio aujourd'hui) sont allouées la première fois qu'un bloc de ce numéro s'ouvre, hors du verrou, à côté de la création du tas par l'API, et gardées pour la vie de l'appareil (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 167) | tas | allocation et libération en temps constant, sans tas du processeur ; les listes d'un numéro de bloc, une seule fois par numéro, jamais sur le chemin d'une image (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 167) |
| poignées | `Pool` par genre d'objet (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), taille réglée par `gpu.objects.*` | jusqu'au rendu | lecture de génération |
| réserves de fond et de secours | `gpu.pools.background` et `gpu.pools.spare` réserves créées à l'ouverture, files de réserves libres sans verrou | le temps d'un lot de fond, ou d'une image | une prise atomique par lot de fond ou par réserve occupée ; réservoir vide : refus, croissance au point de service suivant (§3.10) |
| réserves des formes gardées (Vulkan, Direct3D 12) | `gpu.kept.pools` réserves de command buffers ou allocateurs, créés à l'ouverture, file de réserves libres sans verrou | tant que la forme gardée vit ; remises à zéro à son rendu | une prise atomique quand une bande devient gardée |
| anneau de relevés des époques (frontière) | tableau réservé à l'ouverture, `gpu.epoch.snapshots` entrées d'une valeur de 64 bits par file native | jusqu'à ce que le GPU atteigne le relevé | une écriture par point de service |
| table des objets natifs (frontière) | tableau de cases réservé à l'ouverture pour `gpu.objects.*` objets (Metal, Direct3D 12 : une case `ArcSwapOption` et un `Arc` par objet, alloué à sa création ; Vulkan : un `AtomicU64`), pile de cases libres sans verrou, deux compteurs d'époque (§10, invariant 5) | jusqu'au rendu accepté | une lecture de case par objet nommé ; par lot encodé ou resoumis, une ouverture (un ajout et deux lectures atomiques) et une fermeture (un retrait) du jeton d'époque ; par case de lecture, un mot d'état changé par comparaison et échange |
| lots natifs gardés (Metal : tampons indirects) | Vulkan, Direct3D 12 : le command buffer de l'image, gardé ; Metal : tampon indirect créé et encodé **sur une tâche de fond** quand la bande devient gardée (jamais dans l'image ; d'ici là, la bande est réencodée) ; liste des objets nommés en direct, bornée par la bande | tant que la bande est gardée | une lecture atomique du compteur de retraits par resoumission |
| file de retrait | anneau réservé, `gpu.retire.capacity` demandes | jusqu'au compteur | une poussée par destruction |
| tampon à plages (`RangeBuffer`) | la copie processeur de ses octets (ligne 104), un `DirectBuffer` du socle pris sous le compte de sa description, avant le tampon de la carte *(amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 236 ; écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité, ses écarts versés)*, et, par plage, 72 octets pour l'envoi (deux zones par nœud : celle qui part et la zone neuve, amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 178) et ses deux nœuds du sous-allocateur, réservés à sa création (ligne 166) | jusqu'à son `destroy` réussi, qui les rend tout de suite (ligne 173) | aucune allocation ; par écriture, un test d'état et deux `min`/`max` sans branche |
| réservoirs natifs par worker | `WorkerLocal` (ordonnanceur), un par worker et par image en vol *(précisé le 2026-12-02, `002-boucle-d-image` A10 ligne 218 ; écrit par l'architecte, validé par DEC-233 après sa conformité : un par part du nœud d'encodage, par file native et par région d'image, `gpu.pools.max_per_queue` cases par file et par région, réservées à l'ouverture par la réalisation, sans `WorkerLocal`)* | appareil | remis à zéro au compteur |
| anneau de marqueurs | un petit tampon `Readback` par image en vol (`gpu.diag.marker_slots` passes) | appareil | écrit par le GPU |
| vérificateur strict (développement) | tables par sous-ressource, réservées pour `gpu.validate.max_subresources` | appareil | développement seulement ; hors de la fenêtre de C-2 en développement, présent dans le test C-2 d'un hôte de développement avec le réglage éteint |
| rapports de panne | tas, après la panne | — | jamais en régime |

**Budget en régime établi : 0 allocation du tas** (C-2), y compris pour l'enregistrement,
l'encodage natif, la soumission, la veille, les lectures et le rendu des objets retirés ; 0 verrou
pendant l'enregistrement, l'encodage natif et la soumission ; aucune entrée-sortie. Hors de ces
chemins, `t3dd_gpu` prend trois verrous, aucun dans l'enregistrement ni l'encodage (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md)
ligne 194) : le verrou des informations d'une case (à la création, au rendu au point de service, dans
les commandes ; ligne 102), le verrou des blocs des tas (à la création d'une ressource placée, à son
rendu, par `trim`, dans les commandes ; lignes 167, 170 (c), 174), et l'exclusion des points de
service, prise par `try_lock`, qui ne fait jamais attendre (ligne 170 (d)). Sous la seule option
`reference-backend`, jamais dans un jeu livré, le backend de référence, qui refait sur le processeur le
travail de la carte pour les essais, prend ses propres verrous, chacun sur une seule case (le contenu d'un
objet, la case d'un lot, celle d'une forme gardée, la case et la place d'une lecture, la marque et les
octets de l'anneau d'envoi), toujours dans le même ordre, y compris pendant l'enregistrement, l'encodage
et la soumission (lignes 105, 110 et 194 ; amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 237) ; « 0 verrou » vaut pour chaque
réalisation de la carte *(amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 237 ; écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité, ses écarts versés)*. Les seules allocations sont à l'ouverture, au chargement, à la première ouverture d'un numéro de bloc (ligne « métadonnées des tas »), à la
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
| D5 | non | Sans objet : la couche n'a pas de réflexion ; ses types de commandes passent par la réflexion à la compilation de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | — |
| D6 | oui | Création des pipelines au chargement, sur des tâches de fond ; un pipeline non prêt est refusé à l'enregistrement, jamais attendu ; compteur « créés après le chargement » | C-3 : test bloquant `no_pipeline_created_after_load` ; `bench/pipelines-chargement` |
| D7 | oui | L'opération de base est le lot de dessins indirect à compte GPU, présent sur les trois API, Metal compris ; niveaux 2 et 3 là où le matériel les porte | B-GPU-6 ; test de conformité `indirect_batch_count_from_gpu` sur chaque backend |
| D8 | oui | Coupures émises par le render graph ; la couche ne garde, par ressource, que la disposition des images qui en changent et le dernier accès déclaré (le contrôle des accès déclarés, DEC-241, §3.9) ; une coupure manquante entre accès déclarés est refusée en production sur chaque backend, Metal compris, et le vérificateur strict juge le reste en développement ; alias par placement sur les trois API | tests `missing_cut_is_refused_in_production`, `verifier_refuses_missing_cut_on_every_backend` ; B-GPU-2, B-GPU-5 |
| D9 | non | Sans objet : aucun script | — |
| D10 | oui, en partie | Pipelines créés en tâches de fond, cache natif ouvert ; la recompilation à chaud est à `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (T-EDI-11) : la couche garde l'ancien pipeline actif tant que le nouveau n'est pas `Ready` | test `old_pipeline_stays_until_new_is_ready` |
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
| T-GPU-5 cache de pipelines sur disque | MUST | pour sa part | §3.14 : cache natif et identité ; inventaire et fichiers à `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` | à mesurer ici (`bench/pipelines-chargement`, archives Metal) |
| T-GPU-6 lectures toujours asynchrones | SHOULD | oui, dès la première version | §3.13 | vérifié par l'essai `readback_never_waits` ; c'est une propriété, rien à chiffrer |
| T-GPU-7 RenderDoc, PIX, outils des fabricants | SHOULD | oui | §3.21 : captures et crochets chargés s'ils sont présents | adapté : capture Metal vérifiée ici par `gpu.capture.export` dans l'étape `gpu-metal` ; le reste conçu sans être mesuré |
| T-GPU-8 architecture à tuiles | MUST (GPU à tuiles) | pour sa part | §3.16 : capacité lue, cibles sans mémoire, passes à phases ; fusion à `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` | à mesurer ici (B-GPU-4) |
| T-GPU-9 pas de suivi d'état par ressource en production | MUST | oui, **avec un écart partiel déclaré** (§13.1) | §3.9 : coupures, vérificateur strict en développement ; deux exceptions, gardées en production par la frontière pour la sûreté : la chaîne des dispositions des images qui en changent (une lecture, une comparaison, une écriture par sous-ressource et par coupure `Layout` ou `Handoff`), et le dernier accès déclaré de chaque ressource (contrôle des accès déclarés, DEC-241 : une lecture, au plus quatre comparaisons de masques, une écriture par ressource déclarée et par passe ; un test de bit par ressource nommée), en série à la soumission | à mesurer ici (B-GPU-2) ; le coût des deux dans `bench/gpu-soumission` |
| T-GPU-10 graphe compilé, alias sur trois API, fusion | MUST | pour sa part | §3.8 placement et alias ; §3.16 phases | à mesurer ici (B-GPU-4, B-GPU-5) |
| T-GPU-11 pilotage niveau 1 partout | MUST | oui | §3.15 : lot de dessins indirect à compte GPU ; Metal par tampon indirect encodé par le GPU | à mesurer ici, Metal 4 et Metal 3 (B-GPU-6) |
| T-GPU-12 niveaux 2 et 3 | SHOULD | oui | §3.15 ; niveau 3 en module éteint (`gpu_work_graphs`) | niveau 2 Metal : à mesurer ici (B-GPU-6, partie niveau 2) ; niveau 3 conçu sans être mesuré |
| T-GPU-13 Slang, inventaire, pipelines en morceaux | MUST | pour sa part | §3.14 : objets et capacités ; le reste à `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` | — |
| T-GPU-14 Rust-GPU, convertisseurs comme outils | SHOULD | non (pas ici) | à `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` ; la couche ne lit que les artefacts | — |
| T-GPU-15 un appareil par GPU, ressources et compteurs partagés | SHOULD | oui (API) | §3.19 ; usage écrit, module éteint | conçu sans être mesuré, bloqué sans second GPU (B-GPU-10) |
| T-GPU-16 débogage en trois étages, rapports locaux | MUST | oui | §3.21 | à mesurer ici (B-GPU-11) ; rattachement à la passe vérifié par `provoked_fault_names_the_pass` (référence, Direct3D 12) et `paused_pass_is_named_by_markers` (chaque API réelle) |
| T-GPU-17 structures d'accélération, capacités de rayons séparées, passes rayons et mesh séparées sur Metal | SHOULD | oui (couche) | §3.18 | capacités lues ; usage P3c, P10 : conçu sans être mesuré en P2 |
| T-LAT-1 présentation à faible latence | MUST | pour sa part | §3.20 : modes et horodatages annoncés par chaque API ; choix à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | à mesurer ici par `bench/latence` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) ; la couche fournit horodatages et comptes |
| T-LAT-2 au plus deux images en vol | MUST | pour sa part | §3.11 : compteurs et réveil ; la borne et le choix 1 ou 2 à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; les anneaux sont dimensionnés par `gpu.images_in_flight_capacity` | à mesurer ici par `bench/pacing` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) ; essai `no_gpu_wait_on_frame_threads` |
| T-LAT-3 entrées lues au plus tard, présentation tardive de la caméra | MUST | pour sa part | la caméra tardive est un petit tampon que le GPU lit à l'exécution : un tampon `DeviceVisible` écrit juste avant la soumission (§3.8) ; le reste à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | à mesurer ici par `bench/latence` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) |
| T-LAT-4 limiteur précis | MUST | non (pas ici) | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | — |
| T-LAT-5 Reflex, Anti-Lag 2 par le pilote | MUST | pour sa part | les marqueurs de rythme de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` restent à la présentation ; la couche expose les extensions de faible latence des pilotes Vulkan et la bibliothèque chargée de D3D12 comme capacités (DEC-156), et leurs marqueurs par la fonction F31 de la frontière, écrite ici et branchée par `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | conçu sans être mesuré (aucun équivalent Apple) |
| T-LAT-6 aucune compilation, allocation ou entrée-sortie bloquante dans une image | MUST | oui | §3.11, §3.13, §3.14, §6 | vérifié par les essais de C-2 et C-3 (`tape_records_without_allocation`, `no_pipeline_created_after_load`) |
| T-LAT-8, T-LAT-9 pilote de rythme sur l'heure d'affichage, attendre le système | MUST | pour sa part | §3.20 : horodatages de présentation par API, ramenés à l'horloge monotone ; horloge GPU étalonnée (§3.21) | à mesurer ici par `bench/pacing` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) |
| T-LAT-12 HDR par profil | SHOULD | pour sa part | §3.20 : formats et espaces annoncés | vérifié ici à l'écran par `examples/p2-fenetre` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) ; rien à chiffrer |
| T-LAT-13 interface unique de mode basse latence | MUST | pour sa part | capacités des pilotes (DEC-156), le reste à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | conçu sans être mesuré |
| T-LAT-14 reprojection de rotation tardive | SHOULD | pour sa part | la passe finale composée dans l'image acquise (§3.20) est l'endroit où elle s'insère ; elle est à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | — |
| T-LAT-15, T-LAT-16 images rendues contre affichées, mesure de latence | MUST | pour sa part | comptes de la surface, horodatages (§3.20) | à mesurer ici par `bench/latence` et `bench/pacing` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) |
| T-CPU-17, T-CPU-21 attente précise, `follow_sim` | SHOULD | non (pas ici) | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | — |
| T-RND-1, T-RND-2 rendu piloté par le GPU, mesh | MUST (P3) | préparées | §3.15 : lot indirect, mesh et ses limites lues | mesh direct : à mesurer ici en P3 (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`) ; indirect bloqué ici (Apple8) |
| T-RND-45 multiplication matricielle par capacité | SHOULD | oui (capacités) | §3.5 : produit scalaire empaqueté, matrices coopératives, tenseurs Metal 4 lus | capacités lues ; conçu sans être mesuré en P2 |
| T-IO-8 interface de lecture unique, côté carte | MUST | pour sa part | §3.17 : `FileToGpu` ; l'interface unique est à `t3dd_io` (P4) | file d'entrée-sortie Metal en P4 ; conçu sans être mesuré en P2 |
| T-IO-9 éparse et retour d'échantillonnage | MUST | oui (capacités) | §3.17 | capacités lues ; conçu sans être mesuré en P2 |
| T-PHY-9 détection des capacités de calcul, deux chemins, tâches de calcul partagées | MUST | oui | §3.22 : `GpuJob`, file de fond ; capacités de calcul dans la table des chemins | à mesurer ici (`bench/offload`, tranches sur Metal) |
| T-ANI-11 file de calcul de fond, tampons persistants par plages | MUST | oui | §3.8 `RangeBuffer`, §3.9 file `Background` | à mesurer ici (`bench/offload`) ; plages inchangées sans envoi : essai `range_buffer_sends_only_changes` |
| T-AUD-9 travaux GPU de fond, mémoire unifiée et séparée | SHOULD | oui | §3.22 ; fait `gpu.unified_memory` | unifiée : à mesurer ici (`bench/offload`) ; séparée conçue sans être mesurée |
| T-EFX-1 indirect partout, arguments écrits par le GPU, tri stable par indice de naissance | MUST | oui | §3.15 : lot indirect, lancement indirect, noyaux communs (`t3dd_gpu_kernels`) | à mesurer ici après `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (B-GPU-6 pour le lot indirect) ; noyaux vérifiés par leur conformité au processeur |
| T-EFX-24 horodatages GPU par effet | MUST | oui | §3.21 : portées de temps étiquetées | vérifié ici par `timestamp_heap_returns_values` ; coût à mesurer ici (B-GPU-11) |
| T-EFX-28 table capacité, chemin, repli, état | MUST | oui | §3.5 ; lisible par `gpu.capability.list` | vérifié par l'essai `capability_paths_follow_profiles` (une table ne se mesure pas) |
| T-EFX-29 calcul de fond à basse priorité | SHOULD | oui | §3.9, §3.22 | adapté : tranches sur Metal |
| T-XR-1, T-XR-2 module `xr`, vues au pluriel, chemin visionOS | MUST | pour sa part | §3.20 : surfaces faites des images d'un runtime ; vues multiples (§3.5) ; ouverture de l'appareil sous les contraintes du runtime (`DeviceOptions` : extensions demandées, adaptateur imposé, K8) ; le module est à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; **`002-boucle-d-image` A7** : la liaison d'OpenXR dans les crates-frontière de Vulkan et de Direct3D 12 (F33, P196 à P200, DEC-251), bloquée jusqu'à la lecture de ses lignes ; visionOS au plancher de Metal (DEC-252), dont la surface d'une fenêtre est celle d'UIKit ; **retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)** : la part de cette couche dans l'espace immersif de visionOS, les textures des services de composition, est écrite dans la frontière Metal (F34, P204 à P206, `non vérifiée`, bloquée par son nom ; lot `metal-pont-xr`, après la porte de P1), DEC-251 appliquée par analogie ; la scène qui donne la couche, et la boucle des heures, restent à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | conçu sans être mesuré (sans casque) |
| T-XR-3 multivue | MUST (P3) | préparée | §3.5 capacités | capacité lue (Apple6 : amplification) |
| T-XR-4 rendu fovéal par le matériel (densité de fragments, cadence de rastérisation variable) | SHOULD (P3, P2) | pour sa part | §3.5, ligne `[variable_rate]` : capacité lue et forçable sur les trois API ; usage à `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (P3), sans suivi du regard (T-NON-21) | conçu sans être mesuré en P2 |
| T-XR-5, T-XR-7 reprojection de rotation tardive, latence d'un casque | SHOULD | pour sa part | la passe finale composée dans l'image acquise (§3.20) est l'endroit où la reprojection s'insère ; horodatages de soumission et de présentation fournis (§3.20, §3.21) ; le reste à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | conçu sans être mesuré (sans casque) |
| T-XR-6 regard et mains jamais journalisés | MUST | sans objet ici | la couche ne voit pas ces données | — |
| T-UI-7, T-UI-9 accessibilité, HDR et blanc de papier de l'interface | MUST | pour sa part | formats et espaces de la surface (§3.20) | vérifié ici à l'écran par `examples/p2-fenetre` ; rien à chiffrer en P2 |
| T-JEU-11, T-JEU-13 entrées | MUST, SHOULD | non (pas ici) | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | — |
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
| Distribution de shaders précompilés de Windows (*Advanced Shader Delivery*), reprise de l'étude GPU | Microsoft, annonce de la GDC du 12 mars 2026 et disponibilité sur tous les fabricants le 21 octobre 2026 : https://devblogs.microsoft.com/directx/advanced-shader-delivery-whats-new-at-gdc-2026/ ; https://devblogs.microsoft.com/directx/advanced-shader-delivery-is-available-now-across-hardware (résultats de recherche, pages non ouvertes) | zéro compilation au premier lancement sous Windows | à `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` | — |
| Liaisons `jay-ash`, `tracel-ash` et `vulkanalia` à jour de Vulkan 1.4 | crates.io, consulté le 2026-11-27 : https://crates.io/crates/tracel-ash ; https://crates.io/crates/jay-ash ; https://crates.io/crates/vulkanalia | accès aux extensions de 2024 à 2026 | question 1 du §13.4 | — |

Sur la machine de mesure, ce qui sert C-10 : la mémoire de tuile (B-GPU-4), l'absence de suivi
du pilote (B-GPU-2), le coût processeur par image (Metal 4, bandes gardées). C-11 : sans effet
direct ; la couche garde toute la précision (formats flottants, HDR jusqu'à l'écran).

### Notions tirées de Trillion3D

`docs/regles/11-trillion3d.md` n'attribue aucune étude à `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` ; une lecture rapide du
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
[09-01-p1-9-surface-de-commande.md](017-gpu-surface-de-commande.md)
### Réglages
[09-01-p1-9-surface-de-commande.md](017-gpu-surface-de-commande.md)
### Dans l'éditeur
[09-01-p1-9-surface-de-commande.md](017-gpu-surface-de-commande.md)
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
| `objc2-quartz-core` | 0.3.2 | la couche de présentation Metal et son lien d'affichage seulement (options `CAMetalDisplayLink` et `CAFrameRateRange` en plus de celles de la couche, fiche docs.rs lue le 2026-11-28 ; amendement [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md), ligne 1 ; amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md), ligne 11 : toutes les options nommées, `std`, `CALayer`, `CAMetalLayer`, `objc2-metal`, `objc2-core-foundation`, `CAMetalDisplayLink`, `CAFrameRateRange`, `CAEDRMetadata` (métadonnées HDR de la couche), `CABase` (`CACurrentMediaTime`, P158) et `objc2-core-graphics` (l'espace de couleur, ligne 14) ; amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 11 : `CATransaction` (le cadre et l'échelle de la couche posés sans animation), qui ne prend que l'option `NSString` d'`objc2-foundation`, déjà prise : aucun paquet neuf) | Zlib OR Apache-2.0 OR MIT | idem | admise |
| `crossbeam-queue` (`002-boucle-d-image` A5, ligne 3) | 0.3.14 (la clé du workspace, prise par `t3dd_collections` ; `Cargo.lock` lu) | sans défaut, `std` | MIT OR Apache-2.0 | `crossbeam-utils` 0.8.23 (MIT OR Apache-2.0) ; déjà dans l'arbre, rien n'entre au `Cargo.lock` | admise ; dépendance de `t3dd_metal_bridge` (réservoirs de réserves, P183) ; poids : déjà compilée pour `t3dd_collections`, rien de plus |
| `objc2-app-kit` (`002-boucle-d-image` A5, ligne 9) | 0.3.2 (dans le cache de la machine) | sans défaut ; `std`, `NSResponder`, `NSView`, `NSGraphics`, `NSColorSpace`, `objc2-core-graphics`, `objc2-quartz-core` ; `NSScreen` pour les essais | Zlib OR Apache-2.0 OR MIT | avec ces options elle ne tire rien de neuf (`bitflags`, exigé par `NSView`, `objc2`, `objc2-foundation`, `objc2-core-foundation`, `objc2-quartz-core`, `objc2-core-graphics`) ; son option `objc2-quartz-core` ajoute à cette crate les options `CADisplayLink`, `CAMediaTiming`, `CAMediaTimingFunction`, `CAOpenGLLayer` ; **elle entre au `Cargo.lock`** | admise ; macOS seulement ; poids : 5,1 Mo de source dans le cache, dont seuls les fichiers des options prises se compilent ; temps de compilation non mesuré, relevé au lot ; sous iOS, iPadOS, tvOS et visionOS, `objc2-ui-kit` 0.3.2, ligne suivante (amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) |
| `objc2-ui-kit` (`002-boucle-d-image` A7) | 0.3.2 (téléchargement accordé par le mainteneur le 2026-11-29 et fait le même jour, 551 Ko, DEC-253 : la crate est dans le cache ; la relecture de conformité du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) y a relu son `Cargo.toml`, qui confirme tout ce que cette ligne en dit) | **sans défaut** (le défaut prend environ trois cents options) ; `UIResponder` (la classe mère, sans laquelle `UIView` n'est pas déclarée), `UIView`, `objc2-quartz-core` (la méthode `layer`, qui rend une `CALayer`) ; pas `std` (`std = ["alloc"]`, `alloc = []` : elle n'active aucune dépendance, et rien du chemin de `UIView` n'en dépend), pas `objc2-core-foundation` (`bounds` et `frame` de la vue ne servent pas : la frontière lit ceux de la couche) | Zlib OR Apache-2.0 OR MIT (crates.io, version 0.3.2 du 2025-10-04, lue le 2026-11-29) | ses dépendances obligatoires, `objc2` (option `std`) et `objc2-foundation` (option `alloc`), sont au `Cargo.lock` ; ses options prises n'activent que deux dépendances facultatives, `bitflags` (par `UIView`, option `std`) et `objc2-quartz-core` (avec `CADisplayLink`, `CAFrameRateRange`, `CALayer`, `CAMediaTiming`, `CATransform3D` et `objc2-core-foundation`), **toutes deux déjà au verrou** (`bitflags` 2.13.2, `objc2-quartz-core` 0.3.2) ; les options d'`objc2-foundation` qu'elles ajoutent (`NSArray`, `NSAttributedString`, `NSCoder`, `NSDate`, `NSDictionary`, `NSObject`, `NSSet`, `NSString`, `NSUndoManager`, `NSUserActivity`) et celles d'`objc2-quartz-core` (`CALayer` : `bitflags` ; `CADisplayLink` : `NSRunLoop`…) n'activent que `bitflags`, déjà là (`Cargo.toml` d'`objc2-foundation` et d'`objc2-quartz-core` 0.3.2, cache, lus) ; aucune des options prises ne nomme une dépendance par la forme faible (`dep?/option`), celle qui a fait écrire `objc2-io-surface` au verrou (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md), ligne 18 (c)) : **le seul paquet neuf au `Cargo.lock` est `objc2-ui-kit` 0.3.2** (constaté par Cargo : le `Cargo.lock` de `lot/P2-metal-pont-L1` au commit `7d37b357` ne gagne que ce paquet, et DEC-253 le dit vérifié avant et après) | admise ; iOS, iPadOS, tvOS, visionOS seulement (`cfg` de ces quatre systèmes) ; elle retire un `unsafe` de la crate (le message `layer`, P170) et la recherche de la classe par son nom ; poids : non relevé (rien dans le cache), temps de compilation relevé au lot |
| `openxr` (`002-boucle-d-image` A7, DEC-251) | 0.22.0 (crates.io, publiée le 2026-09-17, lue le 2026-11-29) | **sans défaut** (le défaut est `loaded`, le chargeur, qui est à `t3dd_openxr_bridge`) ; aucune option : les types de liaison de Vulkan (`openxr::Vulkan`) et de Direct3D 12 (`openxr::D3D12`, sous `cfg(windows)` dans la crate) ne demandent aucune option (`src/graphics/mod.rs`, lu) | MIT OR Apache-2.0 | `openxr-sys` 0.14.0 (MIT OR Apache-2.0 ; sans ses options `linked` et `static`, ni `cmake` ni `mint`), `libc` 0.2 (MIT OR Apache-2.0, déjà au verrou, 0.2.191) ; `libloading` 0.9 (ISC) seulement par l'option `loaded`, que prend `t3dd_openxr_bridge` | admise sous réserve de `cargo deny` au premier lot ; dépendance de `t3dd_vulkan_bridge` et de `t3dd_d3d12_bridge` sous leur option `xr` seulement, et de `t3dd_gpu_vulkan` et `t3dd_gpu_d3d12` sous la leur (types de leur API publique) ; deux paquets neufs au verrou avec `t3dd_openxr_bridge` (`openxr`, `openxr-sys`) ; poids non relevé ; **retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)** : les essais de `vulkan-pont-xr` et de `d3d12-pont-xr` qui ont besoin d'une instance prennent `openxr` en dépendance d'essai **avec** `loaded` (le chargeur, `libloading` 0.9, ISC, déjà admise pour `t3dd_openxr_bridge`), jamais dans le jeu livré : ces lots ne dépendent pas d'`openxr-pont-L1` |
| `objc2-compositor-services` (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) | 0.3.2 (crates.io, du 2025-10-04, lue le 2026-11-29 ; pas dans le cache : un téléchargement, à accorder au lot `metal-pont-xr`) | **sans défaut** (le défaut prend toutes les options) ; options au plus juste, à fixer par le lot sur ce qu'il appelle : `drawable`, `frame`, `frame_timing`, `layer_renderer`, `layer_renderer_configuration`, `view`, `objc2-metal` (manifeste `Cargo.toml.orig`, docs.rs, lu) | Zlib OR Apache-2.0 OR MIT | `objc2` (option `std`), et par ses options `objc2-metal` (options `MTL4CommandQueue`, `MTLCommandBuffer`, `MTLTexture`… de la même crate), `objc2-core-foundation`, `bitflags` : toutes déjà au verrou ; le seul paquet neuf attendu est elle-même (à constater par Cargo au lot) | admise sous réserve de `cargo deny` au lot ; `t3dd_metal_bridge` sous son option `xr`, visionOS et macOS seulement (`cfg`) ; poids non relevé |
| `objc2-core-graphics` (`002-boucle-d-image` A5, ligne 14) | 0.3.2 (dans le cache de la machine) | sans défaut ; `CGColorSpace` | Zlib OR Apache-2.0 OR MIT | ne tire que `objc2-core-foundation`, et `objc2` par l'option d'`objc2-quartz-core`, qui y ajoute `CGColor`, `CGContext`, `CGPath` ; **elle entre au `Cargo.lock`** ; l'option `objc2-core-graphics` d'`objc2-app-kit`, prise pour `NSColorSpace`, y ajoute `CGColor`, `CGColorSpace`, `CGContext`, `CGDirectDisplay`, `CGEventTypes`, `CGFont`, `CGImage`, `CGPath` et `objc2` (`objc2-app-kit` 0.3.2, `Cargo.toml`, lu) ; aucune crate de plus n'entre | admise ; poids : 920 Ko de source dans le cache ; temps non mesuré, relevé au lot |
| `dispatch2` (`002-boucle-d-image` A5, ligne 10) | 0.3.1 (au `Cargo.lock` de la branche du lot par la chaîne des liaisons ; pas encore sur `develop`) | sans défaut, `alloc` (`exec_async` met la fermeture en boîte ; `main` et `exec_async` ne sont sous aucune autre option, `src/queue.rs`, lu) | Zlib OR Apache-2.0 OR MIT | sans ses options par défaut, elle ne tire que `bitflags` ; `objc2` et `block2` sont facultatifs | admise ; dépendance directe de `t3dd_metal_bridge` (la fin d'une surface lâchée hors du fil principal) ; poids : 348 Ko de source, temps non mesuré |
| `objc2-metal` et `objc2-foundation`, options (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md), ligne 11) | 0.3.2 | `objc2-metal` : l'option `objc2-core-foundation` (les heures de `presentDrawable:atTime:` et `presentedTime`, P149) ; `objc2-foundation` : `NSGeometry`, `NSRunLoop`, `NSString`, `objc2-core-foundation` (déjà dans l'arbre par `objc2-metal`), et, pour les essais, `NSDate` ; `NSData`, `NSArray` et `NSBundle` ne sont pas pris, rien ne les nomme (amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md), ligne 149) | — | — | admises |
| `block2` (amendement 1 point 20) | 0.6.2 | défaut (`std`) | MIT | `objc2` 0.6.5 (MIT) ; la même version que celle que `objc2-metal` tire déjà : rien de neuf dans la chaîne | admise |
| liaisons Vulkan : `tracel-ash` (DEC-241) | `=0.39.5` | `loaded` (chargement de la bibliothèque Vulkan à l'exécution) | MIT OR Apache-2.0 | `libloading` 0.9.1 (ISC) | ISC est dans la liste ; admise |
| `windows` | 0.62.2 | `Win32_Graphics_Direct3D12`, `Win32_Graphics_Dxgi`, `Win32_Graphics_Direct3D`, `Win32_Foundation`, `Win32_System_Threading`, `Win32_Security` | MIT OR Apache-2.0 | `windows-core`, `windows-link`, `windows-result`, `windows-strings`, `windows-implement`, `windows-interface` (MIT OR Apache-2.0) ; leurs macros tirent `syn`, `quote`, `proc-macro2` (MIT OR Apache-2.0) et `unicode-ident` (MIT OR Apache-2.0, et Unicode-3.0) | toutes dans la liste ; admise |
| `raw-window-handle` | 0.6.2 | défaut | MIT OR Apache-2.0 OR Zlib | aucune | admise |
| `libtest-mimic` (`002-boucle-d-image` A55 ; dépendance d'essai seulement, jamais dans un build livré) | 0.8.2 | aucune option à elle ; elle allume `clap` avec ses options par défaut et `derive` | `MIT/Apache-2.0`, comme l'écrit son manifeste (MIT OR Apache-2.0) | `clap`, `clap_builder`, `clap_derive`, `clap_lex`, `anstream`, `anstyle`, `anstyle-parse`, `anstyle-query`, `anstyle-wincon`, `colorchoice`, `is_terminal_polyfill`, `once_cell_polyfill`, `utf8parse` (MIT OR Apache-2.0) ; `strsim`, `escape8259` (MIT) | admise (liste blanche, DEC-061) |
| `ed25519-compact` (vérification de la signature d'un paquet de shaders, §3.14, dans les trois crates-frontière) | 2.6.1 | vérification seule, sans génération de clés | MIT | chaîne à relire par `cargo deny` au premier lot | admise (MIT est dans la liste blanche de `deny.toml`) |
| `blake3` (empreintes des artefacts et du cache du pilote) | 1.8.7, **déjà** dans `[workspace.dependencies]` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §10) | celles de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : sans défaut, `std` | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | voir `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | admise ; aucune dépendance neuve |
| `png` (écriture des captures) | 0.18.1 | défaut | MIT OR Apache-2.0 | `bitflags`, `crc32fast`, `fdeflate`, `flate2` (MIT OR Apache-2.0), `miniz_oxide` (MIT OR Zlib OR Apache-2.0), `simd-adler32` (MIT), `adler2` (0BSD OR MIT OR Apache-2.0), `cfg-if` (MIT OR Apache-2.0) | toutes admises (0BSD n'est pas dans la liste, mais `adler2` offre MIT) ; admise |
| bibliothèques des systèmes (Metal, QuartzCore, Vulkan du pilote, Direct3D 12, DXGI) | celles du système | — | licences des systèmes, non liées statiquement | — | hors de `deny.toml` |
| SDK optionnels chargés à l'exécution s'ils sont présents (DirectStorage, débogueur de plantage de NVIDIA, PIX, RenderDoc) | — | jamais liés, jamais requis | licences propres, **à lire avant tout chargement** (DEC-156, DEC-158) | — | demande au mainteneur au lot qui les charge |

**La règle « Ajouter ou changer une dépendance »** (`docs/regles/04-stack-imposee.md`), tenue pour
les quatre dépendances directes neuves de `t3dd_metal_bridge` (`002-boucle-d-image` A5, lignes 3, 9, 10, 14) :
le besoin, la version, la licence et le poids sont aux lignes ci-dessus ; les licences et leurs
chaînes sont de la liste blanche de `deny.toml` (lue) ; les lignes à ajouter au
`[workspace.dependencies]` du `Cargo.toml` racine, écrites par le lot (fichier accordé par la règle
de partage du §14) : `objc2-app-kit = { version = "0.3.2", default-features = false }`,
`objc2-core-graphics = { version = "0.3.2", default-features = false }`,
`dispatch2 = { version = "0.3.1", default-features = false }` (la crate prend l'option `alloc`) (`crossbeam-queue` y est déjà), et, par le amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), `objc2-ui-kit = { version = "0.3.2", default-features = false }` (la crate-frontière Metal prend ses trois options sous le `cfg` d'iOS, de tvOS et de visionOS ; ligne écrite par `metal-pont-L1`, après le téléchargement accordé) et `openxr = { version = "0.22.0", default-features = false }` (ligne écrite par le premier des lots `vulkan-pont-xr` et `d3d12-pont-xr`, ou par `openxr-pont-L1` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, qui y ajoute `loaded` dans sa crate), et, par les retouches de `002-boucle-d-image` A7, `objc2-compositor-services = { version = "0.3.2", default-features = false }` (ligne écrite par `metal-pont-xr`, après son téléchargement accordé),
chaque crate les héritant par `workspace = true` avec ses options ; **la carte des crates**,
`docs/regles/16-decoupage-en-crates.md`, est produite par `dev.crate_map.generate` et jamais écrite à la main :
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
| `raw-window-handle` 0.6.2 | aucune dépendance | nos propres types de poignées par plateforme | c'est la forme commune des poignées de fenêtre de l'écosystème : la fenêtre de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` la donne sans conversion, et toute bibliothèque de fenêtre la parle ; nos types ne feraient que la recopier |
| `png` 0.18.1 (écriture des captures) | huit petites crates de compression et de sommes de contrôle (table ci-dessus) | `image` (beaucoup plus lourde : tous les formats) ; écrire nous-mêmes un PNG (il faut la compression de flux, donc la même chaîne) ; un format sans compression (fichier bien plus gros, mal lu par les outils) | la plus petite qui écrit un fichier que tout outil lit ; elle n'est tirée que par la commande de capture, dans `t3dd_gpu` |
| `arc-swap` 1.9.5 (MIT OR Apache-2.0 ; amendement [`001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4.md), ligne 25), dans `t3dd_metal_bridge` et `t3dd_d3d12_bridge` | une seule dépendance obligatoire, `rustversion` (sa licence et sa chaîne sont à relire par `cargo deny` au premier lot) | une case `UnsafeCell` et un `unsafe impl Sync` à nous (écartée : une voie sûre existe, DEC-083) ; `sharded-slab`, `boxcar`, `crossbeam-epoch`, `once_cell`, `papaya` (raisons au §10, « les `unsafe` de structure ») | la seule voie trouvée qui range un objet compté, le lit sans verrou ni compteur partagé dans le cas courant, le retire et reprend la case, avec une API sûre |

### Frontières non Rust
[10-01-p1-frontieres-non-rust.md](021-gpu-frontieres-non-rust.md)

Lignes de tableau citant une dépendance, copiées ici pour les contrôles (le texte intact est dans la partie ci-dessus) :

| `wgpu` 30.0.2 (MIT OR Apache-2.0), interface sûre au-dessus des trois API | https://crates.io/crates/wgpu ; https://docs.rs/wgpu/30.0.2/wgpu/ | sûre, mûre, multiplateforme | **sur les capacités seules** : elle suit chaque ressource et choisit pour nous ce que ce design doit choisir : pas de Metal 4 (tables d'arguments, ensembles de résidence posés sur la file, barrières de file), pas de tas de descripteurs Vulkan, pas de files multiples à compteurs exposées, pas d'alias placés, pas de tampon indirect encodé par le GPU ; la stack la réserve à l'export (« jamais comme socle »). L'écart de vitesse que l'étude Blade lui mesure (enregistrement 1,3 à 5,9 fois plus coûteux sur six charges, B1, étude GPU §2.11) n'est qu'un appoint : un gain de vitesse ne justifie un `unsafe` qu'en dernier recours et par **notre** banc (DEC-086), et le rejet tient sans lui |
| `ash` et ses dérivées, `vulkanalia`, `windows` | https://crates.io/crates/ash ; https://crates.io/crates/vulkanalia ; https://crates.io/crates/windows ; https://microsoft.github.io/windows-docs-rs/ | liaisons complètes | toutes leurs fonctions de l'API sont non sûres |
### Les `unsafe` de structure (amendement [`001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4.md), lignes 25 à 27)
[10-01-p1-frontieres-non-rust.md](021-gpu-frontieres-non-rust.md)

Lignes de tableau citant une dépendance, copiées ici pour les contrôles (le texte intact est dans la partie ci-dessus) :

| `boxcar` (fiche non ouverte aujourd'hui : ce qui suit est sa description courante, non vérifiée) | un vecteur concurrent où l'on ajoute | une lecture | écartée : on n'y retire rien ; une case ne serait jamais reprise |
### Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif et de chaque `unsafe` de structure (dossier DEC-086)
[10-02-p1-annexe-du-10-la-surface-des-crates-f.md](024-gpu-annexe-du-10-la-surface-des-crates-f.md)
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
| **Sous Metal 3, garder les command buffers sans références retenues et suivre la fin de chacun** (amendement [`006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1`](amendements/006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1.md)) | aucune retenue par objet nommé à l'encodage | chaque command buffer validé porté jusqu'au point de service : une marque `Send` neuve, une file bornée de plus, une lecture même au repos ; un `unsafe` pour un gain non mesuré (DEC-086) ; il revient si `bench/gpu-soumission` montre que les retenues coûtent plus que le bruit (§3.12) |
| **Garder l'image la plus ancienne du lien quand le puits est plein** (le canal borné d'avant le amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md)) | aucune image remplacée sur le fil principal | l'image gardée a une échéance passée : une période d'écran de latence de plus à chaque retard du fil de présentation, le contraire du but du lien ; la remplacer coûte le même échange atomique et la même libération d'image (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 1) |
| **Un appel à la file par lot sous Metal 4**, ou par morceaux d'un tableau sur la pile | aucun tableau à tenir | N − 1 appels de plus par envoi ; Apple exige un seul appel pour les command buffers d'une passe recousue (fiche `MTL4RenderEncoderOptions`) ; un tableau sur la pile a une taille fixe, qui couperait une suite recousue plus longue et serait une valeur en dur ; un tableau de pointeurs tenu par la file demanderait une marque `Send` neuve, refusée (DEC-083) ; un tableau alloué par envoi alloue pendant l'image (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 5) |
| **Garder une place d'anneau de lecture par case de la table des objets**, en sautant les places vides | aucune table de plus | 16 octets par case (17 Mo pour un million de cases) pour une poignée d'anneaux, et un parcours qui grandit avec la table et non avec les anneaux ; le rang propre d'un anneau et le compte des abandons ramènent le point de service au repos à une lecture (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 6) |
| **Mettre en attente la case d'une vue de tampon**, comme celle d'une texture, avec un tampon neutre | la vue se crée tout de suite | un shader lit un tampon par son adresse jusqu'à la taille du vrai tampon, qu'aucun tampon neutre ne peut avoir pour tout tampon : une lecture hors du tampon neutre pendant l'attente ; le refus coûte un point de service à l'appelant, le délai qu'il a déjà pour nommer le tampon (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 9) |
| **Exiger que les pièces d'une réserve échangée lui soient rendues par `recycle`** (l'état d'avant la ligne 32 du amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md)) | aucune boîte de plus | aucune voie ne rend les pièces à une réserve partie sur la voie de retour : elle y resterait pour toujours ; les lâcher, comme le code le faisait, ferait refaire des pièces sur le chemin de l'image (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 32) |
| **Ramener aussi par la boîte les pièces d'un lot ouvert lâché** | aucune allocation, même après une faute | il faudrait une case vide dans le lot ouvert pour en sortir les pièces à sa mort, donc un test de plus à chaque commande encodée, pour un chemin de faute où la carte n'a rien ; la réserve refait ses pièces une fois, après la faute (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 32) |
| **Une autre boîte pour les pièces qui rentrent** : une case atomique d'`AtomicCell` (`crossbeam-utils`), un canal borné de la bibliothèque standard, une référence forte des pièces à leur réserve | une case de 8 octets ; un canal qui dit seul que le receveur est mort ; rien à relever | `AtomicCell` : une dépendance directe de plus pour un chemin rare ; le canal : une seconde forme de la même boîte dans la crate, quand `ArrayQueue` est déjà celle du design (amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md), ligne 3 ; amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), lignes 1 et 5) ; la référence forte : un cycle entre la réserve et les pièces rangées dans sa boîte, donc une fuite quand la réserve meurt avant de les reprendre (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 32) |
| **Comparer les versions dans la crate** : une fonction à nous sur la version lue par l'objet des informations du processus, ou par les aides cachées d'`objc2` | une fonction qui s'essaie sur toute machine, la version publiée par la couche | l'objet des informations du processus ne dit pas quelle numérotation il rend à un binaire d'iOS sur un Mac (amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) ; les aides d'`objc2` sont cachées de sa documentation et changent sans préavis ; gardée pour l'essai seul, la fonction serait du code mort qui n'essaie pas la production ; la version publiée existe déjà (`os.version`, la façade) (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 33) |
| **Relever la cible de compilation au plancher** | la macro devient constante, et le binaire porte sa version minimale (que le système refuse alors de le lancer en dessous : non vérifié, §13.3) | les nombres seraient écrits une seconde fois, hors de la crate, dans la configuration de construction (DEC-236) ; la lecture qu'il évite coûte un appel système une fois par processus, hors image (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 33) |
| **À la destruction de l'appareil, faire tourner l'attente des blocs de notification** (le code d'avant), **ou la faire réveiller par le bloc** | la fin la plus prompte ; aucun réglage | tourner : un cœur à plein jusqu'à l'échéance si un bloc ne vient pas ; un réveil avant la soustraction du compte se perd, après elle il touche un bloc que le fil qui détruit peut avoir lâché ; un compte de la mémoire partagée pris par le bloc à chaque notification le rendrait sûr, au prix de deux opérations atomiques **de plus** par notification (une prise et un rendu de compte, en plus de la soustraction du compte en vol), donc par image (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), lignes 34 et 37) |
| **Agrandir le tableau de soumission à chaque création de réserve** (l'état des lignes 5 et 22 du amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md)), ou **un tableau neuf préparé par la création et pris par l'envoi suivant**, ou **un tableau fourni par l'appelant** de `submit` | la mémoire suit exactement le nombre de réserves ; aucun réglage | agrandir sort le jeton : un envoi fait au même moment est refusé `gpu.queue_busy`, et une réserve créée pendant un envoi fait refuser l'envoi qui porte son lot (`gpu.invalid_description`) ; le tableau neuf coûte une prise de plus à chaque envoi et un vieux tableau à rendre hors image ; le tableau de l'appelant déplace la même borne chez lui. Réserver une fois à l'ouverture coûte 8 octets par place et ne coûte rien par image (amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 36) |

## 12. Plan de tests et de mesures
[12-01-p1-12-plan-de-tests-et-de-mesures.md](031-gpu-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](036-gpu-ecarts-risques-questions-ouvertes.md)
### 13.1 Écarts au brief ou aux règles, et faits déjà décidés
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](036-gpu-ecarts-risques-questions-ouvertes.md)
### 13.2 Risques
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](036-gpu-ecarts-risques-questions-ouvertes.md)
### 13.3 Ce qui n'a pas pu être vérifié dans la documentation des plateformes
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](036-gpu-ecarts-risques-questions-ouvertes.md)
### 13.4 Questions pour le mainteneur
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](036-gpu-ecarts-risques-questions-ouvertes.md)
### 13.5 Questions pour le lecteur de specs
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](036-gpu-ecarts-risques-questions-ouvertes.md)
### 13.6 Ce que ce design demande aux autres designs
[13-02-13-6-ce-que-ce-design-demande-aux-autr.md](038-gpu-ce-que-ce-design-demande-aux-autr.md)
## 14. Découpage en lots
[14-01-p1-14-decoupage-en-lots.md](039-gpu-decoupage-en-lots.md)
## 15. Précisions apportées par les lots

Les précisions sont rangées en sections amendement [`001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4.md) à amendement [`079-gpu-pipelines-vie-ce-que-le-code-de-15-77-tient`](amendements/079-gpu-pipelines-vie-ce-que-le-code-de-15-77-tient.md), une par ancien amendement, dans l'ordre où elles ont été écrites. Là où une section dit autre chose qu'une section plus ancienne ou que les §1 à §14, la plus récente fait foi. L'index dit en une ligne ce que porte chaque fichier :

| Fichier | Sections | Lignes |
|---|---|---|

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-27
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-27 (DEC-241) ; lignes écrites à sa demande par l'agent qui conduit (DEC-225). Ses réponses aux neuf questions du §13.4, toutes par questionnaire le même jour : 1 (a) `tracel-ash` ; 2 (a) rouvrir et continuer ; 3 (a) les crates-frontière seules avant la porte de P1, sur deux places de plus (DEC-242) ; 4 (a) famille Apple7 au moins, Mac à processeur Intel refusés ; 5 (a) macOS 15 et iOS 18 au moins ; 6 (a) `offload` actif par défaut ; 7 (a) les deux seuils de C-5 ; 8 (b) le contrôle des accès déclarés gardé en production ; 9 (a) le cache du pilote relu. Un amendement porte ces réponses au corps du design. Limites connues du mainteneur à la validation : quatre préconditions non tenues en production (ce qu'un shader fait lui-même sur la carte), sept non vérifiées en attendant leurs lots, aucun gain mesuré avant les bancs.

Précisions écrites par les lots (amendement [`001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4.md) à amendement [`079-gpu-pipelines-vie-ce-que-le-code-de-15-77-tient`](amendements/079-gpu-pipelines-vie-ce-que-le-code-de-15-77-tient.md)). Une ligne par validation, recopiée de l'en-tête de l'ancien texte ; « ancien amendement » donne la correspondance avec les anciens renvois.

**Choix du mainteneur (2026-12-20) : chaque ligne de ce registre garde en clair ce qu'elle a validé.** Les anciennes précisions sont supprimées. Une ligne qui en nommait une dit son sujet en mots, sans lien ni numéro de précision.


- 2026-11-27 : amendement [`001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4.md) (ancien amendement 1) : validées par DEC-241 et DEC-242.
- 2026-11-27 : amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md) (ancien amendement 2) : DEC-233.
- 2026-11-28 : amendement [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md) (ancien amendement 3) : DEC-233.
- 2026-11-28 : amendement [`004-deux-defauts-que-le-troisieme-controle-de-presentation`](amendements/004-deux-defauts-que-le-troisieme-controle-de-presentation.md) (ancien amendement 4) : DEC-233.
- 2026-11-28 : amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md) (ancien amendement 5) : DEC-233.
- 2026-11-29 : amendement [`006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1`](amendements/006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1.md) (ancien amendement 6) : DEC-233.
- 2026-11-29 : amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) (ancien amendement 7) : questionnaire du 2026-11-29, DEC-252.
- 2026-11-29 : amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md) (ancien amendement 8) : DEC-233.
- 2026-11-29 : amendement [`009-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre`](amendements/009-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre.md) (ancien amendement 9) : DEC-258, décision du mainteneur.
- 2026-11-29 : amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) (ancien amendement 10) : validé par DEC-233.
- 2026-11-30 : amendement [`011-ce-que-le-lot-controle-metal-cibles-telephone-a-code`](amendements/011-ce-que-le-lot-controle-metal-cibles-telephone-a-code.md) (ancien amendement 11) : validé par DEC-233 après sa conformité.
- 2026-11-30 : amendement [`012-ce-que-la-conformite-des-precisions-de-commandes-md-scene`](amendements/012-ce-que-la-conformite-des-precisions-de-commandes-md-scene.md) (ancien amendement 12) : validé par DEC-233 après sa conformité ; la question 11 de `commandes.md`, répondue par DEC-270, est écrite à l'amendement 13.
- 2026-11-30 : amendement [`013-la-reponse-du-mainteneur-a-la-question-11-de-commandes`](amendements/013-la-reponse-du-mainteneur-a-la-question-11-de-commandes.md) (ancien amendement 13) : validé par DEC-233 après sa conformité.
- 2026-12-01 : amendement [`014-les-trois-boutons-du-systeme-dans-l-en-tete-de-l-editeur`](amendements/014-les-trois-boutons-du-systeme-dans-l-en-tete-de-l-editeur.md) (ancien amendement 14) : depuis validé par le mainteneur, questionnaire du 2026-12-01, DEC-281.
- 2026-12-03 : amendement [`015-quatre-fonctions-neuves-de-la-frontiere-metal-sous-macos`](amendements/015-quatre-fonctions-neuves-de-la-frontiere-metal-sous-macos.md) (ancien amendement 15) : validé par le mainteneur le 2026-12-03 avec `presentation.md` amendement [`016-le-plein-ecran-du-systeme-l-en-tete-entier-ses-trois-boutons`](../011-affichage-a-l-ecran-et-latence/amendements/016-le-plein-ecran-du-systeme-l-en-tete-entier-ses-trois-boutons.md) (questionnaire de 1 h 10 : « Je valide », marque de la ligne 11 posée par `69cdd1de6`, celle-ci oubliée alors et posée le 2026-12-04) : capacité neuve, comme le amendement [`014-les-trois-boutons-du-systeme-dans-l-en-tete-de-l-editeur`](amendements/014-les-trois-boutons-du-systeme-dans-l-en-tete-de-l-editeur.md) et `presentation.md` amendement [`015-les-boutons-du-systeme-a-gauche-de-notre-en-tete`](../011-affichage-a-l-ecran-et-latence/amendements/015-les-boutons-du-systeme-a-gauche-de-notre-en-tete.md), DEC-281.
- 2026-12-03 : amendement [`016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation`](amendements/016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation.md) (ancien amendement 16) : validé par DEC-233 le 2026-12-03 après cinq lectures de sa conformité (`gpu-amendement-16-surfaces-conformite-2026-12-03.md`, puis `-2` à `-5-2026-12-03.md`), ses écarts versés ; sa validation revient à l'agent qui conduit, DEC-233 ; accord de défaut : l'arrêt de l'auteur de `gpu-L4`, `.claude/worktrees/comptes-rendus/gpu-L4-auteur-2026-12-03.md`, ses douze manques, et le constat T2 du tour 1 de la relecture des lignes 228 et 234 déjà codées, `.claude/worktrees/comptes-rendus/relecture-gpu-L4/tour-1-relecteur.md`.
- 2026-12-04 : amendement [`017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous`](amendements/017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous.md) (ancien amendement 17) : validé par DEC-233 le 2026-12-04 après huit lectures de sa conformité (`presentation-amendement-18-surface-conformite-2026-12-03.md`, puis `-2` à `-8-2026-12-03.md`), le seul mineur de la huitième versé (`0b1a1b83b`) ; précise `002-boucle-d-image` A16 lignes 1, 2, 5, 10, 12, 13, 14 (f), 15 (d) et 16 (a), et le amendement [`015-quatre-fonctions-neuves-de-la-frontiere-metal-sous-macos`](amendements/015-quatre-fonctions-neuves-de-la-frontiere-metal-sous-macos.md) ligne 14 (b), sans en retirer de promesse, DEC-264.
- 2026-12-04 : amendement [`018-les-reserves-de-presentation-sous-metal-la-file-le-refus`](amendements/018-les-reserves-de-presentation-sous-metal-la-file-le-refus.md) (ancien amendement 18) : validé par DEC-233 le 2026-12-04 après deux lectures de sa conformité (`.claude/worktrees/comptes-rendus/conformite/gpu-amendement-18-reserves-conformite-2026-12-04.md` et `…-conformite-2-2026-12-04.md`), leurs retouches versées mot pour mot ; accord de défaut : l'arrêt de l'auteur de `metal-pont-surface` sur le amendement [`016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation`](amendements/016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation.md) ligne 16 (d), ses cinq trous, branche `lot/P2-metal-pont-surface`, tête `eb1cf244e`.
- 2026-12-04 : amendement [`019-le-retrait-ne-prend-que-le-surplus`](amendements/019-le-retrait-ne-prend-que-le-surplus.md) (ancien amendement 19) : validé par DEC-233 le 2026-12-04 après deux lectures de sa conformité (`.claude/worktrees/comptes-rendus/conformite/gpu-amendement-19-retrait-conformite-2026-12-04.md` et `…-conformite-2-2026-12-04.md`), leurs retouches versées mot pour mot : il rend le moteur plus rapide ; accord de défaut : le constat 1 du tour 1 de la relecture complète de `metal-pont-surface`, branche `lot/P2-metal-pont-surface`, tête `e23c5291f`.
- 2026-12-04 : amendement [`020-le-second-temps-de-metal-l1-reserves-d-image-copies-reveil`](amendements/020-le-second-temps-de-metal-l1-reserves-d-image-copies-reveil.md) (ancien amendement 20) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-04, après trois lectures de sa conformité ; accord de défaut : les huit arrêts du premier auteur de `metal-L1` (`.claude/worktrees/comptes-rendus/metal-L1-auteur-2026-12-04.md`), branche `lot/P2-metal-L1`, tête `827fae106`, chacun vérifié dans le code avant d'être tranché (`develop` à `700dc0e2d`, la branche à `827fae106`).
- 2026-12-05 : amendement [`021-ce-que-la-relecture-du-premier-temps-de-metal-l1-laisse`](amendements/021-ce-que-la-relecture-du-premier-temps-de-metal-l1-laisse.md) (ancien amendement 21) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après deux lectures de sa conformité, l'écart N1 de la seconde versé avec un défaut relevé à 512 octets pour couvrir les noms DXGI en UTF-8.
- 2026-12-05 : amendement [`022-ce-que-les-ajouts-du-premier-temps-de-metal-l1-ont-tranche`](amendements/022-ce-que-les-ajouts-du-premier-temps-de-metal-l1-ont-tranche.md) (ancien amendement 22) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après deux lectures de sa conformité.
- 2026-12-05 : amendement [`023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image`](amendements/023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image.md) (ancien amendement 23) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après deux lectures de sa conformité ; accord de défaut et de précision : les trois arrêts de l'auteur de `gpu-metal-accords` et ses quatre fichiers hors liste, branche `lot/P2-gpu-metal-accords`, tête `2204d7225`, relue aussi à `0f201fe28` (premier tour de nettoyage de sa relecture complète, qui remplace `ReferenceDevice::backend_at_step` par l'aide d'essai `device_at_step` de `src/retire/tests.rs`), chaque point vérifié dans le code avant d'être tranché (`develop` à `d93534c2d`, base du lot `56094e292`).
- 2026-12-05 : amendement [`024-ce-que-le-conducteur-a-tranche-pendant-gpu-metal-accords`](amendements/024-ce-que-le-conducteur-a-tranche-pendant-gpu-metal-accords.md) (ancien amendement 24) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après deux lectures de sa conformité et la conformité du code des deux lots qu'il précise, leurs corrections versées mot pour mot.
- 2026-12-05 : amendement [`025-ce-que-le-second-temps-de-metal-l1-a-trouve-empreinte`](amendements/025-ce-que-le-second-temps-de-metal-l1-a-trouve-empreinte.md) (ancien amendement 25) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après deux lectures de sa conformité, l'écart mineur de la seconde versé mot pour mot ; accord de défaut et de précision : les cinq arrêts du second temps de `metal-L1` (`docs/specs/A-FAIRE-DANS-L-ORDRE.md`, entrée « 2026-12-05 matin : `metal-L1`, second temps en cours »), dont trois décisions de l'agent qui conduit (arrêts 2, 3 et 5), écrites ici.
- 2026-12-05 : amendement [`026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant`](amendements/026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant.md) (ancien amendement 26) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après quatre lectures de sa conformité, les écarts de la quatrième (aucun grave) versés mot pour mot et relus par l'agent qui conduit.
- 2026-12-05 : amendement [`027-la-surface-et-la-premiere-fenetre-de-metal-l1-coupure`](amendements/027-la-surface-et-la-premiere-fenetre-de-metal-l1-coupure.md) (ancien amendement 27) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après cinq lectures de sa conformité, les écarts de la cinquième (aucun grave) versés mot pour mot et relus par l'agent qui conduit ; accord de défaut et de précision : les écarts suivis de l'entrée « 2026-12-05, `metal-L1` second temps : la surface sous Metal et la première fenêtre en `copy` écrites » et les accords de l'entrée « 2026-12-05, `metal-L1` second temps, la surface et la première fenêtre » (`docs/specs/A-FAIRE-DANS-L-ORDRE.md`, « Choix faits en l'absence du mainteneur »), à reporter ici pour validation.
- 2026-12-05 : amendement [`028-le-second-temps-de-metal-l1-une-part-partagee`](amendements/028-le-second-temps-de-metal-l1-une-part-partagee.md) (ancien amendement 28) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après deux lectures de sa conformité, les corrections de la seconde versées mot pour mot et relues par l'agent qui conduit ; accord de défaut et de précision : les arrêts de l'auteur de l'entrée « 2026-12-05, `metal-L1` second temps : `gpu.md` amendement [`027-la-surface-et-la-premiere-fenetre-de-metal-l1-coupure`](amendements/027-la-surface-et-la-premiere-fenetre-de-metal-l1-coupure.md) en partie codé » (`docs/specs/A-FAIRE-DANS-L-ORDRE.md`, « Choix faits en l'absence du mainteneur »).
- 2026-12-05 : amendement [`029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse`](amendements/029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse.md) (ancien amendement 29) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après quatre lectures de sa conformité, les corrections de la quatrième versées et relues par l'agent qui conduit ; accord de défaut et de précision : les constats 27, 2 et le reste du constat 1 du premier tour de la relecture complète du second temps (`.claude/worktrees/comptes-rendus/full-review-metal-L1-second-temps-tour-1-2026-12-05.md`), le cas neuf de la suite de conformité et les petits écarts de structure d'essai de ses corrections.
- 2026-12-05 : amendement [`030-l-essai-presents-alone-give-their-reserves-back-sur-la-carte`](amendements/030-l-essai-presents-alone-give-their-reserves-back-sur-la-carte.md) (ancien amendement 30) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, avec `presentation.md` amendement [`020-les-deux-essais-confies-par-gpu-md-au-critere-de-fin`](../011-affichage-a-l-ecran-et-latence/amendements/020-les-deux-essais-confies-par-gpu-md-au-critere-de-fin.md), après trois lectures de leur conformité, les corrections de la troisième versées mot pour mot et relues par l'agent qui conduit ; accord de défaut : le choix du conducteur (DEC-090) noté à `docs/specs/A-FAIRE-DANS-L-ORDRE.md` (« `metal-L1` second temps : `gpu.md` amendement [`027-la-surface-et-la-premiere-fenetre-de-metal-l1-coupure`](amendements/027-la-surface-et-la-premiere-fenetre-de-metal-l1-coupure.md) et amendement [`028-le-second-temps-de-metal-l1-une-part-partagee`](amendements/028-le-second-temps-de-metal-l1-une-part-partagee.md) codés »), et l'écart G1 de la conformité finale de `metal-L1` (`.claude/worktrees/comptes-rendus/conformite/metal-L1-conformite-finale-2026-12-05.md`).
- 2026-12-05 : amendement [`031-ce-que-metal-l1-a-code-hors-de-sa-colonne-de-fichiers`](amendements/031-ce-que-metal-l1-a-code-hors-de-sa-colonne-de-fichiers.md) (ancien amendement 31) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, à la fusion de `metal-L1`, chaque ligne étant celle que la seconde conformité finale du lot demandait mot pour mot, le code relu, conforme et son contrôle complet passé (`0526eced6`) ; amendement de précision et d'accord de fichiers, d'après la seconde conformité finale du lot, `.claude/worktrees/comptes-rendus/conformite/metal-L1-conformite-finale-2-2026-12-05.md` : M1, M2, m1, m2, m4 et G1.
- 2026-12-06 : amendement [`032-transcription-ce-que-les-sections-15-25-a-15-31-ont-arrete`](amendements/032-transcription-ce-que-les-sections-15-25-a-15-31-ont-arrete.md) (ancien amendement 32) : à valider par DEC-233 ; amendement de transcription : aucune règle nouvelle, aucune promesse retirée, DEC-264.
- 2026-12-06 : amendement [`033-les-tables-plates-de-metal-mesurees-et-le-retrait-de-gpu`](amendements/033-les-tables-plates-de-metal-mesurees-et-le-retrait-de-gpu.md) (ancien amendement 33) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, à la fusion du lot, après trois tours de relecture complète et la conformité finale (`.claude/worktrees/comptes-rendus/conformite/metal-pont-table-plate-conformite-finale-2026-12-06.md` : G1, M1 à M4, m1, m3, m4 versés ; m2 laissé, la série 4 sans assertion comme avant le lot) ; cite DEC-288, DEC-305 et DEC-306.
- 2026-12-06 : amendement [`034-l-audit-du-code-encodage-historique-des-heures`](amendements/034-l-audit-du-code-encodage-historique-des-heures.md) (ancien amendement 34) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, après trois lectures de conformité.
- 2026-12-07 : amendement [`035-la-part-admise-de-la-couche-bornee-aux-places-de-la-table`](amendements/035-la-part-admise-de-la-couche-bornee-aux-places-de-la-table.md) (ancien amendement 35) : validé par : DEC-233, par l'agent qui conduit, amendement de défaut : il rend plus strict un essai qui excusait un défaut.
- 2026-12-07 : amendement [`036-les-aides-communes-de-la-reference-et-des-realisations`](amendements/036-les-aides-communes-de-la-reference-et-des-realisations.md) (ancien amendement 36) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, en l'absence du mainteneur (DEC-090).
- 2026-12-07 : amendement [`037-lacher-les-seules-images-tenues`](amendements/037-lacher-les-seules-images-tenues.md) (ancien amendement 37) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète et la conformité du lot `lot/P2-ecran-endormi` (`.claude/worktrees/comptes-rendus/conformite/ecran-endormi-conformite-2026-12-07.md`, G1, M1, M2, m1, m2 versés), en l'absence du mainteneur (DEC-090) ; amendement d'ajout : aucune promesse retirée (DEC-264), aucun réglage, aucun `unsafe` neuf, aucune crate neuve.
- 2026-12-07 : amendement [`038-aucune-attente-bloquante-sur-le-fil-du-conducteur`](amendements/038-aucune-attente-bloquante-sur-le-fil-du-conducteur.md) (ancien amendement 38) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après deux conformités finales du lot `core-L7b` (`.claude/worktrees/comptes-rendus/conformite/core-L7b-conformite-finale-2026-12-07.md` et `…-finale-2-2026-12-07.md`, tout versé) et sept tours de relecture complète, les dernières retouches faibles relues par lui (DEC-243) ; DEC-264.
- 2026-12-07 : amendement [`039-le-graphe-des-images-des-essais-ecrit-une-fois`](amendements/039-le-graphe-des-images-des-essais-ecrit-une-fois.md) (ancien amendement 39) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète des corrections, la conformité courte de la reprise (aucun écart grave ; ses quatre écarts corrigés à `25a1d3cb3`) et `tools/check.sh` complet passé.
- 2026-12-08 : amendement [`040-le-nom-du-module-de-la-carte-graphique-et-le-niveau`](amendements/040-le-nom-du-module-de-la-carte-graphique-et-le-niveau.md) (ancien amendement 41) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après trois tours de relecture complète (les dernières retouches lues par lui, DEC-243) et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/e2-reglages-suivis-conformite-2026-12-08.md`, tout versé à `5855f1c0a`).
- 2026-12-08 : amendement [`041-la-tete-d-une-passe-de-la-file-principale-ecrite-une-fois`](amendements/041-la-tete-d-une-passe-de-la-file-principale-ecrite-une-fois.md) (ancien amendement 42) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète des tours 13 et suivants, la conformité de la branche et `tools/check.sh`.
- 2026-12-08 : amendement [`042-ce-que-le-lot-p2-audit-gpu-a-code-de-15-34`](amendements/042-ce-que-le-lot-p2-audit-gpu-a-code-de-15-34.md) (ancien amendement 43) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après la relecture complète (les dernières retouches lues par lui, DEC-243), la conformité du lot et `tools/check.sh` ; amendement de précision : aucune promesse retirée (DEC-264), aucun réglage, aucun `unsafe`, aucune crate ni paquet neufs.
- 2026-12-08 : amendement [`043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34`](amendements/043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34.md) (ancien amendement 44) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après la relecture complète (les dernières retouches lues par lui, DEC-243), la conformité du lot et `tools/check.sh` ; les deux fichiers de plus du point (1) accordés par le conducteur le 2026-12-08 ; amendement de précision : aucune promesse retirée (DEC-264), aucun réglage, aucun `unsafe`, aucune crate ni paquet neufs.
- 2026-12-08 : amendement [`044-le-banc-des-copies-son-profil-et-sa-fenetre`](amendements/044-le-banc-des-copies-son-profil-et-sa-fenetre.md) (ancien amendement 45) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08 ; amendement de précision : aucune promesse retirée (DEC-264), aucun réglage, aucun code du moteur, aucun `unsafe`.
- 2026-12-08 : amendement [`045-la-part-compose-de-la-frontiere-metal-chemin-jusqu`](amendements/045-la-part-compose-de-la-frontiere-metal-chemin-jusqu.md) (ancien amendement 46) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après trois tours de relecture complète et la conformité finale ; précise le amendement [`016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation`](amendements/016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation.md) ligne 16 (b) et ligne 15 (a), que le lot code, dans le respect du amendement [`017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous`](amendements/017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous.md) ligne 1 (une image déjà prise reste valide et revient à sa case) ; amendement de précision : aucune promesse retirée (DEC-264), aucun réglage, aucun `unsafe` neuf, aucune crate ni paquet neufs.
- 2026-12-09 : amendement [`046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image`](amendements/046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image.md) (ancien amendement 47) : validé par l'agent qui conduit le 2026-12-09 (DEC-233), après deux relectures de conformité et leurs reprises (2bb28ef23) ; jumeau de `002-boucle-d-image` A39 et de `presentation.md` amendement [`023-comment-present-pose-ses-etages-et-atteint-l-appareil`](../011-affichage-a-l-ecran-et-latence/amendements/023-comment-present-pose-ses-etages-et-atteint-l-appareil.md), qui se valident ensemble ; demandé par l'arrêt de l'implémenteur de `presentation-L1`, chemin de la première fenêtre, DEC-258.
- 2026-12-09 : amendement [`047-ce-que-le-code-de-gpu-porte-image-a-appris-de-15-46`](amendements/047-ce-que-le-code-de-gpu-porte-image-a-appris-de-15-46.md) (ancien amendement 48) : validé par l'agent qui conduit le 2026-12-09 (DEC-233), après deux tours de relecture complète, la conformité et ses retouches (`6cd31b260`).
- 2026-12-08 : amendement [`048-le-refus-de-changer-pour-l-anneau-d-envoi-en-service`](amendements/048-le-refus-de-changer-pour-l-anneau-d-envoi-en-service.md) (ancien amendement 49) : validé par le mainteneur le 2026-12-08, par questionnaire.
- 2026-12-10 : amendement [`049-le-crochet-d-essai-d-un-appareil-sans-veilleur`](amendements/049-le-crochet-d-essai-d-un-appareil-sans-veilleur.md) (ancien amendement 50) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après quatre tours de relecture complète, la conformité finale, la relecture du code ajouté pour elle en deux tours, ses retouches relues.
- 2026-12-10 : amendement [`050-les-cases-de-lots-de-la-reference-reprises-dans-l-ordre`](amendements/050-les-cases-de-lots-de-la-reference-reprises-dans-l-ordre.md) (ancien amendement 51) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après deux tours de relecture complète, ses retouches relues par lui, la conformité finale et ses sept retouches.
- 2026-12-10 : amendement [`051-l-appareil-s-ouvre-sur-un-fil-a-lui-a-la-classe`](amendements/051-l-appareil-s-ouvre-sur-un-fil-a-lui-a-la-classe.md) (ancien amendement 52) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après trois tours de relecture complète, la règle de classe passée dans DedicatedSpec sur sa décision, la conformité finale et ses retouches.
- 2026-12-11 : amendement [`052-les-crates-frontiere-emploient-la-crate-des-maths`](amendements/052-les-crates-frontiere-emploient-la-crate-des-maths.md) (ancien amendement 53) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-12-11 : amendement [`053-l-ouverture-d-un-appareil-pour-un-essai-ecrite-une-fois`](amendements/053-l-ouverture-d-un-appareil-pour-un-essai-ecrite-une-fois.md) (ancien amendement 54) : décision du mainteneur du 2026-12-11, par questionnaire : « Tout valider ».
- 2026-12-11 : amendement [`054-les-programmes-d-essai-sans-le-harnais-standard-lisent-leurs`](amendements/054-les-programmes-d-essai-sans-le-harnais-standard-lisent-leurs.md) (ancien amendement 55) : à valider par le mainteneur (questionnaire).
- 2026-12-11 : amendement [`055-la-commande-sautee-a-l-encodage-un-seul-type`](amendements/055-la-commande-sautee-a-l-encodage-un-seul-type.md) (ancien amendement 56) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-12-11 : amendement [`056-les-usages-les-etapes-les-acces-et-les-sortes-de-passes`](amendements/056-les-usages-les-etapes-les-acces-et-les-sortes-de-passes.md) (ancien amendement 57) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-12-13 : amendement [`057-l-amorcage-d-une-chaine-compose-dans-les-essais-tient-toutes`](amendements/057-l-amorcage-d-une-chaine-compose-dans-les-essais-tient-toutes.md) (ancien amendement 58) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après la relecture complète, et le contrôle complet du lot.
- 2026-12-13 : amendement [`058-les-dernieres-ecritures-d-une-sortie-la-surface-d-une-copie`](amendements/058-les-dernieres-ecritures-d-une-sortie-la-surface-d-une-copie.md) (ancien amendement 59) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en cinq tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`059-gpu-tile-mode-tient-le-choix-commun-allume-eteint-ou-laisse`](amendements/059-gpu-tile-mode-tient-le-choix-commun-allume-eteint-ou-laisse.md) (ancien amendement 60) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en quatre tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`060-l-essai-des-images-et-des-points-de-service-verifie`](amendements/060-l-essai-des-images-et-des-points-de-service-verifie.md) (ancien amendement 61) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après trois tours de la relecture complète et deux lectures de conformité.
- 2026-12-14 : amendement [`061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont`](amendements/061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont.md) (ancien amendement 62) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après trois lectures de conformité et sa relecture des retouches de la troisième (`bc11fedd5`) ; un découpage en lots : aucune promesse retirée (DEC-264).
- 2026-12-14 : amendement [`062-le-moteur-de-reference-prend-la-conversion-en-demi-flottant`](amendements/062-le-moteur-de-reference-prend-la-conversion-en-demi-flottant.md) (ancien amendement 63) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après la relecture complète du lot en deux tours, deux lectures de conformité et sa relecture des retouches de la seconde.
- 2026-12-14 : amendement [`063-window-max-la-cle-que-la-couche-gpu-lit-sans-voir`](amendements/063-window-max-la-cle-que-la-couche-gpu-lit-sans-voir.md) (ancien amendement 64) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en deux tours et deux relectures de conformité, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](amendements/064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61.md) (ancien amendement 65) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après trois tours de relecture complète, sa relecture des corrections du troisième et deux lectures de conformité (`53fbe2ab7`).
- 2026-12-14 : amendement [`065-la-charge-d-un-evenement-ecrite-une-fois-eventwords`](amendements/065-la-charge-d-un-evenement-ecrite-une-fois-eventwords.md) (ancien amendement 66) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`066-ce-que-shaders-et-pipelines-md-demande-a-la-couche-gpu-g-s1`](amendements/066-ce-que-shaders-et-pipelines-md-demande-a-la-couche-gpu-g-s1.md) (ancien amendement 67) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre lectures de conformité et sa relecture des reprises de la quatrième (`afe4c12bf`).
- 2026-12-14 : amendement [`067-les-mots-du-gpu-ecrits-une-fois-la-crate-t3dd-gpu-words`](amendements/067-les-mots-du-gpu-ecrits-une-fois-la-crate-t3dd-gpu-words.md) (ancien amendement 68) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`068-ce-que-gpu-l6-a-trouve-en-codant-les-pipelines-natifs`](amendements/068-ce-que-gpu-l6-a-trouve-en-codant-les-pipelines-natifs.md) (ancien amendement 69) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après trois tours de relecture complète, sa relecture des retouches du troisième, une lecture de conformité, un tour de relecture de ses corrections et sa relecture des dernières (`e3c3252a0`).
- 2026-12-15 : amendement [`069-les-ensembles-de-ressources-declarees-demandes-a-zero`](amendements/069-les-ensembles-de-ressources-declarees-demandes-a-zero.md) (ancien amendement 70) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après un tour de relecture complète, la conformité du lot et sa reprise, les retouches relues par le conducteur.
- 2026-12-15 : amendement [`070-le-canal-du-journal-du-module-gpu-cite-par-sa-constante`](amendements/070-le-canal-du-journal-du-module-gpu-cite-par-sa-constante.md) (ancien amendement 71) : Validé par la session des doublons le 2026-12-15, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en un tour, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-16 : amendement [`071-le-sceau-des-shaders-le-mot-des-attaches-d-une-passe`](amendements/071-le-sceau-des-shaders-le-mot-des-attaches-d-une-passe.md) (ancien amendement 72) : validé par le mainteneur le 2026-12-16 (questionnaire).
- 2026-12-16 : amendement [`072-la-borne-d-une-attente-qu-un-essai-passe-a-la-carte-ecrite`](amendements/072-la-borne-d-une-attente-qu-un-essai-passe-a-la-carte-ecrite.md) (ancien amendement 73) : validé par le mainteneur le 2026-12-16 (questionnaire).
- 2026-12-16 : amendement [`073-la-longueur-d-un-envoi-d-essai-et-le-peripherique-du-module`](amendements/073-la-longueur-d-un-envoi-d-essai-et-le-peripherique-du-module.md) (ancien amendement 74) : validé par le mainteneur le 2026-12-16.
- 2026-12-17 : amendement [`074-le-temps-de-la-carte-contrat-etalonnage-appariement`](amendements/074-le-temps-de-la-carte-contrat-etalonnage-appariement.md) (ancien amendement 75) : validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, sa conformité et `tools/check.sh`.
- 2026-12-17 : amendement [`075-le-verificateur-strict-premier-temps-de-gpu-l5-refus`](amendements/075-le-verificateur-strict-premier-temps-de-gpu-l5-refus.md) (ancien amendement 76) : validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh`.
- 2026-12-17 : amendement [`076-le-verificateur-strict-second-temps-de-gpu-l5-l-entree`](amendements/076-le-verificateur-strict-second-temps-de-gpu-l5-l-entree.md) (ancien amendement 77) : validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh`.
- 2026-12-17 : amendement [`077-ce-que-le-module-shader-attend-de-la-couche-reveil`](amendements/077-ce-que-le-module-shader-attend-de-la-couche-reveil.md) (ancien amendement 78) : validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh`.
- 2026-12-17 : amendement [`078-le-verificateur-strict-fin-de-gpu-l5-depot-de-fond-faits`](amendements/078-le-verificateur-strict-fin-de-gpu-l5-depot-de-fond-faits.md) (ancien amendement 79) : validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh`.
- 2026-12-18 : amendement [`079-gpu-pipelines-vie-ce-que-le-code-de-15-77-tient`](amendements/079-gpu-pipelines-vie-ce-que-le-code-de-15-77-tient.md) (ancien amendement 80) : validé par l'agent qui conduit le 2026-12-18 (DEC-233), après la relecture complète, la conformité et `tools/check.sh`.

## Amendements

Les anciens amendements de cette spec, un fichier par sujet, dans `amendements/` (DEC-365).

- [`001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4.md)
- [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)
- [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md)
- [`004-deux-defauts-que-le-troisieme-controle-de-presentation`](amendements/004-deux-defauts-que-le-troisieme-controle-de-presentation.md)
- [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md)
- [`006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1`](amendements/006-le-defaut-qui-a-arrete-la-seconde-moitie-de-metal-pont-l1.md)
- [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)
- [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md)
- [`009-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre`](amendements/009-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre.md)
- [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md)
- [`011-ce-que-le-lot-controle-metal-cibles-telephone-a-code`](amendements/011-ce-que-le-lot-controle-metal-cibles-telephone-a-code.md)
- [`012-ce-que-la-conformite-des-precisions-de-commandes-md-scene`](amendements/012-ce-que-la-conformite-des-precisions-de-commandes-md-scene.md)
- [`013-la-reponse-du-mainteneur-a-la-question-11-de-commandes`](amendements/013-la-reponse-du-mainteneur-a-la-question-11-de-commandes.md)
- [`014-les-trois-boutons-du-systeme-dans-l-en-tete-de-l-editeur`](amendements/014-les-trois-boutons-du-systeme-dans-l-en-tete-de-l-editeur.md)
- [`015-quatre-fonctions-neuves-de-la-frontiere-metal-sous-macos`](amendements/015-quatre-fonctions-neuves-de-la-frontiere-metal-sous-macos.md)
- [`016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation`](amendements/016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation.md)
- [`017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous`](amendements/017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous.md)
- [`018-les-reserves-de-presentation-sous-metal-la-file-le-refus`](amendements/018-les-reserves-de-presentation-sous-metal-la-file-le-refus.md)
- [`019-le-retrait-ne-prend-que-le-surplus`](amendements/019-le-retrait-ne-prend-que-le-surplus.md)
- [`020-le-second-temps-de-metal-l1-reserves-d-image-copies-reveil`](amendements/020-le-second-temps-de-metal-l1-reserves-d-image-copies-reveil.md)
- [`021-ce-que-la-relecture-du-premier-temps-de-metal-l1-laisse`](amendements/021-ce-que-la-relecture-du-premier-temps-de-metal-l1-laisse.md)
- [`022-ce-que-les-ajouts-du-premier-temps-de-metal-l1-ont-tranche`](amendements/022-ce-que-les-ajouts-du-premier-temps-de-metal-l1-ont-tranche.md)
- [`023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image`](amendements/023-ce-que-gpu-metal-accords-a-trouve-la-borne-des-cases-d-image.md)
- [`024-ce-que-le-conducteur-a-tranche-pendant-gpu-metal-accords`](amendements/024-ce-que-le-conducteur-a-tranche-pendant-gpu-metal-accords.md)
- [`025-ce-que-le-second-temps-de-metal-l1-a-trouve-empreinte`](amendements/025-ce-que-le-second-temps-de-metal-l1-a-trouve-empreinte.md)
- [`026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant`](amendements/026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant.md)
- [`027-la-surface-et-la-premiere-fenetre-de-metal-l1-coupure`](amendements/027-la-surface-et-la-premiere-fenetre-de-metal-l1-coupure.md)
- [`028-le-second-temps-de-metal-l1-une-part-partagee`](amendements/028-le-second-temps-de-metal-l1-une-part-partagee.md)
- [`029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse`](amendements/029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse.md)
- [`030-l-essai-presents-alone-give-their-reserves-back-sur-la-carte`](amendements/030-l-essai-presents-alone-give-their-reserves-back-sur-la-carte.md)
- [`031-ce-que-metal-l1-a-code-hors-de-sa-colonne-de-fichiers`](amendements/031-ce-que-metal-l1-a-code-hors-de-sa-colonne-de-fichiers.md)
- [`032-transcription-ce-que-les-sections-15-25-a-15-31-ont-arrete`](amendements/032-transcription-ce-que-les-sections-15-25-a-15-31-ont-arrete.md)
- [`033-les-tables-plates-de-metal-mesurees-et-le-retrait-de-gpu`](amendements/033-les-tables-plates-de-metal-mesurees-et-le-retrait-de-gpu.md)
- [`034-l-audit-du-code-encodage-historique-des-heures`](amendements/034-l-audit-du-code-encodage-historique-des-heures.md)
- [`035-la-part-admise-de-la-couche-bornee-aux-places-de-la-table`](amendements/035-la-part-admise-de-la-couche-bornee-aux-places-de-la-table.md)
- [`036-les-aides-communes-de-la-reference-et-des-realisations`](amendements/036-les-aides-communes-de-la-reference-et-des-realisations.md)
- [`037-lacher-les-seules-images-tenues`](amendements/037-lacher-les-seules-images-tenues.md)
- [`038-aucune-attente-bloquante-sur-le-fil-du-conducteur`](amendements/038-aucune-attente-bloquante-sur-le-fil-du-conducteur.md)
- [`039-le-graphe-des-images-des-essais-ecrit-une-fois`](amendements/039-le-graphe-des-images-des-essais-ecrit-une-fois.md)
- [`040-le-nom-du-module-de-la-carte-graphique-et-le-niveau`](amendements/040-le-nom-du-module-de-la-carte-graphique-et-le-niveau.md)
- [`041-la-tete-d-une-passe-de-la-file-principale-ecrite-une-fois`](amendements/041-la-tete-d-une-passe-de-la-file-principale-ecrite-une-fois.md)
- [`042-ce-que-le-lot-p2-audit-gpu-a-code-de-15-34`](amendements/042-ce-que-le-lot-p2-audit-gpu-a-code-de-15-34.md)
- [`043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34`](amendements/043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34.md)
- [`044-le-banc-des-copies-son-profil-et-sa-fenetre`](amendements/044-le-banc-des-copies-son-profil-et-sa-fenetre.md)
- [`045-la-part-compose-de-la-frontiere-metal-chemin-jusqu`](amendements/045-la-part-compose-de-la-frontiere-metal-chemin-jusqu.md)
- [`046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image`](amendements/046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image.md)
- [`047-ce-que-le-code-de-gpu-porte-image-a-appris-de-15-46`](amendements/047-ce-que-le-code-de-gpu-porte-image-a-appris-de-15-46.md)
- [`048-le-refus-de-changer-pour-l-anneau-d-envoi-en-service`](amendements/048-le-refus-de-changer-pour-l-anneau-d-envoi-en-service.md)
- [`049-le-crochet-d-essai-d-un-appareil-sans-veilleur`](amendements/049-le-crochet-d-essai-d-un-appareil-sans-veilleur.md)
- [`050-les-cases-de-lots-de-la-reference-reprises-dans-l-ordre`](amendements/050-les-cases-de-lots-de-la-reference-reprises-dans-l-ordre.md)
- [`051-l-appareil-s-ouvre-sur-un-fil-a-lui-a-la-classe`](amendements/051-l-appareil-s-ouvre-sur-un-fil-a-lui-a-la-classe.md)
- [`052-les-crates-frontiere-emploient-la-crate-des-maths`](amendements/052-les-crates-frontiere-emploient-la-crate-des-maths.md)
- [`053-l-ouverture-d-un-appareil-pour-un-essai-ecrite-une-fois`](amendements/053-l-ouverture-d-un-appareil-pour-un-essai-ecrite-une-fois.md)
- [`054-les-programmes-d-essai-sans-le-harnais-standard-lisent-leurs`](amendements/054-les-programmes-d-essai-sans-le-harnais-standard-lisent-leurs.md)
- [`055-la-commande-sautee-a-l-encodage-un-seul-type`](amendements/055-la-commande-sautee-a-l-encodage-un-seul-type.md)
- [`056-les-usages-les-etapes-les-acces-et-les-sortes-de-passes`](amendements/056-les-usages-les-etapes-les-acces-et-les-sortes-de-passes.md)
- [`057-l-amorcage-d-une-chaine-compose-dans-les-essais-tient-toutes`](amendements/057-l-amorcage-d-une-chaine-compose-dans-les-essais-tient-toutes.md)
- [`058-les-dernieres-ecritures-d-une-sortie-la-surface-d-une-copie`](amendements/058-les-dernieres-ecritures-d-une-sortie-la-surface-d-une-copie.md)
- [`059-gpu-tile-mode-tient-le-choix-commun-allume-eteint-ou-laisse`](amendements/059-gpu-tile-mode-tient-le-choix-commun-allume-eteint-ou-laisse.md)
- [`060-l-essai-des-images-et-des-points-de-service-verifie`](amendements/060-l-essai-des-images-et-des-points-de-service-verifie.md)
- [`061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont`](amendements/061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont.md)
- [`062-le-moteur-de-reference-prend-la-conversion-en-demi-flottant`](amendements/062-le-moteur-de-reference-prend-la-conversion-en-demi-flottant.md)
- [`063-window-max-la-cle-que-la-couche-gpu-lit-sans-voir`](amendements/063-window-max-la-cle-que-la-couche-gpu-lit-sans-voir.md)
- [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](amendements/064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61.md)
- [`065-la-charge-d-un-evenement-ecrite-une-fois-eventwords`](amendements/065-la-charge-d-un-evenement-ecrite-une-fois-eventwords.md)
- [`066-ce-que-shaders-et-pipelines-md-demande-a-la-couche-gpu-g-s1`](amendements/066-ce-que-shaders-et-pipelines-md-demande-a-la-couche-gpu-g-s1.md)
- [`067-les-mots-du-gpu-ecrits-une-fois-la-crate-t3dd-gpu-words`](amendements/067-les-mots-du-gpu-ecrits-une-fois-la-crate-t3dd-gpu-words.md)
- [`068-ce-que-gpu-l6-a-trouve-en-codant-les-pipelines-natifs`](amendements/068-ce-que-gpu-l6-a-trouve-en-codant-les-pipelines-natifs.md)
- [`069-les-ensembles-de-ressources-declarees-demandes-a-zero`](amendements/069-les-ensembles-de-ressources-declarees-demandes-a-zero.md)
- [`070-le-canal-du-journal-du-module-gpu-cite-par-sa-constante`](amendements/070-le-canal-du-journal-du-module-gpu-cite-par-sa-constante.md)
- [`071-le-sceau-des-shaders-le-mot-des-attaches-d-une-passe`](amendements/071-le-sceau-des-shaders-le-mot-des-attaches-d-une-passe.md)
- [`072-la-borne-d-une-attente-qu-un-essai-passe-a-la-carte-ecrite`](amendements/072-la-borne-d-une-attente-qu-un-essai-passe-a-la-carte-ecrite.md)
- [`073-la-longueur-d-un-envoi-d-essai-et-le-peripherique-du-module`](amendements/073-la-longueur-d-un-envoi-d-essai-et-le-peripherique-du-module.md)
- [`074-le-temps-de-la-carte-contrat-etalonnage-appariement`](amendements/074-le-temps-de-la-carte-contrat-etalonnage-appariement.md)
- [`075-le-verificateur-strict-premier-temps-de-gpu-l5-refus`](amendements/075-le-verificateur-strict-premier-temps-de-gpu-l5-refus.md)
- [`076-le-verificateur-strict-second-temps-de-gpu-l5-l-entree`](amendements/076-le-verificateur-strict-second-temps-de-gpu-l5-l-entree.md)
- [`077-ce-que-le-module-shader-attend-de-la-couche-reveil`](amendements/077-ce-que-le-module-shader-attend-de-la-couche-reveil.md)
- [`078-le-verificateur-strict-fin-de-gpu-l5-depot-de-fond-faits`](amendements/078-le-verificateur-strict-fin-de-gpu-l5-depot-de-fond-faits.md)
- [`079-gpu-pipelines-vie-ce-que-le-code-de-15-77-tient`](amendements/079-gpu-pipelines-vie-ce-que-le-code-de-15-77-tient.md)
