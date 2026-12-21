# gpu — 14. Découpage en lots (partie 6/6)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

**`t3dd_gpu_kernels` n'a pas de script de build** (DEC-094) : ses noyaux sont compilés par
l'outillage de `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (la même voie que tous les shaders du moteur), et la
crate n'embarque que leurs artefacts et leur forme ; si ce design-là exige un script de build,
il le justifie chez lui.

**Les appels natifs de Metal, lot par lot** (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 18 : tout appel natif est dans
la frontière, et chacun a un lot de frontière, un seul ; « bloquée » : écrite, rend
`gpu.path_blocked` ou `module_not_chosen` là où Metal ne l'a pas) :

| Fonction | `metal-pont-L1`, première partie (écrite, puis reprise par la seconde) | `metal-pont-L1`, seconde partie | `metal-pont-L2`, et son fichier |
|----------|-------------------------------------------|---------------------------------|-----------------|
| F1, F5, F11 (sauf `is_ready`), F19 | toutes | — (F19 : l'attente unique de F3 couvre les valeurs armées) ; amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md) : `take_service_point` (F11) | — |
| F2 | première version | les cinq limites `gpu.objects.*`, `close_wait`, le plancher des cinq systèmes d'Apple (P2 ; amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) : tvOS 18 et visionOS 2 y entrent, le refus « non décidé » est retiré), la table remplie de la vue neutre | — |
| F3 | garde sans attente | l'ordre de destruction et l'attente unique bornée, le rendu des objets revenus en vol ; amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md) : le cœur partagé avec les surfaces vivantes, rendu par le dernier (P194) | — |
| F4 `lost`, `read_fault` | — | — | toutes (`diag.rs`) |
| F6 | tampons, textures, propres et placés | la marque « anneau d'envoi » et son refus des usages d'écriture | ressources réservées (`sparse.rs`), cibles sans mémoire (`memoryless.rs`) |
| F7 | vues de tampons et de textures | case réservée d'une vue de texture en attente de résidence, refus d'une vue de tampon sur un tampon pas prêt (P180 ; amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), ligne 9) | `create_sampler` (`sampler.rs`), vues de structures (`accel.rs`) |
| F8, F27 | — | — | toutes (`compile.rs`) ; *(amendement [`061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont`](amendements/061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont.md), G-R2)* : `verify_package` et la création des pipelines de rendu et de calcul à `metal-pont-dessin` (`seal.rs`, `pipeline.rs`) ; restent ici `create_pipeline_list`, les pipelines de maillage et de tuile, F27 |
| F9 | — | — | toutes (`accel.rs`) |
| F10 | — | — | toutes (`sparse.rs`) |
| F11 `is_ready`, F20 | rendu en deux temps des ressources propres | bit « prête » du mot d'état, une validation par point de service | — |
| F12 | — | `UploadRing`, `begin_region`, `upload_slice` (amendement 5, ligne 4) | `rewrite_before_submit`, `mailbox` (`mailbox.rs`) |
| F13 | première version | codes découpés (`gpu.readback_unavailable`, `gpu.readback_not_requested`, `gpu.readback_abandoned`), pas `READBACK_SLOT_ALIGNMENT` ; amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md) : `create_readback_ring`, `release_readback_ring` ; amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md) : `readback_slot`, `readback_slot_in`, `try_take`, le rang propre d'un anneau | — |
| F14, F32 | — | — | toutes (`diag.rs`) |
| F15 | `open_batch`, `recycle`, `discard` (code `gpu.pool_mismatch`) | `reserve_frame_pools`, `FramePool`, `BackgroundPool`, secours, emprunt, croissance, retour à l'origine en vol ; amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md) : réservoirs en `ArrayQueue`, `reserve_frame_pools` sur le tableau de l'appelant | `KeptPool` (`kept.rs`) |
| F16 | effacement (F16a, F16i), copies (F16h), copie vers une case (F16o) | coupures (F16j) ; chaîne des cases de lecture (F16o) ; alignements de P53 | *(amendement [`061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont`](amendements/061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont.md), G-R2)* : à `metal-pont-dessin`, le calcul, ses données poussées et le lancement direct et indirect, F16g (`compute.rs`), la passe de rendu avec profondeur, la pose de pipeline (F16b), les données poussées (F16c), le dessin (F16d), le dessin indirect d'un seul dessin (F16v, neuf) (`draw.rs`), les états de profondeur et de gabarit (`depth_stencil.rs`) ; restent ici : mesh (F16f, `mesh.rs`), tuiles et encodeur parallèle de Metal 3, P141 (`parallel.rs`) ; indirect, niveau 2 (F16e, F16q, F16u, `indirect.rs`) ; exécution d'un tampon gardé (F16n, `kept.rs`) ; structures (`accel.rs`) ; portées de temps (`counters.rs`) ; marqueurs et étiquettes (F16k, F16l, F16t, `diag.rs`) |
| F17 | `verify` | — | `encode_kept`, `encode_kept_icb` (`kept.rs`) |
| F18 | `submit` d'un lot | plusieurs lots par envoi, attentes à `submit`, command buffer d'attente de Metal 3, chaîne des cases suivie avant leur passage d'état ; amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md) : un `commit(_:count:)` par suite de lots sous Metal 4, le tableau dans la boîte du jeton | `resubmit_kept` (`kept.rs`) |
| F21 | — | `create_surface`, `configure`, `set_hdr_metadata`, `acquire`, `present`, `recreate`, `resize_layer`, `display_link` (l'essai `display_link_drawable_is_held_when_not_presented` de `metal-L1` en dépend) et les réglages de `DisplayLinkControl` (amendement 3), `presented_times` ; amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md) : `setAllowsNextDrawableTimeout`, `CACurrentMediaTime`, `presentedTime` des images gardées, l'espace de couleur (`setColorspace`, `NSColorSpace`, `CGColorSpace::with_name`), `residencySet`, `setPaused` du délégué, `exec_async` de la fin hors du fil principal, la taille et le format de l'image comparés à `present` | `wait_frame_latency`, `set_present_mode`, `release_unpresented`, bloquées sous Metal (`blocked.rs`) |
| F22 | — | — | `set_label` (`diag.rs`, avec les étiquettes de F16) ; `capture_begin`, `capture_end` (`capture.rs`) |
| F23 | — | — | toutes (`share.rs`) |
| F24 | — | — | toutes (`counters.rs`) |
| F25 | — | — | toutes (`budget.rs`) ; amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 211, accordé en place le 2026-12-01, validé par DEC-233 : `memory_budget` est écrit avant, au lot court `metal-pont-memoire` ; `metal-pont-L2` n'y ajoute que `watch_budget` s'il lui en faut un |
| F26 | — | — | toutes (`adapter_watch.rs`) |
| F28, F29, F30, F31 | — | — | bloquées sous Metal (`blocked.rs` ; F29 : contrat écrit, chemin en P4) |
| F34 (retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md)) | — | — | — : lot `metal-pont-xr`, après la porte de P1 (`compositor.rs`, sous l'option `xr`) ; F33 n'est pas sous Metal |

Le corps qui dit « lot `metal-L1` » pour le lien d'affichage (§3.20) parle de la lecture de
ses fiches, faite pour la latence, les fils et la fin du lien par le amendement [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md) (il reste à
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

Puis, de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` : la fenêtre (`t3dd_platform`), le fil de présentation et l'exemple
`p2-fenetre`, qui présente la mire par `GpuSurface::present`. **Six lots de ce design** (dont un
en parallèle dès le départ), **aucun shader requis**, parce que la mire entre dans l'image de
la couche par le chemin `copy` : envoyée, effacée et **copiée** (une copie d'encodeur de copie,
pas une passe de rendu). Ce chemin a deux conditions, lues dans la documentation d'Apple (A12)
et tenues par `metal-L1` : la couche est réglée avec `framebufferOnly` faux (Apple dit que cela
coûte, `bench/gpu-presentation-copie` le chiffrera), et l'image de sortie a **le même format de
pixels** et le même nombre d'échantillons que la couche (elle est créée au format de la couche).
Le premier triangle demande en plus `gpu-L6`, `gpu-L7`, `metal-pont-L2`, `metal-L2` et le
premier lot de `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` ; il permet aussi le chemin `compose`, qui rend à la
couche son réglage le plus rapide.

**Les deux autres réalisations suivent le même contrat, lot par lot** : `vulkan-pont-L1` et
`d3d12-pont-L1` peuvent partir dès la validation, en même temps que `metal-pont-L1` (une place
chacun, selon la conduite du chantier) ; `vulkan-L1` et `d3d12-L1` partent dès `gpu-L4`, comme
`metal-L1`, et jouent le même jeu de conformité en CI. Rien dans `t3dd_gpu` n'est écrit pour
Metal : la machine de mesure ne décide que de l'endroit où l'on **mesure** en premier.


