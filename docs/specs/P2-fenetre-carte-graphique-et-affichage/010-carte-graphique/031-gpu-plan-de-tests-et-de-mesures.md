# gpu — 12. Plan de tests et de mesures (partie 1/5)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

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
| `bench/gpu-enregistrement` (annoncé) | ns par commande enregistrée et encodée ; bande contre encodage direct ; 1, 4 et tous les workers ; Metal 4 contre Metal 3 ; coût fixe d'un command buffer natif et coût d'un mot, par API ; image dont toutes les bandes sont gardées, avec et sans tampons indirects réexécutés ; §15.2 : la réserve de libération par appel de la frontière contre par appel natif, et les allocations du système relevées par l'outil d'Apple sur une fenêtre d'images en régime | Q-2, `gpu.metal.api`, `gpu.tape.*`, `gpu.encode.min_block_words`, `gpu.metal.kept_tape_icb` | M2 Max |
| `bench/gpu-soumission` (annoncé) | temps processeur d'une soumission de 1 à 200 bandes ; sous Metal, retard de réveil d'une file qui n'est pas la plus ancienne et allocations du système par notification posée (outil d'Apple), modes `notify` et `slices` ; §15.2 : sous Metal 3, le coût d'un envoi avec son command buffer d'attente contre sans attente ; la réserve de libération de la soumission ; le parcours de la chaîne des cases de lecture ; les allocations du système sur une fenêtre d'images en régime ; §15.6 : sous Metal 3, une image encodée et soumise par 1, 4 et tous les workers, avec des command buffers à références retenues contre sans (le second sans rendu d'objet, pour la mesure seulement), temps processeur et allocations du système, par nombre d'objets nommés directement | cible du §6, `gpu.watch.metal_mode`, `gpu.watch.metal_slice_us` ; le retour éventuel du suivi de la fin des command buffers de Metal 3 (§3.12) | M2 Max |
| `bench/scene-immobile-gpu` (annoncé) | scène immobile sans redessin puis présentée à la cadence de l'écran : soumissions, réveils du fil de veille, temps GPU par seconde | C-5 côté GPU, `gpu.metal.kept_tape_icb` | M2 Max |
| `bench/prep-gpu-liaison` (B-GPU-1, après `metal-pont-L1`) | écriture d'une case, ajout et retrait d'un tas dans un ensemble de résidence, lecture par indice ; §15.2 : lecture de la table des objets avec le bit « prête » du mot d'état, validation de l'ensemble au point de service par nombre d'objets ajoutés et retirés | `gpu.table.*`, résidence | M2 Max ; Vulkan, D3D12 à venir |
| `bench/prep-gpu-barrieres` (B-GPU-2) | aucune coupure, par passe, par ressource ; suivi du pilote Metal 3 contre nos coupures | T-GPU-9, EX-15 | M2 Max |
| `bench/prep-gpu-files` (B-GPU-3) | deux files Metal 4 sur des paires de passes (bande passante contre calcul) | `gpu.queue.compute` sur Metal | M2 Max |
| `bench/prep-gpu-tuiles` (B-GPU-4) | passe à phases avec cibles sans mémoire contre passes séparées | T-GPU-8, C-10 | M2 Max |
| `bench/prep-gpu-alias` (B-GPU-5) et `bench/prep-gpu-sous-allocation` | placement avec alias contre ressources dédiées ; notre sous-allocateur contre `gpu-allocator` | `gpu.heap.*` | M2 Max |
| `bench/gpu-alias-controle` (annoncé, lot `metal-pont-L2` et ses pendants `vulkan-pont-L2`, `d3d12-pont-L2` ; DEC-253, retouches du §15.7) | temps processeur par image du contrôle des accès déclarés, **profil du jeu livré**, avec la recherche des ressources de la même plage d'un tas (`gpu.validate.aliases` à `true`) contre sans elle (`false`), sur les mêmes listes d'accès écrites à la main : une image de transitoires placées en alias (plusieurs ressources par plage, une à quatre files), et une image sans alias ; temps du contrôle et temps total de la soumission | P168 et le défaut de `gpu.validate.aliases` : si l'écart est **dans le bruit** (la règle des bancs du dépôt, `dev.bench.noise_iqr_permille`), un amendement ferme la limite (P168 passe à `contrôle`, le défaut à `true`) ; sinon P168 reste `non tenue`, le défaut reste `false`, et le chiffre est publié au rapport (DEC-253) ; aucun seuil d'autre sorte | M2 Max ; Vulkan, Direct3D 12 quand une machine les mesure |
| `bench/metal3-chaine-banc` (annoncé, lot `metal3-chaine-banc` ; §15.64, ligne 14) | temps de la carte par image sous Metal 3, à la machine de mesure, la chaîne des passes d'une file (chaque passe attend la fence de sa file à son ouverture) contre une fence par passe qui écrit (une coupure attend les fences des passes d'avant) : une image de passes de copie, de rendu et de calcul sans coupure entre elles, longues et courtes mêlées, puis une coupure ; nombre de messages de fence par image | la voie de Metal 3 : si l'écart de temps de carte est **dans le bruit** (la règle des bancs du dépôt, `dev.bench.noise_iqr_permille`), la chaîne reste ; sinon un amendement prend la fence par passe, ses messages bornés par le nombre de passes d'une image ; le chiffre est publié au rapport | M2 Max (Metal 3) |
| `bench/prep-gpu-indirect` (B-GPU-6) | lot indirect de 10³ à 10⁶ objets : tampon indirect encodé par le GPU contre dessins indirects un à un, en Metal 4 et en Metal 3 (plages de 16 384 commandes) ; niveau 2 (un pipeline par commande) contre niveau 1 | T-GPU-11, T-GPU-12 sur Metal | M2 Max ; autres bloqués |
| `bench/prep-gpu-marqueurs` (B-GPU-11) | coût des marqueurs de passe et des aides d'API ; rapport sur une panne provoquée | `gpu.diag.*` | M2 Max |
| `bench/gpu-sceau-shaders` (annoncé) | temps de chargement de N artefacts en P paquets avec et sans le sceau (P signatures, N empreintes), à 1 et à tous les workers de service ; latence ajoutée au rechargement à chaud d'un artefact | la forme du sceau (§3.14) ; la boucle d'un auteur de shaders | M2 Max |
| `bench/gpu-presentation-copie` (annoncé) | coût de l'entrée de l'image de sortie dans l'image acquise, à la résolution native : passe de rendu (couche en cible seule) contre copie (couche avec `framebufferOnly` faux, A12) ; §15.2 : sous AppKit, couche dans la vue fille contre couche posée sur la vue reçue (composition, latence de présentation) | `gpu.surface.final_copy` | M2 Max |
| `bench/offload` (annoncé) | stabilité du temps d'image avec et sans travaux de fond ; hystérésis | `offload.*` | M2 Max |
| B-GPU-7, B-GPU-8 | pipelines et shaders | à `shaders-et-pipelines.md` | — |
| B-GPU-9 | graphe immobile | à `render-graph.md` | — |
| B-GPU-10 | second GPU | **bloqué** : exige deux GPU | — |
| B-GPU-12 | rayons | P3c, P10 | — |

