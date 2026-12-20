# Design — Fenêtre, entrées et présentation des images (`presentation`)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-27 |
| **Specs d'entrée** | `docs/specs/000-etudes/011-affichage-a-l-ecran-et-latence/etude-reference.md` (lue en entier, §1 à §16, le 2026-11-27) ; ce que `docs/specs/000-etudes/010-gpu/etude-reference.md` dit de la présentation (§5, §6 « Vulkan : présentation », « Acquisition du drawable Metal », CL-4, CL-5, Q-6, P-12) ; l'étude verrouillée `docs/specs/000-etudes/011-affichage-a-l-ecran-et-latence/etudes/etude-affichage-latence.md` (lue en entier) et sa ligne de `docs/specs/000-etudes/033-etat-de-l-art/001-etat-de-l-art.md` (§2.6) ; pour ce qu'elles demandent ici : `etude-code-de-jeu.md` §4.3 et §9.1, `etude-interface-jeu.md` §6, `etude-editeur.md` (T-EDI-6), `etude-usages-hors-jeu.md` (T-XR-1, T-XR-2) |
| **Crates concernées** | `t3dd_platform` (module `window` : les fenêtres, les écrans, la boucle des événements du système), `t3dd_input` (module `input` : les appareils, l'échantillonnage au plus tard, la carte d'entrées), `t3dd_present` (module `present` : le rythme, les images en vol, le limiteur, la présentation, les marqueurs de latence) ; demandées par ce design, toutes en couche 2 : `t3dd_vendor_latency` (module `vendor_latency`, les outils de faible latence des fabricants par le pilote), `t3dd_xr` (module `xr`) ; quatre crates-frontière (§10) : `t3dd_win32_bridge`, `t3dd_apple_bridge`, `t3dd_android_bridge`, `t3dd_openxr_bridge` |
| **Designs dont celui-ci dépend** | `gpu.md` (`VALIDÉ`, DEC-241, avec son `002-boucle-d-image/001-frame-sommaire-et-validation.md` A1 du 2026-11-27, tel qu'il est sur `develop` au commit `46184216` : §3.19, §3.20, §3.21, §3.23, §4, §9, §10 (marques P171 à P179), §13.6, §14, §15 relus ; ses lignes 10 à 18 acceptent les neuf premières demandes de ce design, sa ligne 19 rend la dixième au mainteneur ; son **amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)**, commit `0aac3b89`, relu pour ce qui touche ce design : la vue fille sous AppKit, `gpu.device.close_wait_ms`, la demande d'image après une ressource rendue prête, le refus de tvOS et de visionOS, ses questions 10 à 12 ; son **amendement [`003-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre`](amendements/003-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre.md)**, commit `6ccc01ea`, DEC-247 : le `DisplayLinkControl`, la destruction de la surface sur le fil principal, `request_all()` ; son **amendement [`004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image`](amendements/004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image.md)**, commit `5ea76bcc`, DEC-248 : le réveil du fil de présentation par le lien (`DisplayLinkSink`, `link_update`, `LinkUpdate`) et le refus d'une heure visée tant qu'un lien sert la surface, `gpu.surface.target_time_with_link` ; son **`002-boucle-d-image/001-frame-sommaire-et-validation.md` A5**, commit `855d2222`, DEC-249 : le cœur de l'appareil possédé avec ses surfaces (P194), les heures vraies d'affichage sous Metal par la garde des images présentées (P149, `gpu.metal.presented_times`, `gpu.timing.history_images`), `create_surface(target, desc)`, `gpu.stale_handle` et `gpu.surface.image_stale`, l'exclusion du lien et de la présentation à une heure, l'espace de couleur de la couche, la borne d'`acquire` sous Metal ; son §3.21 et DEC-241 pour la réouverture après une perte de la carte, `gpu.lost.policy = reopen` ; son **`002-boucle-d-image/001-frame-sommaire-et-validation.md` A7**, commit `235df3ed`, et ses retouches, commits `15d7e818` et `e458f819` (DEC-251, DEC-252), relus tels qu'ils sont sur `develop` à `e458f819` (§3.3, §3.5, §3.6, §3.20 « la session d'un casque », §4, §10 : F21, F33, F34, P113, P196 à P207 ; §12, §13.1, §13.3, §13.6, §14, §15) : tvOS 18 et visionOS 2 au plancher, la session d'un casque dans ses frontières de Vulkan et de Direct3D 12 (F33), le casque d'Apple dans sa frontière Metal (F34), le verrou carte par carte, la reprise après `gpu.queue_busy` ; ce design s'y accorde par son `002-boucle-d-image/001-frame-sommaire-et-validation.md` A2) ; `002-boucle-d-image/005-scene-immobile-et-latence.md` A13.91 (la demande d'image du système) et point 95 (f) (`LatePresentation` s'écrit en P2, avec `InputSinceBoundary`), et les lots `frame-accroche-entrees` et `frame-presentation-tardive` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md` ; `frame.md`, `core.md`, `ordonnanceur.md`, `commandes.md`, `reglages.md` (tous `VALIDÉ`, pris tels quels ; ce que ce design leur demande est au §13.6) |
| **Relecture de conformité** | première relecture du 2026-11-27 : « non conforme » (3 bloquants, 20 majeurs, 19 mineurs) ; ce brouillon les traite tous, écart par écart (voir le compte rendu de l'architecte) ; seconde relecture du 2026-11-28 : « non conforme, près du but » (0 bloquant, 6 majeurs, 15 mineurs), tous traités ; troisième relecture du 2026-11-28 : « non conforme » (0 bloquant, 4 majeurs, 6 mineurs), tous traités, en accord avec le amendement [`004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image`](amendements/004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image.md) de `gpu.md` ; quatrième relecture du 2026-11-28 : « non conforme » (0 bloquant, 3 majeurs, 4 mineurs, nés de la passe précédente), tous traités ; cinquième relecture du 2026-11-28 : « non conforme » (2 majeurs, 11 mineurs, dont un, m9, dans `gpu.md`), traités, sauf m9, une précision du nom d'un banc dans `gpu.md`, faite par l'agent qui conduit (`gpu.md` amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](../010-carte-graphique/amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md), ligne 17) ; cette dernière passe (deux règles, onze retouches de texte) relue par l'agent qui conduit le chantier, comme le cinquième contrôle le prévoyait ; soumis au mainteneur le 2026-11-28 |

Ce que ce design change pour le mainteneur, en une phrase : c'est lui qui **ouvre la
fenêtre**, qui lit le clavier, la souris, la manette et le toucher **au dernier moment**,
et qui montre chaque image à l'écran **au bon moment** : la sensation qu'un jeu répond tout
de suite et qu'il défile sans à-coups vient d'ici.


## Parties du document

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-01-1-objectifs-et-non-objectifs.md](012-presentation-objectifs-et-non-objectifs.md) | 86 | 1. Objectifs et non-objectifs |
| [02-01-2-exigences-reprises-des-specs.md](013-presentation-exigences-reprises-des-specs.md) | 97 | 2. Exigences reprises des specs … Ce que le brief et les études verrouillées imposent ici |
| [03-01-p1-3-architecture.md](014-presentation-architecture.md) | 60 | 3. Architecture … 3.1 Vue d'ensemble |
| [03-01-p2-3-2-ce-que-la-documentation-etablit.md](015-presentation-ce-que-la-documentation-etablit.md) | 89 | 3.2 Ce que la documentation établit (vérifié le 2026-11-27) |
| [03-01-p3-3-3-modules-au-choix-ou-socle-dec-10.md](016-presentation-modules-au-choix-ou-socle-dec-10.md) | 105 | 3.3 Modules au choix ou socle (DEC-101) … 3.5 Table des chemins (DEC-142, DEC-148) |
| [03-01-p4-3-6-les-fils-qui-recoit-qui-presente.md](017-presentation-les-fils-qui-recoit-qui-presente.md) | 250 | 3.6 Les fils : qui reçoit, qui présente, qui parle au système de fenêtres |
| [03-02-3-7-la-fenetre.md](018-presentation-la-fenetre.md) | 320 | 3.7 La fenêtre … 3.8 Les écrans |
| [03-03-p1-3-9-les-entrees-appareils-enregistre.md](019-presentation-les-entrees-appareils-enregistre.md) | 152 | 3.9 Les entrées : appareils, enregistrements, anneaux, heure |
| [03-03-p2-suite-les-manettes-gilrs-est-le-chem.md](020-presentation-suite-les-manettes-gilrs-est-le-chem.md) | 290 | suite : Les manettes. gilrs est le chemin commun de Linux (pile imposée, G1) ; ses valeurs, comme celles |
| [03-03-p3-3-10-l-echantillonnage-au-plus-tard.md](021-presentation-l-echantillonnage-au-plus-tard.md) | 207 | 3.10 L'échantillonnage au plus tard, et la carte d'entrées … 3.11 La caméra lue au dernier instant (T-LAT-3, T-LAT-14) |
| [03-04-p1-3-12-le-rythme-des-images.md](022-presentation-le-rythme-des-images.md) | 421 | 3.12 Le rythme des images … 3.13 La présentation |
| [03-04-p2-3-14-la-latence-mesuree-marqueurs-er.md](023-presentation-la-latence-mesuree-marqueurs-er.md) | 311 | 3.14 La latence mesurée : marqueurs, erreur d'animation, sources de saccade … 3.20 L'interface qu'une console remplit (DEC-148 point 4) |
| [04-01-4-api-publique.md](024-presentation-api-publique.md) | 174 | 4. API publique |
| [06-01-6-memoire.md](025-presentation-memoire.md) | 89 | 6. Mémoire |
| [09-01-p1-9-surface-de-commande.md](026-presentation-surface-de-commande.md) | 130 | 9. Surface de commande |
| [09-01-p2-reglages.md](027-presentation-reglages.md) | 148 | Réglages … Dans l'éditeur |
| [10-01-p1-frontieres-non-rust.md](028-presentation-frontieres-non-rust.md) | 170 | Frontières non Rust |
| [10-01-p2-annexe-du-10-la-surface-des-crates-f.md](029-presentation-annexe-du-10-la-surface-des-crates-f.md) | 94 | Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif (dossier DEC-086) |
| [10-01-p3-suite-l-audit-une-ligne-par-precondi.md](030-presentation-suite-l-audit-une-ligne-par-precondi.md) | 114 | suite : L'audit. Une ligne par précondition de l'appel natif que fait la fonction, et une ligne par |
| [12-01-12-plan-de-tests-et-de-mesures.md](031-presentation-plan-de-tests-et-de-mesures.md) | 301 | 12. Plan de tests et de mesures |
| [13-01-13-ecarts-risques-questions-ouvertes.md](032-presentation-ecarts-risques-questions-ouvertes.md) | 120 | 13. Écarts, risques, questions ouvertes … 13.3 Ce qui n'a pas pu être vérifié dans la documentation |
| [13-02-p1-13-4-questions-pour-le-mainteneur.md](033-presentation-questions-pour-le-mainteneur.md) | 438 | 13.4 Questions pour le mainteneur |
| [13-02-p2-suite-les-choix.md](034-presentation-suite-les-choix.md) | 149 | suite : Les choix. |
| [13-02-p3-suite-les-questions-de-gpu-md-dont-c.md](035-presentation-suite-les-questions-de-gpu-md-dont-c.md) | 16 | suite : Les questions de gpu.md dont ce design dépend (posées par son `002-boucle-d-image/001-frame-sommaire-et-validation.md` A2 ; tranchées par |
| [13-02-p4-13-5-questions-pour-le-lecteur-de-sp.md](036-presentation-questions-pour-le-lecteur-de-sp.md) | 12 | 13.5 Questions pour le lecteur de specs |
| [13-03-13-6-ce-que-ce-design-demande-aux-autr.md](037-presentation-ce-que-ce-design-demande-aux-autr.md) | 161 | 13.6 Ce que ce design demande aux autres designs |
| [14-01-p1-14-decoupage-en-lots.md](038-presentation-decoupage-en-lots.md) | 23 | 14. Découpage en lots |
| [14-01-p2-suite-regle-de-partage-des-fichiers.md](039-presentation-suite-regle-de-partage-des-fichiers.md) | 42 | suite : Règle de partage des fichiers (la même que gpu.md §14). Deux lots ne possèdent jamais le même |
| [14-01-p3-suite-lot-contenu-fichiers-possedes.md](040-presentation-suite-lot-contenu-fichiers-possedes.md) | 31 | suite : Lot / Contenu / Fichiers possédés / Dépend de / Critère de fin / |
| [14-01-p4-suite-le-premier-resultat-visible-un.md](041-presentation-suite-le-premier-resultat-visible-un.md) | 33 | suite : Le premier résultat visible : une fenêtre qui montre une image. Il faut, dans l'ordre, et rien |

## 1. Objectifs et non-objectifs
[01-01-1-objectifs-et-non-objectifs.md](012-presentation-objectifs-et-non-objectifs.md)
## 2. Exigences reprises des specs
[02-01-2-exigences-reprises-des-specs.md](013-presentation-exigences-reprises-des-specs.md)
### `presentation-et-latence.md` : les quinze exigences
[02-01-2-exigences-reprises-des-specs.md](013-presentation-exigences-reprises-des-specs.md)
### Les douze questions
[02-01-2-exigences-reprises-des-specs.md](013-presentation-exigences-reprises-des-specs.md)
### Les défauts locaux de la spec
[02-01-2-exigences-reprises-des-specs.md](013-presentation-exigences-reprises-des-specs.md)
### Ce que `rhi.md` demande de ce côté
[02-01-2-exigences-reprises-des-specs.md](013-presentation-exigences-reprises-des-specs.md)
### Ce que `gpu.md` §13.6 demande à ce design
[02-01-2-exigences-reprises-des-specs.md](013-presentation-exigences-reprises-des-specs.md)
### Ce que `frame.md` attend de P2
[02-01-2-exigences-reprises-des-specs.md](013-presentation-exigences-reprises-des-specs.md)
### Ce que le brief et les études verrouillées imposent ici
[02-01-2-exigences-reprises-des-specs.md](013-presentation-exigences-reprises-des-specs.md)
## 3. Architecture
[03-01-p1-3-architecture.md](014-presentation-architecture.md)
### 3.1 Vue d'ensemble
[03-01-p1-3-architecture.md](014-presentation-architecture.md)
### 3.2 Ce que la documentation établit (vérifié le 2026-11-27)
[03-01-p1-3-architecture.md](014-presentation-architecture.md)
### 3.3 Modules au choix ou socle (DEC-101)
[03-01-p1-3-architecture.md](014-presentation-architecture.md)
### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)
[03-01-p1-3-architecture.md](014-presentation-architecture.md)
### 3.5 Table des chemins (DEC-142, DEC-148)
[03-01-p1-3-architecture.md](014-presentation-architecture.md)
### 3.6 Les fils : qui reçoit, qui présente, qui parle au système de fenêtres
[03-01-p1-3-architecture.md](014-presentation-architecture.md)
### 3.7 La fenêtre
[03-02-3-7-la-fenetre.md](018-presentation-la-fenetre.md)
### 3.8 Les écrans
[03-02-3-7-la-fenetre.md](018-presentation-la-fenetre.md)
### 3.9 Les entrées : appareils, enregistrements, anneaux, heure
[03-03-p1-3-9-les-entrees-appareils-enregistre.md](019-presentation-les-entrees-appareils-enregistre.md)
### 3.10 L'échantillonnage au plus tard, et la carte d'entrées
[03-03-p1-3-9-les-entrees-appareils-enregistre.md](019-presentation-les-entrees-appareils-enregistre.md)
### 3.11 La caméra lue au dernier instant (T-LAT-3, T-LAT-14)
[03-03-p1-3-9-les-entrees-appareils-enregistre.md](019-presentation-les-entrees-appareils-enregistre.md)
### 3.12 Le rythme des images
[03-04-p1-3-12-le-rythme-des-images.md](022-presentation-le-rythme-des-images.md)
### 3.13 La présentation
[03-04-p1-3-12-le-rythme-des-images.md](022-presentation-le-rythme-des-images.md)
### 3.14 La latence mesurée : marqueurs, erreur d'animation, sources de saccade
[03-04-p1-3-12-le-rythme-des-images.md](022-presentation-le-rythme-des-images.md)
### 3.15 Une seule interface de « mode basse latence » (T-LAT-13, T-LAT-5, R3)
[03-04-p1-3-12-le-rythme-des-images.md](022-presentation-le-rythme-des-images.md)
### 3.16 Plusieurs fenêtres, l'éditeur, le processus du jeu
[03-04-p1-3-12-le-rythme-des-images.md](022-presentation-le-rythme-des-images.md)
### 3.17 Le module `xr` (T-XR-1, T-XR-2, T-XR-5 à T-XR-7)
[03-04-p1-3-12-le-rythme-des-images.md](022-presentation-le-rythme-des-images.md)
### 3.18 Réglages système d'accessibilité, zones sûres, curseur (T-UI-7, T-UI-9)
[03-04-p1-3-12-le-rythme-des-images.md](022-presentation-le-rythme-des-images.md)
### 3.19 Sans fenêtre
[03-04-p1-3-12-le-rythme-des-images.md](022-presentation-le-rythme-des-images.md)
### 3.20 L'interface qu'une console remplit (DEC-148 point 4)
[03-04-p1-3-12-le-rythme-des-images.md](022-presentation-le-rythme-des-images.md)
## 4. API publique
[04-01-4-api-publique.md](024-presentation-api-publique.md)
## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| boucle des événements, création et réglage des fenêtres, lecture des écrans, rappels de GameController et délégué du lien d'affichage (Apple : code de la frontière Metal, `force_push` puis `unpark` du fil de présentation), appels de la couche sur la surface prêtée (Apple : création et pose du lien, taille, destruction), réglages du lien par son `DisplayLinkControl` sans prêt (Apple : `set_paused`, `set_latency`, `set_rate_range`, appliqués par `source/display_link.rs`, appelé par `handoff.rs`) | `t3dd-window` (fil principal, `Main`) | à chaque événement du système ; à chaque lot de demandes ; sur avis des écrans ; à chaque mise à jour du lien tant qu'il n'est pas en pause ; jamais sur un minuteur au repos | anneaux à un écrivain ; file des demandes ; réveil de winit ; case de prêt de la surface ; puits du lien et `unpark` |
| datation et écriture d'un événement d'entrée | le producteur (fil principal, `t3dd-input-pad`, `t3dd-input-raw`, file principale d'Apple) | à l'arrivée | un enregistrement dans son anneau ; mots atomiques de la case de l'appareil |
| échantillonnage de la frontière, carte d'entrées, actions du pas | le worker du nœud 1 de la piste des entrées (`frame.md`) | au début de chaque pas | consommateur unique des anneaux ; écrit les actions du pas dans le monde de la piste (exclusif) |
| lecture du début de l'image, lecture avant la soumission | un worker de frame, nœuds exclusifs du lot d'image | à chaque image | lecture des mots atomiques, sans consommer |
| présentation tardive, verrou avant la soumission | idem (`LatePresentation` de `frame.md`, écrit en P2 par `frame-presentation-tardive`, point 95 (f)) | à chaque image | écriture du bloc de la caméra dans l'anneau d'envoi de l'image |
| attente du signal de l'écran, départ calculé, réveil du conducteur | `t3dd-present-<n>` | une fois par image visée | drapeau atomique « l'image peut partir » ; `WakeHandle` ; sous Apple, `link_update` (un `pop` du puits) avant et après chaque `park_timeout` (§3.6) |
| acquisition, présentation, heures d'affichage, marqueurs | `t3dd-present-<n>` | après chaque « image soumise » | anneau d'avis à un écrivain (le nœud après `SubmitTask`) ; jeton de soumission de `gpu.md` pour la petite soumission de la présentation |
| recréation de la surface | Apple : `resize_layer` par `t3dd-window` (surface prêtée), puis `recreate` par `t3dd-present-<n>` ; ailleurs : `t3dd-present-<n>` | hors de l'image, entre deux présentations | file des demandes ; case de prêt |
| décision du nombre d'images en vol, prévision du travail, mesure de la précision de l'attente | `t3dd-present-<n>` | à chaque image affichée ; calibration au démarrage, hors de l'image | histogrammes fixes du fil |
| manettes par GameInput (Windows ; amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) | `t3dd-input-raw`, seul lecteur ; les rappels de GameInput exécutés sur lui par son répartiteur | au signal de la poignée du répartiteur, seulement quand une lecture au-dessus du seuil ou un avis d'appareil arrive, et de nouveau sans attendre tant que `Dispatch` dit qu'il reste du travail ; avec un seuil de réveil posé (pas par défaut), aussi juste avant chaque frontière et chaque départ, tant que le jeu tourne ; poignée déclarée bloquée : seulement à ces visées, et toutes les `input.pad.rest_poll_ms` au repos (§3.9) | son anneau ; mots atomiques des cases |
| manettes par gilrs | `t3dd-input-pad` (seulement quand gilrs sert : Linux ; le repli de Windows) | à l'événement de gilrs, ou à son délai | son anneau |
| manettes XInput (Windows, en repli seulement) | `t3dd-input-raw`, seul lecteur | juste avant chaque frontière de pas et chaque départ d'image (`ReadAims`) ; au repos, toutes les `input.pad.rest_poll_ms` ; tant qu'une manette XInput est branchée | son anneau ; les instants visés, mots atomiques |
| sommeil de l'outil du fabricant | `t3dd-present-<n>` | avant le départ de l'image, quand l'outil sert | — |
| chorégraphe | `t3dd-android-vsync` | à chaque rappel | case du signal, réveil du fil de présentation |
| boucle du runtime de casque | `t3dd-xr-frame` | à chaque signal du runtime | source d'horloge extérieure de `frame.md` ; et la présentation de la sortie du casque : début, acquisition, présentation, fin de l'image, et leurs reprises bornées après `gpu.queue_busy` (§3.17, `002-boucle-d-image/001-frame-sommaire-et-validation.md` A2) |
| commandes `window.*`, `input.*`, `present.*` | le fil qui sert la commande ; écritures par anneau ; lectures par vues séquencées | hors de l'image | aucun verrou |
| rechargement de la carte d'entrées, carte effective d'un joueur après `input.row.*` ou `input.shape.set` | travail de fond (`Deferred`) puis échange au point de service | hors de l'image | échange de la carte au nœud S3 ; l'ancienne rendue quand ni frontière ni image en vol ne tient son époque (§3.10) |

**Place dans le recouvrement des étages (D3).** La simulation N + 1, la préparation de l'image N
et la carte graphique sur l'image N − 1 se recouvrent comme `frame.md` et `gpu.md` le disent ; ce
design n'ajoute **aucune** attente entre eux. La seule borne qu'il pose est celle des images en vol,
tenue par les compteurs (`completed`, `arm_wake`), jamais par une attente sur un fil de l'image.

**Points de synchronisation, et pourquoi chacun existe.** Le fil principal applique les demandes de
fenêtre parce que le système de fenêtres l'exige (W3, W4) ; la frontière est le seul consommateur
des anneaux parce qu'une entrée ne doit agir qu'une fois sur la simulation ; un seul fil à la fois
touche la surface parce qu'elle n'est pas `Sync` (`gpu.md` §3.20), et sous Apple le fil principal
la reçoit en prêt parce que les appels de la couche l'exigent (P154) ; la poignée de main de la
fenêtre retirée existe parce que le système libère la fenêtre native après le retour (§3.7).

## 6. Mémoire
[06-01-6-memoire.md](025-presentation-memoire.md)
## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | aucune donnée de jeu ici ; fenêtres, appareils et sorties sont des poignées générationnelles (`WindowId`, `AttachedDevice`) ; la seule possession partagée est celle de la fenêtre native, d'infrastructure, hors des données de jeu, une par fenêtre, visible (§3.7) | revue ; test `stale_window_handle_refused`, `device_slot_reused_with_new_generation` |
| D2 | oui | rien du jeu ne passe par le fil principal, qui ne fait que recevoir ; l'échantillonnage et la lecture de l'image sont des nœuds du graphe, sur les workers ; les fils de ce design dorment (`Sleeping`) et ne retirent aucun worker | revue ; `task.thread.list` ; `pump_runs_no_engine_task` |
| D3 | oui | aucune attente entre simulation, préparation et carte graphique ; la borne des images en vol par les compteurs, jamais par une attente (§3.12, §5) | `no_wait_on_frame_threads_for_present` (aucun appel bloquant sur un worker, sur le backend de référence) ; `bench/pacing` |
| D4 | oui | anneaux, cases et tables réservés ; aucune allocation de notre code en régime (§6) | tests d'allocation `input_path_allocates_nothing`, `gameinput_path_allocates_nothing` (`002-boucle-d-image/001-frame-sommaire-et-validation.md` A12), `present_loop_allocates_nothing`, `image_glance_allocates_nothing` (C-2) |
| D5 | non | sans objet : aucune réflexion à l'exécution ici ; les commandes et réglages sont déclarés par les macros de P1 | — |
| D6 | oui, en partie | les variantes de la passe finale (une par profil) et le noyau du verrou GPU sont compilés au chargement (contrat au §3.13) | compteur de `gpu.pipeline.status` après un changement de profil HDR en marche (`hdr_profile_change_compiles_nothing`) |
| D7 | non | sans objet : ce design ne dessine rien | — |
| D8 | non | sans objet : les coupures sont à `render-graph.md` ; la petite soumission de la présentation suit `gpu.md` | — |
| D9 | non | sans objet : aucun script ; la carte d'entrées est une donnée, sans logique | — |
| D10 | oui | la carte d'entrées se recharge à chaud, sans relancer ; le mode, le plafond, le profil se changent en marche | `input_map_reload_keeps_held_keys` ; `present_mode_change_without_restart` |
| D11 | oui, en partie | le jeu lancé par l'éditeur est un processus à part ; ses entrées lui arrivent par injection, son image par surface partagée (§3.16) | essai de P8 ; ici `injected_input_takes_the_real_path` |
| D12 | oui | une entrée devient une commande de jeu estampillée (joueur, source, numéro), le chemin du réseau dès P1 (`commandes.md` §3.16) ; plusieurs joueurs sur une machine par l'attache de leurs appareils et leurs lignes propres | `two_local_players_two_sources` ; rejeu `input_replay_is_exact` |
| D13 | oui | aucune lecture de fichier sur un fil de l'image : la carte se lit en travail de fond | revue ; `input_map_load_off_frame` |
| D14 | oui | trois petites crates en couche 2 et des frontières minces ; aucun générique public ; winit et gilrs derrière nos types | `dev.crate_graph.check` ; C-1 sur `t3dd_input` (crate feuille) |
| D15 | oui | **le cœur du design** : entrée lue à la frontière et au début de l'image, par le même chemin pour tous les genres, chaque borne écrite depuis l'arrivée (§3.10) ; caméra relue avant la soumission ; une image en vol par défaut quand le travail tient ; FIFO piloté sur le signal réel de l'écran ; cadence lue ; aucun lissage par défaut | **C-7** `bench/latence` ; **C-6** `bench/pacing` ; `input_age_same_for_every_kind` |
| D16 | oui | sans image neuve, rien n'est préparé ni présenté ; signaux de l'écran en pause ; fenêtre occultée sans image ; aucune relecture des écrans au repos ; les seuls réveils au repos sont ceux de la table du §6, chacun dit avec son coût | C-5 `bench/scene-immobile-gpu` (0 présentation sans image neuve ; réveils comptés un à un) ; `idle_present_thread_sleeps` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `LAT-F1` barrière à chaque image, une image de rendu et deux de recouvrement | aucune barrière : borne des images en vol par compteurs, une par défaut quand le travail tient, deux sinon, choisie à chaud (§3.12) | C-7 par nombre d'images en vol ; B1 |
| `LAT-F2` entrée lue une fois par image, jamais relue | lue à chaque frontière de pas et relue au début de l'image, puis avant la soumission (§3.10, §3.11) | `bench/latence` ; marqueurs (trois heures d'entrée par image) |
| `LAT-F3` événements différés vidés après la simulation sous macOS et Linux | un seul chemin pour tous les événements, consommé **avant** l'application des actions du pas (§3.10) | `input_age_same_for_every_kind` ; B6 |
| `LAT-F4` synchronisation par bascule inopérante | le rythme vient du vrai signal de chaque plateforme, et le chemin pris se lit ; un chemin sans signal se dit (`present.path.list`) | `present.path.list` sur chaque backend de CI ; B1 |
| `LAT-F5` boîte aux lettres présentée comme synchronisation, pilote naïf | `fifo_paced` par défaut ; `mailbox` seulement en repli visible (§3.13) | `present.status` (mode et raison) ; B2 |
| `LAT-F6` plafond sans phase, processeur brûlé | pas entier de la cadence de l'écran, ou plage variable moins une marge mesurée ; attente active bornée par un budget (§3.12) | C-6 ; B5 |
| `LAT-F7` attentes sans délai | toutes bornées, comptées, dites (§3.13) | `every_present_wait_is_bounded` |
| `LAT-F8` latence mesurable seulement avec un fournisseur, rien sous Metal | marqueurs du moteur sur toutes les plateformes, Metal compris (§3.14) | `bench/latence` sur Metal |
| `LAT-F9` aucune mise à jour tardive de la caméra | trois lectures, la seconde par défaut (§3.11) | `camera_relatched_before_submit` ; `bench/latence` (latence de la caméra contre celle du personnage) |
| `LAT-F10` allocations par image | aucune (§6) | C-2 |
| `LAT-F11` image complète sans changement | rien sans image neuve (§3.12) | C-5 |
| `LAT-F12` carte graphique vidée au redimensionnement | jamais : recréation hors de l'image, ancienne chaîne retirée (`gpu.md` §3.20) | `resize_never_waits_for_gpu_idle` |
| `LAT-F13` mode changé en silence par un état du jeu | aucun état du jeu ne change le mode ; tout changement se dit (§3.13) | `present_mode_change_is_announced` |
| `LAT-F14` cadence supposée à 60 Hz | lue sur chaque écran, suivie (§3.8) | `display_rate_read_not_assumed` (écran simulé à 144 Hz sur le backend de référence) |
| `LAT-F15` lissage de souris par défaut | éteint par défaut ; choisi dans le profil de source, par joueur (§3.10) | `mouse_smoothing_off_by_default` |
| `LAT-F16` image perdue non signalée sous Metal | comptée avec sa raison, sur tous les chemins (§3.13) | `lost_image_is_counted_with_reason` |
| `LAT-F17` souris brute sur le fil de jeu sous Windows | entrées brutes sur un fil dédié, lues par lots (§3.9) | B6 (souris à 8 000 Hz : temps processeur du fil, et des workers) |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins du §3.5. Identifiants
de `docs/regles/03-techniques-de-pointe/00-sommaire.md`.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-LAT-1` présentation : FIFO piloté à l'heure par défaut, MAILBOX en repli visible (amendé, DEC-158) | MUST | oui | `fifo_paced` par défaut, choix par capacité, mode effectif lisible (§3.13) | à mesurer ici (B2) ; ailleurs conçu sans être mesuré |
| `T-LAT-2` deux images en vol au plus, 1 ou 2 à chaud | MUST | oui | `present.images_in_flight = auto`, règle et hystérésis (§3.12) | à mesurer ici (B1) |
| `T-LAT-3` entrées brutes lues au plus tard ; late latching de la caméra | MUST | oui, et en écart pour la partie « à l'exécution » | frontière et début d'image (§3.10) ; verrou avant la soumission par défaut ; le verrou à l'exécution par la carte est écrit, pris quand sa règle est lue (§3.11) : **écart au §13.1** tant qu'il ne l'est pas | à mesurer ici (`bench/latence`) |
| `T-LAT-4` limiteur précis, attente en deux temps, sans valeur magique | MUST | oui | cadence visée par pas entier ou plage moins marge ; attente active bornée par un budget, marge tirée de la précision mesurée (§3.12) | à mesurer ici (B5) |
| `T-LAT-5` Reflex et Anti-Lag 2 par le pilote | MUST | oui | module `vendor_latency`, extensions de Vulkan par `gpu.md` F31, bibliothèques de Direct3D 12 chargées après lecture des licences (§3.15) | conçu sans être mesuré (aucun équivalent Apple) |
| `T-LAT-6` aucune compilation, allocation ni entrée-sortie bloquante pendant l'image | MUST | oui | §6 ; carte lue en fond ; variantes de la passe finale au chargement | à mesurer ici (C-2) |
| `T-LAT-8` pilote de rythme fondé sur l'heure réelle d'affichage | MUST | oui | `PacingClock` par plateforme (§3.12) | à mesurer ici (B1) |
| `T-LAT-9` attendre le système avant de lire l'entrée ; profondeur 1 ou 2 à chaud | MUST | oui | le signal de l'écran précède le départ de l'image, qui relit l'entrée (§3.12) | à mesurer ici (B2) |
| `T-LAT-10` entrée sur un fil dédié, datée, ordonnée, consommée à la frontière, relue au début de l'image ; aucun lissage ; test d'âge | MUST | oui | producteurs à anneaux (§3.9), frontière et lecture d'image (§3.10) ; le fil principal **est** le fil d'entrée des événements de fenêtre, dédié à cela | à mesurer ici (B6) |
| `T-LAT-11` fréquence variable : plafond calculé, jamais sous la plage ; écrans jusqu'à 480 Hz | MUST | oui | §3.12 | à mesurer ici (ProMotion, C-6) |
| `T-LAT-12` HDR par profils, tonalité au pic réel, blanc de papier | SHOULD | oui pour la détection, les profils, la reconfiguration et le blanc ; la passe de tonalité en P3c | §3.13 | vérifié à l'écran ici dès que la passe existe |
| `T-LAT-13` une seule interface de basse latence, marqueurs toujours posés | MUST | oui | `LatencyAssist`, chemin `engine` partout (§3.15) | à mesurer ici (B1) pour `engine` |
| `T-LAT-14` reprojection de rotation, éteinte par défaut | SHOULD | oui, écrite et éteinte | §3.11 ; demande le chemin `compose` | B3, après le premier shader |
| `T-LAT-15` images rendues et images affichées comptées à part | MUST | oui | compteurs du §3.13 | à mesurer ici |
| `T-LAT-16` latence par les marqueurs du moteur sur tous les chemins ; erreur d'animation ; export PresentMon | MUST | oui | §3.14 ; protocole de C-7 au §12 | à mesurer ici (Metal) |
| `T-CPU-17` attente précise propre à chaque plateforme | SHOULD | oui (fil de présentation) | `present.wait.method` ; minuteur réveillable de Windows dans la frontière, pris si B1 le demande | macOS à mesurer ici (B5) |
| `T-CPU-21` mode `follow_sim` | SHOULD | oui | `may_follow_sim` (§3.12) ; défaut par la mesure (TM-P1) | à mesurer ici |
| `T-JEU-11` couche d'intentions, carte d'entrées en données | MUST | oui, part de P2 | §3.10 : les gestes des éléments deviennent directement des commandes de jeu datées par pas ; la carte est une donnée rechargeable ; remappage par commandes | essais ; `prep-entrees-intentions` ; B10 |
| `T-JEU-13` échantillon relu au dernier instant ; une interface par plateforme | SHOULD | oui | §3.9, §3.10 | à mesurer ici (B6) |
| `T-NON-47` ni les noms ni le découpage d'une bibliothèque d'entrées qui suit le moteur étudié | à ne pas faire | tenu, et montré | §3.10, table « La forme retenue » : aucun objet « action » (la cible est la commande déjà déclarée) ; aucune pile de contextes (des situations en drapeaux, choisies par un test de masque, la plus précise l'emportant) ; aucune chaîne de modificateurs par liaison (un profil de source à champs fixes par manche et par joueur) ; aucun déclencheur évalué à chaque image (des gestes reconnus sur l'élément, à l'heure des événements) ; les ambiguïtés refusées au chargement ; chaque choix a sa raison et ce qu'il fait mieux, dans la table | revue de conformité ; B10 |
| `T-NON-51` une dépendance de manettes non vérifiée contre `deny.toml` | à ne pas faire | tenu | chaîne de gilrs relue (§10) ; la bibliothèque système de Linux posée en question ; GameInput (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) : aucune crate de plus (les liaisons sont écrites dans la frontière, sur `windows` 0.62.2, déjà dans `Cargo.lock`) ; la licence de son moteur d'exécution, hors de `deny.toml` parce qu'il n'est pas une crate, lue (GI2) et posée en question au mainteneur (question 9 du §13.4) | — |
| `T-UI-7` réglages système d'accessibilité lus | MUST | **en partie** : Windows, macOS et iOS en P2 ; Linux et Android écrits, sans lot en P2 (écart au §13.1) | faits `platform.a11y.*` de `reglages.md`, et `platform.a11y.screen_reader` demandé (§3.18) | conçu ; macOS non vérifié |
| `T-UI-9` manette, tactile, saisie de texte | MUST | **en partie** : manette, toucher et texte de bureau en P2 ; texte sous iOS et Android, stylet partout : chemins écrits, sans lot en P2 (écart au §13.1) | §3.9 ; table des chemins, lignes `[pen]`, `[text]` | conçu ; macOS à mesurer ici |
| `T-XR-4` rendu fovéal par le matériel, suivi du regard | SHOULD | pour sa part : le regard arrive comme un genre d'enregistrement, jamais journalisé ; la fovéation est à P3 | §3.17 | conçu |
| `T-XR-9` mélange avec les caméras du casque | NICE | écrit et bloqué sans casque : le mode de mélange du runtime se lit et se choisit (`xr.blend_mode`) | §3.17 | conçu sans être mesuré |
| `T-NON-8` chemins maison sur la carte graphique, graphes de travail au cœur | à ne pas faire | sans objet ici, tenu : ce design n'écrit aucun chemin sur la carte graphique ; la reprojection et le verrou à l'exécution passent par la passe composée et un noyau de `shaders-et-pipelines.md` | §3.11 | — |
| `T-NON-21` fovéation pilotée par le regard, reprojection à six degrés de liberté | à ne pas faire avant le conseil | tenu : ni l'une ni l'autre n'est écrite ; la reprojection est de rotation seule | §3.11, §3.17 | — |
| `T-EDI-6` une surface et un rythme par fenêtre, rien au repos | MUST | oui, part de P2 | §3.16 | `prep-editeur-fenetres` (P3b) |
| `T-XR-1` module `xr` | MUST | oui, écrit et bloqué sans casque ; la liaison graphique est écrite par `gpu.md` (amendement [`007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees`](amendements/007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees.md), F33), bloquée carte par carte d'ici la lecture de ses lignes d'audit (amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) | §3.17 | conçu sans être mesuré |
| `T-XR-2` chemin visionOS (DEC-184) | MUST | **écrit et bloqué** (amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) : visionOS au plancher (DEC-252) ; textures et boucle d'une image dans la frontière Metal de `gpu.md` (F34, lot `metal-pont-xr`) ; la part de ce design au §3.17 (lot `xr-L2`) ; la réception de la couche par une application en Rust **non établie** : écart au §13.1 | §3.17, §13.1 | conçu sans être mesuré ni compilé |
| `T-XR-5`, `T-XR-6`, `T-XR-7` rotation seule ; regard et mains jamais journalisés ; latence de la pose à la soumission | SHOULD, MUST, SHOULD | oui | §3.17 | conçu |
| `T-PV-4`, `T-PV-5` barrière de présentation de grappe | MUST, SHOULD | écrite et bloquée ; usage en P9c | §3.13 | conçu sans être mesuré |
| `T-NON-4` décalage de position avec remplissage | à ne pas faire | tenu | rotation seule (§3.11) | — |
| `T-PIL-2` mode sans fenêtre | MUST | oui | §3.19 | à mesurer ici (CI) |
| `T-RND-11` génération d'images, comptée à part | SHOULD (P3) | point d'accroche seulement | `frame_generation()`, compteurs rendus et affichés (§3.12, §3.13) | P3 |

### État de l'art

Règle : `docs/regles/03-techniques-de-pointe/00-sommaire.md`, « État de l'art à chaque design » (DEC-070).
Sources lues le 2026-11-27 (§3.2) ou reprises de l'étude verrouillée, dont les repères sont
gardés.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| lien d'affichage de Metal (image donnée, échéance de rendu, heure d'affichage estimée) | A3, Apple, macOS 14 et iOS 17 (2023), page lue le 2026-11-27 | une image démarrée tard et présentée à temps : latence ; cadence suivie sur ProMotion : régularité | oui | B1, B2 ; C-6, C-7 |
| heures de présentation de Vulkan, heure cible « pas avant » | K1, Khronos, ratifiée, révision du 2024-10-09 | rythme sur l'heure réelle, sans pilote naïf (contre LAT-F5) | oui | B2 (pilote réel requis) |
| attente de présentation 2 | K2, Khronos, ratifiée, 2025-05-30 | borne de la file sans attente aveugle | oui | B1 |
| maintenance des chaînes d'images (changer de mode sans recréer, rendre une image acquise) | K3, Khronos, ratifiée, 2025-03-31 | changement de mode sans recréation, donc sans saccade | oui, demandé à `gpu.md` | B2 |
| FIFO « le plus récent prêt » | K4 (S34), Khronos, 2024 | avec une heure visée, l'image la plus récente prête à chaque balayage, sans déchirure | oui, dans `fifo_paced` | B2 |
| chaîne d'échange de composition à heure cible, Windows 11 | M3, Microsoft | présenter à l'heure visée sous Windows, ce que DXGI n'offre pas | oui, demandé à `gpu.md`, chemin de Windows 11 | conçu sans être mesuré |
| horloge du compositeur, Windows 11 | M4, Microsoft | signal de rythme en fenêtré ; occultation dite | oui (frontière de Windows) | conçu sans être mesuré |
| chorégraphe à chronologies, Android 13 (API 33) | D1, Android | choisir la chronologie qu'on peut tenir ; heure d'affichage attendue | oui (frontière d'Android) | conçu sans être mesuré |
| entrées brutes tamponnées pour les souris à haute fréquence | M2 (S31), Microsoft, mise à jour 2026-03-18 ; S32 (souris à 8 000 Hz) | moins de processeur par événement, aucune perte | oui | B6 |
| GameInput sur PC (heures d'entrée du système, une API pour clavier, souris, manettes ; historique d'une demi-seconde par appareil ; répartition des rappels à la main ; moteur d'exécution livrable à côté du jeu depuis 4.0) | GI1 à GI9, Microsoft (NuGet 4.1.315 du 2026-11-23 ; pages du 2025-10-21 au 2026-10-29, lues le 2026-11-30) ; en-tête et bibliothèque statique sous MIT depuis 3.5 | sous Windows, une manette datée par le système, sans appui perdu de ce que l'appareil rapporte, sans réveil au repos de notre fait ; une API commune avec Xbox | **oui, pour les manettes, dès P2** (DEC-268, amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) ; le clavier et la souris restent aux entrées brutes (§11) ; sur Xbox, c'est l'API du kit ; **pendant P2, le repli sert vraisemblablement sur la plupart des machines Windows** (§13.1) | B6 et C-5 sur une machine Windows ; d'ici là, conçu sans être mesuré, compilé et essayé par la CI de Windows (aux portes ; avant chaque fusion seulement si la question 10 est tranchée (a), §13.1) |
| la synchronisation des entrées de GameInput (« Dynamic Latency Input ») | GI8 (sommaire des sujets avancés, page non lue en entier) | moins de latence sur les appareils qui la portent | **non lue** : à lire par le lot `entrees-gameinput`, puis pesée par B6 | B6 |
| horodatage des événements dans winit | W7, demande de fusion n° 4562, brouillon (2026-07-04) | heure du système pour tous les événements de fenêtre | **plus tard**, quand une version publiée la portera : `input.os_timestamp = auto` la prendra | B6 |
| Reflex 2 « Frame Warp » (déplacement de l'image finie juste avant l'envoi, trous remplis) | S9, NVIDIA, 2025-01-06 ; S10 | latence de la caméra | **non** pour le déplacement de position avec remplissage (brevets, T-NON-4) ; la rotation seule est la reprojection écrite et éteinte (§3.11) | B3 |
| couche de latence ouverte qui offre les extensions de Reflex et d'Anti-Lag sur toute carte | S14, 2026-05-18 | le principe du pilote de rythme hors du pilote | **non** comme dépendance (trop neuve, licence non donnée) ; son principe est celui de notre chemin `engine` | B1 |
| late latching (le GPU relit la pose dans un petit tampon à l'exécution) | S28, Meta | caméra relue au plus tard | oui, chemin `gpu` écrit, pris quand sa règle est lue (§3.11) | B3, `bench/latence` |
| erreur d'animation | S29b, PresentMon 2.0, 2024 | régularité vue, pas seulement la moyenne | oui (§3.14) | C-6 `bench/pacing` |
| variation régulière du temps d'image perçue | S30c, SIGGRAPH 2024 | justifie C-6 et la cadence en pas entier | oui (§3.12) | `bench/pacing` |
| plafond quelques images sous le haut de la plage variable | S18, Blur Busters (résumés seulement) | pas de latence de file du pilote au haut de la plage | oui, marge **mesurée** (§3.12) | B4 |
| une table de raccourcis à conditions sur des clés de contexte, sans pile (éditeurs de code) ; des boutons de face nommés par leur position (SDL3) | I5, Visual Studio Code ; I4, SDL3 (pages lues le 2026-11-27) | aucune résolution de priorité à l'exécution, un coût qui suit les événements ; une carte qui vaut pour toute manette à quatre boutons de face | oui, sous nos noms (situations, éléments par position, §3.10) | B10 |
| blanc de référence HDR à 203 cd/m² | H1, UIT-R BT.2408 (2017 ; édition de mars 2026), W3C (2026-09-07) | interface ni terne ni éblouissante en HDR : C-11 | oui, défaut du blanc de papier quand le système ne le donne pas | B7 |

### Notions tirées de Trillion3D

Aucune étude de `docs/references/` n'est listée pour ce design par `docs/regles/11-trillion3d.md`.
Une notion vient de l'étude de l'export web (`trillion3d-export-web.md`, EX-17), pesée ici :

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| les entrées d'un projet par **actions nommées** (axes, boutons) liées aux contrôles dans des données (cartes `.input.json`), pas par touche | **retenu** comme principe (des cibles nommées liées à des contrôles dans des données), avec notre forme (lignes vers des commandes, profils de source, situations, gestes) et notre format ; la correspondance avec les cartes de Trillion3D se fait à l'export (T3D-7) | `input_map_round_trips` ; l'export (P8b) |
| la boucle du web cadencée par la page, l'heure d'affichage non demandable | **sans objet en natif** : le natif a ses signaux d'écran ; à l'export, voir ci-dessous | — |

### Export web

Ce que ce système devient quand le jeu part vers le navigateur. Le natif n'est jamais bridé.

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| fenêtres | réduite | une seule : le canevas de la page ; plein écran par la demande du navigateur ; plusieurs fenêtres : refusées à l'export avec leur nom |
| clavier, souris, toucher | gardée | événements de pointeur et de clavier du navigateur ; souris brute par le verrou du pointeur ; heure de l'événement du navigateur |
| manettes | gardée | API Gamepad du navigateur, interrogée à l'échantillon |
| carte d'entrées | gardée | chemin 1 : convertie en carte de Trillion3D ; chemin 2 : la même donnée |
| rythme, heure visée | réduite | `requestAnimationFrame` cadence ; aucune heure visée ; l'export le dit |
| images en vol, mode, fréquence variable | perdue | le navigateur décide ; dit à l'export |
| limiteur | réduite | pas entier de la cadence de la page |
| HDR | réduite | selon le navigateur (canevas étendu : non vérifié) ; repli SDR dit |
| marqueurs de latence | réduite | heures de la page seulement ; aucune heure d'affichage rapportée |
| outils des fabricants | perdue | dit |
| `xr` | perdue en P2 | dit ; une voie WebXR se décide en P8b |
| réglages d'accessibilité | réduite | requêtes de média de la page (préférence de mouvement réduit) |

## 9. Surface de commande
[09-01-p1-9-surface-de-commande.md](026-presentation-surface-de-commande.md)
### Réglages
[09-01-p1-9-surface-de-commande.md](026-presentation-surface-de-commande.md)
### Dans l'éditeur
[09-01-p1-9-surface-de-commande.md](026-presentation-surface-de-commande.md)
## 10. Stack et dépendances

**Choix des bibliothèques, sur les trois critères de DEC-102.** Toutes les sources de cette section
ont été consultées le **2026-11-27** ; leurs adresses sont au §3.2 ou ci-dessous. La pile impose
winit 0.30 pour les fenêtres et gilrs 0.11 pour les manettes, et laisse « les entrées brutes
natives par OS si winit ne suffit pas » à trancher en P2 (`04-stack-imposee.md`) : ce paragraphe
le tranche.

| Besoin du moteur (et le chantier où il arrive) | winit 0.30.13 (imposée) | SDL3 par la crate `sdl3` (bibliothèque C) | nos couches natives par plateforme | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------------|---------------------------------------------|------------------------------------|-----------------------------------------------|
| fenêtres et boucle sur toutes les plateformes (P2) | offert (Win32, X11, Wayland, AppKit, UIKit, Android, Web ; W2) | offert (non vérifié aujourd'hui) | à écrire, une frontière par plateforme | — |
| heure du système sur les événements (EX-3, C-7) | **absent** (W7 : brouillon non fusionné) | non vérifié (lecture de la documentation de SDL3 non faite aujourd'hui) | offert là où le système la donne | chemins natifs ciblés (entrées brutes de Windows, GameController d'Apple), et l'heure de réception sur un fil qui ne fait rien d'autre ailleurs (§3.9) |
| souris brute | offert (W6) | offert (non vérifié) | offert | — |
| manettes | absent | offert (non vérifié) | à écrire | gilrs (imposée), plus les chemins natifs interrogés |
| écrans : plage variable, HDR | absent | non vérifié | offert | lecture native sûre sous macOS (A1) ; par `gpu.md` ailleurs |
| sûreté de l'interface | Rust sûr | liaisons d'une bibliothèque C, enveloppe sûre à évaluer | frontières à écrire partout | — |
| construction | Rust seul | une bibliothèque C à construire ou à trouver sur le système | Rust seul | — |
| licence | Apache-2.0 (W1) | Zlib (non relue aujourd'hui) | — | — |
| ce que changer toucherait | `t3dd_platform` seule : le reste du moteur ne voit que nos types (`WindowId`, `WindowNotice`, `DisplayInfo`, `InputRecord`) | idem | idem | — |

**Retenue : winit**, la pile imposée, sûre, sans bibliothèque C ; ses deux manques (l'heure du
système, les manettes) se comblent par des chemins natifs ciblés et par gilrs. SDL3 n'est pas
mesurée ni vérifiée aujourd'hui : l'écarter n'est pas un écart à la pile, la prendre en serait un, et
demanderait des chiffres.

| Besoin du moteur | gilrs 0.11.2 (imposée) | chemins natifs (GameInput sous Windows, amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md) ; GameController ; XInput par `rusty-xinput` en repli) | Si cela manque |
|------------------|------------------------|--------------------------------------------|----------------|
| manettes de tout genre, base de correspondances | offert (Windows, Linux, macOS, Web ; Android : non vérifié) | GameInput : Xbox, et les manettes HID que ses correspondances lisent, dont PlayStation, Switch Pro, Steam (GI1, GI9) ; GameController : celles qu'Apple reconnaît ; XInput : manettes à ce protocole seulement | sous Windows, le repli (XInput, gilrs pour le reste) quand GameInput manque ; ailleurs gilrs, lancé seulement tant qu'il sert |
| âge de l'entrée | sous Windows, jusqu'à 8 ms de l'interrogation de son fil (G2, GI10) ; son chemin XInput, 10 ms (G3) | GameInput : chaque lecture datée par le système et lue à son arrivée (comme une touche) ; GameController à la réception sur le fil principal ; XInput, en repli, lu juste avant chaque frontière de pas et chaque départ d'image (au plus l de plus qu'une touche, l mesuré) | dans le repli, `auto` prend le plus jeune des deux chemins (§3.9) |
| appui bref | sous Windows, perdu sans compte sous 8 ms (GI10) | GameInput : jamais perdu (historique d'une demi-seconde parcouru, GI7) ; XInput : perdu, compté | — |
| fils | trois fils à lui (G2) ; réveils au repos sous Windows (8 ms, même sans manette, GI10) | aucun de plus : GameInput et XInput tombent sur `t3dd-input-raw`, qui existe déjà ; GameInput rend ses rappels à ce fil par son répartiteur (GI8) | — |
| heure | heure murale (G2) ; noyau sous Linux | GameInput : heure du système (GI7) ; GameController : réception, ou heure du système si la fiche la donne ; XInput : heure de la lecture | — |
| licence | Apache-2.0/MIT (G1) | GameInput : son moteur d'exécution sous la licence de redistribution de Microsoft (GI2), hors de `deny.toml` (ce n'est pas une crate) : question 9 du §13.4 ; ses liaisons écrites par nous sur `windows` (MIT OR Apache-2.0) | — |

**Retenue : gilrs comme chemin commun de Linux, et les chemins natifs là où ils retirent de l'âge ;
sous Windows, GameInput (DEC-268), XInput et gilrs restant le repli quand il manque.**
**Écart chiffré à la pile imposée** (`04-stack-imposee.md`, point 4) : winit 0.30.13 ne donne
l'heure du système sur **aucune** des plateformes de bureau (W7) ; gilrs ajoute jusqu'à **8 ms**
d'âge sous Windows (G2), à comparer à une période de 8,3 ms à 120 Hz ; c'est pourquoi gilrs n'est,
sous Windows, que le repli de GameInput (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)). Ces chiffres viennent des sources, pas
d'une mesure : B6 mesure l'âge par chemin sur la machine de mesure, et sous Windows dès qu'une
machine existe.

**Licences, toute la chaîne, avec les options retenues** (relevées sur crates.io le 2026-11-27 pour
les crates nommées ; la résolution complète par `cargo deny` se fait au premier lot de chaque crate,
puisque ce design ne lance pas Cargo) :

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `winit` | 0.30.13 (la clé `0.30` du `Cargo.toml` racine ; la version exacte est fixée par le fichier de verrouillage au lot `fenetre-L1`, qui la relit) ; **pas pris sous tvOS ni visionOS**, où cette version n'a aucun chemin (W8 ; dépendance sous condition de la cible, amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) | sans défaut ; `rwh_06`, `x11`, `wayland`, `wayland-dlopen` ; **pas** de décorations dessinées par le client (`wayland-csd-adwaita`), qui tirent une pile de rendu de texte : le cadre de repli de `smithay-client-toolkit` sert | Apache-2.0 (W1) | par cible (W2) : `android-activity` 0.6.1 (MIT OR Apache-2.0), `ndk` 0.9 (MIT OR Apache-2.0), `smithay-client-toolkit` 0.19 (MIT), `xkbcommon-dl` 0.4.2 (MIT), `calloop`, `wayland-client`, `wayland-protocols`, `wayland-backend`, `x11-dl` (MIT, d'après leurs fiches : non relues une à une aujourd'hui), `x11rb` (MIT OR Apache-2.0, idem), `objc2` 0.5, `objc2-app-kit` 0.2, `objc2-foundation` 0.2, `objc2-ui-kit` 0.2, `block2` 0.5 (MIT ; Zlib OR Apache-2.0 OR MIT, idem), `core-foundation` 0.9, `core-graphics` 0.23 (MIT OR Apache-2.0, idem), `windows-sys` 0.52 (MIT OR Apache-2.0), `rustix` 0.38, `smol_str`, `tracing`, `dpi`, `cursor-icon`, `unicode-segmentation`, `ahash`, `memmap2`, `percent-encoding`, `raw-window-handle` 0.6 (licences permissives d'après leurs fiches, non relues une à une) | admise sous réserve de `cargo deny` au lot `fenetre-L1` ; **deux copies** des liaisons d'Apple (0.5 pour winit, 0.6 pour le reste du dépôt) : un coût de compilation (D14), dit au §13.2 |
| `gilrs` | 0.11.2 (dans le cache de la machine, pas encore dans `Cargo.lock`, `002-table-des-lots.md` ; sous Windows, le repli seulement, `002-boucle-d-image/001-frame-sommaire-et-validation.md` A12) | défaut (le chemin Windows.Gaming.Input sous Windows) ; **pas** l'option `xinput` de `gilrs-core` (son fil interroge à 10 ms, G3) | Apache-2.0/MIT (G1) | `gilrs-core` 0.6.8 (Apache-2.0/MIT) ; `fnv`, `log`, `uuid`, `vec_map` ; macOS : `objc2-io-kit` 0.3.2, `objc2-core-foundation` 0.3.2 ; Linux : `inotify`, `libc`, `nix` 0.31, `libudev-sys` 0.1.4 (MIT) ; Windows : `windows` (≤ 0.62) | crates : admises sous réserve de `cargo deny` ; **la bibliothèque système `libudev` que lie `libudev-sys` sous Linux est sous LGPL** (bibliothèque du système, **liée au lancement** : le programme ne démarre pas sans elle, à la différence du chargeur de Vulkan, chargé à la demande ; d'après le rôle de `libudev-sys`, dont le script de construction n'est pas relu aujourd'hui, lot `entrees-L3` ; hors de `deny.toml`) : **question 5 du §13.4** |
| `objc2-app-kit` | 0.3.2 | `NSScreen` seulement (A1) | Zlib OR Apache-2.0 OR MIT | celle du dépôt (`objc2` 0.6.5, `objc2-foundation` 0.3.2, `ordonnanceur.md` §10) | admise |
| `objc2-game-controller` | 0.3.2 (frontière d'Apple) | `GCMouse`, `GCKeyboard`, `GCController` et leurs entrées, `block2` | Zlib OR Apache-2.0 OR MIT (même famille ; fiche non relue aujourd'hui) | `block2` 0.6.2 (MIT, `gpu.md` §10) | admise sous réserve de `cargo deny` |
| `rusty-xinput` | 1.3.0 (`t3dd_input`, sous Windows seulement ; **le repli** de GameInput, amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md) ; ni dans `Cargo.lock` ni dans le cache de la machine : son téléchargement est celui qu'`entrees-L4` prévoit déjà, `002-table-des-lots.md`) | défaut | Zlib OR Apache-2.0 OR MIT (G4) | `winapi` 0.3 (MIT OR Apache-2.0, d'après sa fiche, non relue aujourd'hui) : une seconde liaison de Windows dans l'arbre, à côté de `windows` (temps de compilation, D14, non mesuré) | admise sous réserve de `cargo deny` et de la lecture de son source par `entrees-L4` (la façon dont elle charge la bibliothèque du système, contre une bibliothèque piégée ; les marques de sa poignée) ; si l'une ne tient pas, la lecture de XInput revient dans la frontière de Windows, avec son dossier |
| `windows` | 0.62.2 (frontière de Windows ; la clé du dépôt ; **déjà dans `Cargo.lock`**, avec `windows-core` 0.62.2 et `windows-interface` 0.59.3) | `Win32_UI_Input`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging` (dont l'avis d'arrivée des appareils), `Win32_Devices_Display`, `Win32_Graphics_Gdi`, `Win32_System_LibraryLoader`, `Win32_System_Threading`, `Win32_Foundation`, `Win32_UI_Accessibility`, `UI_ViewManagement` ; pour GameInput (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) : `Win32_Storage_FileSystem` (la version de fichier de chaque moteur d'exécution), `Win32_System_SystemInformation` (le dossier du système), et la macro qui déclare une interface COM (`windows::core::interface`, de `windows-interface` : qu'elle demande ou non une option de `windows`, `[à vérifier]` par le lot) ; **aucune option de plus ne tire une crate qui n'est pas déjà dans `Cargo.lock`** (`[à vérifier]` par `cargo deny` au lot) | MIT OR Apache-2.0 | celles de `gpu.md` §10 | admise |
| `ndk` | 0.9.0 (frontière d'Android ; aussi dans la chaîne de winit) | `looper` | MIT OR Apache-2.0 (d'après sa fiche, non relue aujourd'hui) | `ndk-sys` (MIT OR Apache-2.0, idem) | admise sous réserve de `cargo deny` |
| `openxr` | 0.22.0 (frontière OpenXR, module `xr` ; `t3dd_xr` en nomme aussi les types, sans option, pour passer l'instance et l'identifiant du système à `create_xr_session` de `gpu.md`, amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](../010-carte-graphique/amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)) | `loaded` (chargement du chargeur OpenXR à l'exécution) ; aucune liaison graphique ici : elles sont prises par les crates-frontière de Vulkan et de Direct3D 12 de `gpu.md` (question 8 (a), DEC-251 ; écrites par son `002-boucle-d-image/001-frame-sommaire-et-validation.md` A7, sous leur option `xr`, la même version sans ses options par défaut) | MIT OR Apache-2.0 (X1) | `openxr-sys`, `libloading` (ISC, `gpu.md` §10) | admise sous réserve de `cargo deny` |
| `raw-window-handle` | 0.6.2 | défaut | MIT OR Apache-2.0 OR Zlib | aucune | admise (déjà prise par `gpu.md`) |
| `rustix` | 1.1.6 (la clé du dépôt) | `thread`, `std`, `time` : le futex à échéance du fil de présentation sous Linux et Android | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | — | admise (déjà prise par `frame.md`) |
| bibliothèques des systèmes (AppKit, UIKit, GameController, QuartzCore, user32, xinput, dcomp, libandroid, libwayland, libX11, libxkbcommon, libudev, le chargeur OpenXR) | celles du système | — | licences des systèmes, non liées statiquement | — | hors de `deny.toml` ; `libudev` (LGPL, liée au lancement par gilrs sous Linux) **admise comme une bibliothèque du système** (question 5 (a) du §13.4, DEC-251 ; DEC-061 vise les crates livrées), dite au rapport de P2 |
| le moteur d'exécution de GameInput (Windows ; amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), DEC-268) | celui de la machine du joueur (Windows, ou le redistribuable installé), ou la copie livrée à côté du jeu : `GameInputRedist.dll` et `GameInputRawInputProxy.exe` du paquet NuGet `Microsoft.GameInput` 4.1.315 (GI1, GI4), **jamais lié** : chargé par son nom à l'exécution | — | **licence de redistribution de Microsoft** (GI2), propriétaire : ni MIT ni Apache ; hors de `deny.toml`, qui ne voit que les crates | — | **question 9 du §13.4, tranchée le 2026-11-30 (DEC-273)** : la licence est admise pour ces deux fichiers seulement, livrés à côté de chaque jeu Windows par l'export de P8, la licence jointe et l'auteur prévenu, un réglage du projet pour les retirer (§13.6) ; le moteur ne compile rien de Microsoft |
| l'en-tête C++ de GameInput et son chargeur statique (Windows), tels que le paquet les livre | ceux du même paquet | — | **MIT** depuis 3.5 (GI1 ; la mention dans l'en-tête même est `[à vérifier]` au téléchargement) | — | **lus, jamais compilés ni livrés** : l'en-tête donne l'ordre des méthodes de chaque interface et ses identifiants, que la frontière décrit en Rust (avec la mention MIT dans la crate, si l'en-tête la porte) ; le chargeur n'est pas lié, sa règle est refaite en Rust (§11) ; **le paquet est à télécharger : question 10 du §13.4** |

Aucune dépendance sous GPL, MPL ou CDLA dans les crates ; GameInput n'ajoute **aucune crate**
(amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)). Le poids à la compilation des crates
neuves (winit et sa chaîne, gilrs, `objc2-game-controller`, `openxr`) n'est **pas mesuré** ici :
le premier lot qui tire chacune publie son temps (`cargo build --timings`) et sa part dans la mesure
« crate feuille » de C-1.

### Frontières non Rust
[10-01-p1-frontieres-non-rust.md](028-presentation-frontieres-non-rust.md)

Lignes de tableau citant une dépendance, copiées ici pour les contrôles (le texte intact est dans la partie ci-dessus) :

| `objc2-foundation` 0.3.2, `NSNotificationCenter` (écrans, accessibilité de macOS) | https://docs.rs/objc2-foundation/latest/objc2_foundation/struct.NSNotificationCenter.html | les observateurs de notifications | les deux façons d'ajouter un observateur y sont **non sûres** (`addObserver_selector_name_object`, `addObserverForName_object_queue_usingBlock`) : FA4, dans la frontière d'Apple |
| `objc2-quartz-core`, lien d'affichage | A4 | création, délégué, pause sûrs | sa pose sur une boucle est non sûre (A4) et il vit avec la couche de la surface : il est dans la frontière Metal de `gpu.md` (§3.20, `display_link`), pas dans une frontière de ce design |
### Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif (dossier DEC-086)
[10-01-p1-frontieres-non-rust.md](028-presentation-frontieres-non-rust.md)
## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| un seul « pompage » des événements au début de chaque image | simple à raisonner (la spec le compte parmi ce qui est bien fait) | il lie l'âge de l'entrée à la cadence de l'image et fait vieillir ce qui arrive juste après lui (LAT-F2, LAT-F3) ; ici, la simulation lit à chaque frontière et l'image relit en début et avant la soumission |
| le conducteur reste sur le fil principal et vide les événements entre deux cycles | un fil de moins | un conducteur occupé à décider retarde la réception ; sous macOS et iOS, tout appel à une fenêtre doit de toute façon passer par le fil principal (W4) ; la règle unique « le fil principal ne fait que recevoir » vaut sur toutes les plateformes |
| la boucle des événements sur un fil dédié là où winit le permet (Windows, X11, Wayland, par `with_any_thread`, W3), le fil principal restant au conducteur | le conducteur sur le fil principal, comme en P1, sur ces plateformes ; un passage de fil de moins pour lui | deux règles selon la plateforme (sous macOS, iOS et Android, winit exige le fil principal) : deux manières de parler aux fenêtres, deux jeux d'essais, et un code de la façade qui dépend de la plateforme (DEC-117) ; le gain (aucun) ne se mesure pas : le conducteur dort sur son fil dédié comme sur le fil principal ; B6 pourrait rouvrir le choix si le fil principal y montrait un défaut |
| un fil d'entrée séparé du fil principal pour les événements de winit | « un fil dédié » à la lettre (T-LAT-10) | winit les livre sur le fil principal (W3) : un fil de plus ajouterait un passage et un réveil ; le fil principal **est** ce fil dédié, puisqu'il ne fait rien d'autre |
| une commande par événement, par la porte de `commandes.md` (lecture du JSON) | une seule entrée pour tout | à 8 000 Hz, une lecture et une validation par mouvement de souris ; et aucun moyen de sommer les axes sur le pas ; le chemin typé de la frontière garde l'estampille et l'ordre de la porte sans son coût (demande au §13.6) |
| les commandes de jeu produites par les producteurs, à l'arrivée | la latence la plus basse en apparence | la somme d'un axe sur le pas demanderait de changer une action déjà en file depuis un autre fil ; l'ordre entre producteurs ne serait plus total ; la frontière consomme de toute façon au même instant |
| deux lecteurs qui consomment le même anneau | la frontière et l'image liraient la même suite | un anneau à un écrivain n'a qu'un lecteur ; les sommes monotones et les derniers états donnent à l'image ce qu'il lui faut sans consommer |
| winit seul, sans chemin natif | aucune frontière | aucune heure du système (W7) ; sous Windows, les entrées brutes non tamponnées sur le fil de sa fenêtre |
| nos propres couches de fenêtres sur chaque système | l'heure du système partout, sans attendre winit | des milliers de lignes de frontière à la place d'une bibliothèque sûre et imposée ; **écartée par le mainteneur** (question 1 (a) du §13.4, DEC-251 : il garde winit) |
| SDL3 | fenêtres, entrées, manettes, heures, dans une bibliothèque | bibliothèque C à construire, non vérifiée aujourd'hui, écart à la pile qui demanderait des chiffres |
| gilrs seul pour les manettes | la pile imposée, rien à écrire | jusqu'à 8 ms d'âge sous Windows, et un appui plus bref perdu sans compte (G2, GI10) |
| MAILBOX par défaut (l'ancienne T-LAT-1) | aucune attente de la présentation | la carte rend des images jetées, et le rythme dépend d'un pilote naïf (LAT-F5) ; DEC-158 amende la technique |
| un limiteur qui dort sur un minuteur du conducteur | aucun signal de l'écran à lire | la précision de l'attente du conducteur est d'environ un quart de l'attente sous macOS (`frame.md` §3.5) : ce serait une saccade à chaque image ; le signal de l'écran la rend sans objet |
| deux images en vol toujours | plus de débit | une image de latence de plus quand le travail tient en une (S4) ; `auto` ne prend deux qu'à la mesure |
| présenter depuis un nœud du lot d'image | aucun fil de plus | l'acquisition attend sous Metal (`gpu.md` §3.2 P-12) : interdit sur un worker de l'image |
| rendre directement dans l'image acquise (`direct`) par défaut | une copie de moins | l'image s'acquiert **avant** le rendu, à l'opposé de « au dernier moment » ; pris seulement s'il est forcé |
| poser le lien d'affichage sur une boucle propre au fil de présentation | aucun passage par le fil principal | le fil de présentation attendrait dans la boucle d'Apple au lieu de son attente à lui, et ses autres réveils (image soumise, demandes) devraient y passer ; le fil principal, qui ne fait rien d'autre, sert le rappel avec pour seul écart son délai de réveil (non mesuré) ; B2 peut rouvrir le choix, mesure à l'appui |
| sous Apple, un rappel de ce design appelé par le délégué du lien à chaque image, pour réveiller le fil de présentation à sa façon | la présentation choisirait son moyen de réveil, et pourrait lire les heures dans le rappel | du code de ce design tournerait sur le fil principal à chaque image, et la frontière ne pourrait plus tenir « rien qui alloue, rien qui verrouille, rien qui attende » pour un code qu'elle ne connaît pas (`gpu.md` amendement [`004-deux-defauts-que-le-troisieme-controle-de-presentation`](../010-carte-graphique/amendements/004-deux-defauts-que-le-troisieme-controle-de-presentation.md), ligne 1) ; le `DisplayLinkSink`, qui ne porte que le fil à réveiller, suffit (§3.6) |
| sous Apple, un fil de présentation qui attendrait sur un canal borné à la place du puits (`recv_timeout`) | une attente de la bibliothèque standard, sans jeton à gérer | un fil qui attend s'inscrit sous le verrou du canal, que chaque dépôt du délégué prendrait alors sur le fil principal, à chaque image ; et ce fil ne pourrait plus attendre dans la même attente ses autres sources (avis, prêts, demandes) ; écarté aussi par `gpu.md` (amendement [`004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image`](amendements/004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image.md), ligne 1) |
| garder la surface vivante pendant une perte de la carte, pour laisser la dernière image à l'écran | la fenêtre ne montrerait pas un fond vide pendant la réouverture | la surface vit sur l'appareil perdu, qui doit se fermer avant de se rouvrir (`gpu.md` §3.21) ; la garder retiendrait l'appareil perdu ; la fenêtre, elle, est gardée (§3.7) |
| la caméra relue seulement au début de l'image | aucun nœud de plus | la durée de l'enregistrement et de l'encodage reste dans la latence de la caméra ; le verrou avant la soumission la retire pour un appel |
| le verrou de la caméra par la carte graphique par défaut | la caméra la plus fraîche | les règles de visibilité et de concurrence de l'écriture ne sont lues sur aucune API (§3.11) : promettre ce qu'aucun essai ne prouve est exclu |
| un lissage de la souris par défaut | des mouvements plus doux | latence et réponse non linéaire non choisies (LAT-F15, EX-12) |
| relire la liste des écrans à chaque image | les changements vus tout de suite | du travail à chaque image (D16) ; les avis du système, les événements de la fenêtre et le réveil après un repos suffisent |
| sonder la liste des écrans au repos, à intervalle | un écran branché vu même sans événement ni image | un réveil au repos (C-5, DEC-241) pour un changement qui n'importe qu'à la prochaine image ; là où le système donne un avis, il le donne sans réveil ; ailleurs, la relecture au réveil voit le changement à temps pour l'image qui suit |
| une couche d'entrées faite d'actions à part, de contextes empilés par priorité, de liaisons, de chaînes de modificateurs et de déclencheurs évalués à chaque image | la forme connue de plusieurs moteurs et bibliothèques (`etude-code-de-jeu.md` §4.3) | **exclue** (T-NON-47, DEC-206) ; et sur le fond : un second catalogue d'actions à tenir en accord avec celui des commandes, un ordre de pile qui décide à l'exécution, un coût par image qui suit le nombre d'actions et de liaisons, des durées mesurées au pas ; la forme du §3.10 retire les quatre |
| résoudre à l'exécution les conflits entre liaisons (la plus longue combinaison l'emporte, I3) | aucune erreur au chargement | une décision cachée, qui change selon ce qui est tenu ; ici, une ambiguïté se refuse au chargement en nommant les deux lignes, et le joueur la voit dans le menu de remappage |
| une zone morte par action (I2) | simple à déclarer | deux actions sur un même manche n'ont plus la même zone morte ; la zone morte est une propriété du manche physique du joueur : le profil de source |
| XInput par l'option `xinput` de gilrs | aucune lecture à écrire | son fil interroge toutes les 10 ms et sonde les cases vides chaque seconde (G3) : de l'âge, et des réveils au repos |
| dormir jusqu'au départ tardif sur toutes les plateformes, avec une marge fixe | un seul chemin | `frame.md` a mesuré un retard de réveil d'un quart de l'attente sous macOS, et aucune marge active ne suffit sous charge : une marge fixe ferait manquer des images ; ici, le signal de l'écran est le réveil, la marge vient de la précision mesurée, et l'image part au signal quand dormir ne gagne rien (§3.12) |
| une reprojection qui déplace aussi la position, avec remplissage | une caméra plus juste encore | brevets non lus par le conseil (T-NON-4) ; rotation seule |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) garder XInput et gilrs comme chemin des manettes sous Windows en P2 | aucune licence de Microsoft à lire, aucun fichier à livrer | au repos, jusqu'à 16 ms avant le premier appui sur une manette XInput ; un appui de moins de 8 ms perdu sans compte sur toute autre manette, et sur toutes dès qu'une telle manette est branchée (§13.1) ; **remplacé par GameInput** (DEC-268) ; gardé comme **repli** quand GameInput manque |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) les manettes HID par les entrées brutes, XInput gardé pour les manettes Xbox | aucun fichier à livrer ; le fil des entrées brutes existe déjà | l'option recommandée de la question des manettes ; **non retenue par le mainteneur** (DEC-268) ; elle demandait aussi une table des boutons par modèle, et sa propre part d'`unsafe` |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) lire GameInput à chaque frontière et à chaque départ (sa lecture courante), comme XInput | aucun rappel, aucun répartiteur | un appui entre deux lectures serait perdu, comme avec XInput, et le fil se réveillerait au repos ; l'historique d'une demi-seconde, parcouru au réveil, retire les deux (GI7) |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) laisser GameInput exécuter ses rappels sur son propre fil (le mode par défaut) | rien à attendre de notre côté | un fil de plus, hors de l'ordonnanceur, à une priorité que nous ne réglons pas (GI8), et un passage de fil par lecture ; le répartiteur rend ce travail à `t3dd-input-raw`, qui existe déjà |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) mettre GameInput dans une cinquième crate-frontière | un audit à part | sa poignée d'attente devrait sortir d'une frontière pour entrer dans la boucle de FW2, de l'autre : un objet natif hors de sa frontière ; dans `t3dd_win32_bridge`, elle n'en sort jamais |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) lier le chargeur `gameinput.lib` (MIT) | la règle de Microsoft telle quelle | une bibliothèque statique C++ et sa bibliothèque d'exécution dans chaque construction, téléchargées à la construction ; la règle tient en une fonction, refaite dans FW7 |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) charger GameInput seulement au premier avis d'arrivée d'un appareil de jeu | rien de chargé sans manette | une manette Xbox passe par ses pilotes à elle (GI9), dont l'avis n'est pas lu : une manette risquerait de n'être jamais vue ; chargé à l'allumage, GameInput ne réveille rien sans lecture (§6) |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)) le clavier et la souris par GameInput aussi | l'heure du système pour eux aussi | DEC-268 porte sur les manettes ; leur chemin natif existe (entrées brutes, §3.9) ; le moteur d'exécution livré à côté du jeu lit le clavier et la souris par un processus d'aide, ou dans le processus (GI4), au risque de prendre l'inscription des entrées brutes (PW44) ; à peser par B6 sur une machine Windows |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 11) vider toute la file à chaque réveil (`Dispatch` repris en boucle jusqu'à ce qu'il rende faux), sans quote-part | une seule règle, et aucun besoin de dire « rappelle-moi » à la boucle | une rafale de GameInput (une manette qui se branche, plusieurs manettes à 1 000 Hz) retiendrait les messages du fil, dont la souris brute, aussi longtemps que la file : la quote-part et `Rearm::Again` bornent ce retard à une tranche |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 11) une poignée déclarée bloquée mène au repli (XInput et gilrs) | un chemin déjà écrit | le repli perd des appuis brefs (§13.1) là où GameInput, lu aux visées, n'en perd aucun tant que deux visées sont à moins d'une demi-seconde ; les visées existent déjà pour le seuil de réveil |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 12) décharger la bibliothèque de GameInput à l'arrêt d'`input`, après la dernière interface | rien ne reste chargé d'un module éteint (DEC-101) | rien n'écrit qu'aucun fil du moteur d'exécution n'exécute plus son code à ce moment (GI12) : décharger serait un comportement indéfini possible depuis une fonction sûre ; le coût de la garder (la bibliothèque en mémoire, ses fils éventuels) est dit au §13.1 |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 14) une zone morte de bruit au producteur (recentrer à 0 toute valeur proche du centre) | une manette posée ne réveillerait plus rien, même bruitée au-delà du plancher | elle change la valeur lue (EX-12 : rien de tel par défaut), et la zone morte est un choix du jeu, par joueur, dans la carte (§3.10) ; le plancher de changement ne change aucune valeur |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 26 ; remplace la ligne « un seuil de réveil nul par défaut » du point 14) un seuil de réveil de GameInput posé au plancher par défaut | une manette posée sous le plancher ne réveillerait même plus le fil | la référence à laquelle GameInput compare le seuil n'est pas écrite (GI12) : un retour au neutre par petits pas pourrait ne déclencher aucun rappel, et la case garderait au repos une valeur fausse, ce que le plancher de réveil refuse ; il sera posé par amendement quand l'en-tête et B6 l'auront lu |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 26) le plancher comme seuil de valeur (la case n'avance que si l'écart dépasse le plancher), la forme du point 14 | une manette posée ne change rien, nulle part | une valeur fausse peut rester pour toujours : une gâchette relâchée pas à pas, sur un octet, reste lue à 1/255, et un jeu qui teste « gâchette > 0 » la voit appuyée (quatrième conformité, M-P1) ; la case reçoit donc toujours la valeur exacte, et le plancher ne décide que de l'événement |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 26) le plancher sur les seuls chemins de Windows | moins de lots touchés | la même manette rendrait d'autres événements sous macOS, Linux ou Android, et un réglage au nom général n'agirait que sous Windows (DEC-148) ; la fonction coûte une comparaison |
| (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 14) ne compter comme neuf, au conducteur, qu'un enregistrement qui change la carte d'entrées (après la zone morte) | une manette posée ne ferait jamais dessiner | la carte s'applique à la frontière du pas, après le critère du neuf de `frame.md` ; il faudrait appliquer la carte de chaque joueur avant de décider de réveiller, sur le fil de chaque producteur : un second chemin de la carte ; le plancher suffit au cas mesuré, et C-5 dira s'il faut plus |
| (amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) sous tvOS et visionOS, prendre winit 0.31 en préversion (W8) | une fenêtre sous ces deux systèmes tout de suite, et une seule copie des liaisons d'Apple | une dépendance en préversion change sans contrat ; tout le reste du design s'appuie sur la 0.30.13 ; ces deux systèmes ne sont pas compilés de toute façon (`gpu.md` §13.1) : l'écart du §13.1 attend une version stable |
| (amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) sous tvOS et visionOS, écrire notre propre chemin d'UIKit en attendant winit | une fenêtre sans attendre | la question 1 (a) (DEC-251) garde winit et écarte nos propres couches de fenêtres ; une frontière de plus, à auditer, pour un chemin que winit portera |
| (amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) la couche du casque d'Apple reçue par la frontière d'Apple de ce design, puis passée à `gpu.md` comme une simple valeur | une crate-frontière de ce design reçoit déjà ce que le système donne au fil principal | c'est la voie (a) que DEC-251 a écartée : un pointeur natif hors de la frontière qui l'emploie ; la couche reçue va tout droit à la frontière Metal (§3.17, §13.6) |
| (amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)) un fil de présentation `t3dd-present-<n>` pour la sortie d'un casque, à côté de `t3dd-xr-frame` | la même règle que pour une fenêtre | l'attente d'image, le flot et la boucle de la couche ne sont pas marqués `Send` (`gpu.md` §13.3, P205) ; deux fils devraient s'échanger chaque image dans l'ordre attendre, commencer, acquérir, présenter, finir : un passage et un réveil de plus par image, près de l'échéance du runtime ; un seul fil les tient tous (§3.6, §3.17) |

## 12. Plan de tests et de mesures
[12-01-12-plan-de-tests-et-de-mesures.md](031-presentation-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[13-01-13-ecarts-risques-questions-ouvertes.md](032-presentation-ecarts-risques-questions-ouvertes.md)
### 13.1 Écarts au brief ou aux règles
[13-01-13-ecarts-risques-questions-ouvertes.md](032-presentation-ecarts-risques-questions-ouvertes.md)
### 13.2 Risques, et ce qui les lève
[13-01-13-ecarts-risques-questions-ouvertes.md](032-presentation-ecarts-risques-questions-ouvertes.md)
### 13.3 Ce qui n'a pas pu être vérifié dans la documentation
[13-01-13-ecarts-risques-questions-ouvertes.md](032-presentation-ecarts-risques-questions-ouvertes.md)
### 13.4 Questions pour le mainteneur
[13-02-p1-13-4-questions-pour-le-mainteneur.md](033-presentation-questions-pour-le-mainteneur.md)
### 13.5 Questions pour le lecteur de specs
[13-02-p1-13-4-questions-pour-le-mainteneur.md](033-presentation-questions-pour-le-mainteneur.md)
### 13.6 Ce que ce design demande aux autres designs
[13-03-13-6-ce-que-ce-design-demande-aux-autr.md](037-presentation-ce-que-ce-design-demande-aux-autr.md)
## 14. Découpage en lots
[14-01-p1-14-decoupage-en-lots.md](038-presentation-decoupage-en-lots.md)
## 15. Précisions apportées par les lots

Les précisions sont rangées en sections amendement [`001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4.md) à amendement [`039-les-noms-des-producteurs-de-input-status-ecrits-une-fois`](amendements/039-les-noms-des-producteurs-de-input-status-ecrits-une-fois.md), une par ancien amendement, dans l'ordre où elles ont été écrites. Là où une section dit autre chose qu'une section plus ancienne ou que les §1 à §14, la plus récente fait foi. L'index dit en une ligne ce que porte chaque fichier :

| Fichier | Sections | Lignes |
|---|---|---|

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-29
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-29 (DEC-251) ; lignes écrites à sa demande par l'agent qui conduit (DEC-225). Ses réponses aux huit questions du §13.4, toutes par questionnaire le même jour, toutes l'option recommandée : 1 (a) dater une touche à sa réception, l'heure du système là où un chemin natif la donne (à sa question « winit, c'est quoi, et il n'y a pas mieux ? », la comparaison du §10 lui a été dite : il garde winit) ; 2 (a) le module des outils de faible latence des fabricants pris par défaut pour un jeu, l'outil du fabricant quand le pilote l'offre, notre pilote de rythme sinon ; 3 (a) le seuil de C-7 : médiane au plus 1,5 période d'écran et p99 au plus 2,5 périodes ; 4 (a) les bibliothèques livrées avec le jeu (XeLL, GameInput) : pas en P2 ; 5 (a) `libudev` admise comme une bibliothèque du système, dite au rapport ; 6 (a) l'écart sur la caméra relue par la carte accepté pour la porte de P2 ; 7 (a) les quatre crates-frontière de ce design attendent la porte de P1 (DEC-242 n'est pas étendue) ; 8 (a) la liaison d'OpenXR se fait dans les crates-frontière de `gpu.md`. Un amendement porte ces réponses au corps du design. Aucun code de ses crates avant la porte de P1.

Précisions écrites par les lots (amendement [`001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4.md) à amendement [`039-les-noms-des-producteurs-de-input-status-ecrits-une-fois`](amendements/039-les-noms-des-producteurs-de-input-status-ecrits-une-fois.md)). Une ligne par validation, recopiée de l'en-tête de l'ancien texte ; « ancien amendement » donne la correspondance avec les anciens renvois.

- 2026-11-29 : amendement [`001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4.md) (ancien amendement 1) : validées par DEC-251, toutes par l'option.
- 2026-11-29 : amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md) (ancien amendement 2) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-11-29 : amendement [`003-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre`](amendements/003-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre.md) (ancien amendement 3) : DEC-258, décision du mainteneur.
- 2026-11-29 : amendement [`004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image`](amendements/004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image.md) (ancien amendement 4) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-11-29 : amendement [`005-le-contrat-des-modules-repris`](amendements/005-le-contrat-des-modules-repris.md) (ancien amendement 5) : validé par DEC-233.
- 2026-11-29 : amendement [`006-l-amorcage-des-fils-qui-appellent-la-frontiere-de-la-carte`](amendements/006-l-amorcage-des-fils-qui-appellent-la-frontiere-de-la-carte.md) (ancien amendement 6) : validé par DEC-233.
- 2026-11-29 : amendement [`007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees`](amendements/007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees.md) (ancien amendement 7) : validé par DEC-233.
- 2026-11-29 : amendement [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](amendements/008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md) (ancien amendement 8) : validé par DEC-233.
- 2026-11-30 : amendement [`009-la-reponse-du-mainteneur-au-controle-des-specs`](amendements/009-la-reponse-du-mainteneur-au-controle-des-specs.md) (ancien amendement 9) : validé par DEC-233 et DEC-263 après sa conformité.
- 2026-11-30 : amendement [`010-les-retouches-demandees-par-la-conformite-du-controle`](amendements/010-les-retouches-demandees-par-la-conformite-du-controle.md) (ancien amendement 10) : validé par DEC-233 après sa conformité.
- 2026-11-30 : amendement [`011-les-retouches-de-la-seconde-conformite-du-controle-des-specs`](amendements/011-les-retouches-de-la-seconde-conformite-du-controle-des-specs.md) (ancien amendement 11) : validé par DEC-233 après sa conformité.
- 2026-11-30 : amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md) (ancien amendement 12) : la décision est celle du mainteneur, DEC-268 ; texte validé par DEC-233 après sa conformité, sauf le point 30 et la ligne DEC-101 du §13.1, qui attendent la réponse du mainteneur à la question 11.
- 2026-11-30 : amendement [`013-le-balayage-de-la-colonne-destructrice-du-9`](amendements/013-le-balayage-de-la-colonne-destructrice-du-9.md) (ancien amendement 13) : points 1 à 3 validés par DEC-233 et DEC-270 après leur conformité ; point 4 validé par DEC-233 après sa conformité.
- 2026-11-30 : amendement [`014-les-surfaces-du-systeme-dec-275`](amendements/014-les-surfaces-du-systeme-dec-275.md) (ancien amendement 14) : DEC-275 ; il attend la validation du mainteneur.
- 2026-12-01 : amendement [`015-les-boutons-du-systeme-a-gauche-de-notre-en-tete`](amendements/015-les-boutons-du-systeme-a-gauche-de-notre-en-tete.md) (ancien amendement 15) : validé par le mainteneur, questionnaire du 2026-12-01 (DEC-281) ; brouillon de l'architecte, à valider par le mainteneur.
- 2026-12-03 : amendement [`016-le-plein-ecran-du-systeme-l-en-tete-entier-ses-trois-boutons`](amendements/016-le-plein-ecran-du-systeme-l-en-tete-entier-ses-trois-boutons.md) (ancien amendement 16) : validé par le mainteneur le 2026-12-03 (questionnaire de 1 h 10 : « Je valide ») : capacité neuve, comme le amendement [`015-les-boutons-du-systeme-a-gauche-de-notre-en-tete`](amendements/015-les-boutons-du-systeme-a-gauche-de-notre-en-tete.md), DEC-281.
- 2026-12-03 : amendement [`017-les-textes-que-le-systeme-dessine-pour-nous-parlent`](amendements/017-les-textes-que-le-systeme-dessine-pour-nous-parlent.md) (ancien amendement 17) : validé par DEC-233 après neuf lectures de sa conformité, ses écarts versés ; question 20 répondue le 2026-12-03, « Laisser le Mac décider » (option 3), l'amendement accordé en place le même jour.
- 2026-12-04 : amendement [`018-l-accord-a-la-forme-de-la-surface-de-gpu`](amendements/018-l-accord-a-la-forme-de-la-surface-de-gpu.md) (ancien amendement 18) : validé par DEC-233 le 2026-12-04 après huit lectures de sa conformité (`presentation-amendement-18-surface-conformite-2026-12-03.md`, puis `-2` à `-8-2026-12-03.md`), le seul mineur de la huitième versé (`0b1a1b83b`) ; DEC-264 : le chemin `compose` change de lot (ligne 7), et la règle « k + 1 posée par `configure` » de `present.layer_images` est gardée, par une demande à `gpu.md` (ligne 9, `gpu.md` amendement [`017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous`](../010-carte-graphique/amendements/017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous.md)).
- 2026-12-04 : amendement [`019-les-renvois-de-ce-design-changes-par-core`](amendements/019-les-renvois-de-ce-design-changes-par-core.md) (ancien amendement 19) : validé par : DEC-233, avec `core.md` amendement [`027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade.md), le 2026-12-04.
- 2026-12-05 : amendement [`020-les-deux-essais-confies-par-gpu-md-au-critere-de-fin`](amendements/020-les-deux-essais-confies-par-gpu-md-au-critere-de-fin.md) (ancien amendement 20) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, avec `gpu.md` amendement [`030-l-essai-presents-alone-give-their-reserves-back-sur-la-carte`](../010-carte-graphique/amendements/030-l-essai-presents-alone-give-their-reserves-back-sur-la-carte.md), après trois lectures de leur conformité, les corrections de la troisième versées mot pour mot et relues par l'agent qui conduit.
- 2026-12-08 : amendement [`021-le-nom-du-module-des-entrees`](amendements/021-le-nom-du-module-des-entrees.md) (ancien amendement 21) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après trois tours de relecture complète (les dernières retouches lues par lui, DEC-243) et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/e2-reglages-suivis-conformite-2026-12-08.md`, tout versé à `5855f1c0a`).
- 2026-12-08 : amendement [`022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design`](amendements/022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design.md) (ancien amendement 22) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après trois tours de relecture complète, la conformité finale, trois tours de relecture de ses ajouts et les dernières retouches lues par le conducteur.
- 2026-12-09 : amendement [`023-comment-present-pose-ses-etages-et-atteint-l-appareil`](amendements/023-comment-present-pose-ses-etages-et-atteint-l-appareil.md) (ancien amendement 23) : validé par l'agent qui conduit le 2026-12-09 (DEC-233), après deux relectures de conformité et leurs reprises (2bb28ef23) ; jumeau de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A39 et de `gpu.md` amendement [`046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image`](../010-carte-graphique/amendements/046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image.md), qui se valident ensemble ; demandé par l'arrêt de l'implémenteur de `presentation-L1`, chemin de la première fenêtre, DEC-258.
- 2026-12-10 : amendement [`024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement`](amendements/024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement.md) (ancien amendement 24) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après quatre tours de relecture complète, la conformité finale, la relecture du code ajouté pour elle en deux tours, ses retouches relues ; aucune promesse retirée.
- 2026-12-10 : amendement [`025-ce-que-le-premier-resultat-visible-exemple-l1-demande`](amendements/025-ce-que-le-premier-resultat-visible-exemple-l1-demande.md) (ancien amendement 25) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après trois tours de relecture complète, la conformité finale et ses corrections, et la lecture des mesures de taille, de la liste des symboles et de la capture de la mire.
- 2026-12-10 : amendement [`026-present-layer-images-attend-ses-surfaces`](amendements/026-present-layer-images-attend-ses-surfaces.md) (ancien amendement 26) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après deux tours de relecture complète, leurs retouches relues par lui, la conformité finale et ses retouches.
- 2026-12-10 : amendement [`027-la-boucle-des-fenetres-s-attache-a-la-premiere-vie-qui-vit`](amendements/027-la-boucle-des-fenetres-s-attache-a-la-premiere-vie-qui-vit.md) (ancien amendement 27) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après la cause montrée par un échec certain, une relecture (simplify et code-review) et ses corrections lues par lui.
- 2026-12-11 : amendement [`028-present-thread-class-et-present-fallback-refresh-hz-pris`](amendements/028-present-thread-class-et-present-fallback-refresh-hz-pris.md) (ancien amendement 28) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après trois tours de la relecture complète, la conformité finale (tout versé à `9594f14b5`) et la lecture par lui des dernières retouches (DEC-243).
- 2026-12-11 : amendement [`029-la-liste-des-fenetres-dit-une-fenetre-sautee-la-liste`](amendements/029-la-liste-des-fenetres-dit-une-fenetre-sautee-la-liste.md) (ancien amendement 29) : validé par l'agent qui conduit le 2026-12-11.
- 2026-12-11 : amendement [`030-le-harnais-d-un-essai-en-fenetre-ecrit-une-fois`](amendements/030-le-harnais-d-un-essai-en-fenetre-ecrit-une-fois.md) (ancien amendement 30) : décision du mainteneur du 2026-12-11, par questionnaire : « Tout valider ».
- 2026-12-11 : amendement [`031-les-types-et-les-plans-des-boutons-d-une-fenetre-ecrits`](amendements/031-les-types-et-les-plans-des-boutons-d-une-fenetre-ecrits.md) (ancien amendement 31) : décision du mainteneur du 2026-12-11, par questionnaire : « Valider ».
- 2026-12-11 : amendement [`032-le-harnais-d-un-essai-en-fenetre-ne-lit-plus-les-arguments`](amendements/032-le-harnais-d-un-essai-en-fenetre-ne-lit-plus-les-arguments.md) (ancien amendement 32) : à valider par le mainteneur (questionnaire) ; décision du mainteneur du 2026-12-12, par questionnaire : « Valider ».
- 2026-12-11 : amendement [`033-les-drapeaux-d-un-enregistrement-d-entree-ecrits`](amendements/033-les-drapeaux-d-un-enregistrement-d-entree-ecrits.md) (ancien amendement 33) : décision du mainteneur du 2026-12-11, par questionnaire : « Valider » ; et pour les opérations sans appelant : « Garder l’interface commune ».
- 2026-12-13 : amendement [`034-une-ligne-prise-en-retard-apprend-les-fenetres-deja-ouvertes`](amendements/034-une-ligne-prise-en-retard-apprend-les-fenetres-deja-ouvertes.md) (ancien amendement 34) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après la relecture complète, et le contrôle complet du lot ; correction d'un défaut ; aucune promesse retirée (DEC-264).
- 2026-12-13 : amendement [`035-les-deux-parties-d-un-point-du-plan-prises-du-socle`](amendements/035-les-deux-parties-d-un-point-du-plan-prises-du-socle.md) (ancien amendement 35) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en trois tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`036-les-ecritures-uniques-de-la-couche-et-de-la-bibliotheque`](amendements/036-les-ecritures-uniques-de-la-couche-et-de-la-bibliotheque.md) (ancien amendement 36) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en cinq tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`037-la-sorte-d-un-mode-de-fenetre-ecrite-une-fois`](amendements/037-la-sorte-d-un-mode-de-fenetre-ecrite-une-fois.md) (ancien amendement 37) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en quatre tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`038-la-charge-d-un-evenement-ecrite-une-fois-eventwords`](amendements/038-la-charge-d-un-evenement-ecrite-une-fois-eventwords.md) (ancien amendement 38) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`039-les-noms-des-producteurs-de-input-status-ecrits-une-fois`](amendements/039-les-noms-des-producteurs-de-input-status-ecrits-une-fois.md) (ancien amendement 39) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.

## Amendements

Les anciens amendements de cette spec, un fichier par sujet, dans `amendements/` (DEC-365).

- [`001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4.md)
- [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md)
- [`003-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre`](amendements/003-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre.md)
- [`004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image`](amendements/004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image.md)
- [`005-le-contrat-des-modules-repris`](amendements/005-le-contrat-des-modules-repris.md)
- [`006-l-amorcage-des-fils-qui-appellent-la-frontiere-de-la-carte`](amendements/006-l-amorcage-des-fils-qui-appellent-la-frontiere-de-la-carte.md)
- [`007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees`](amendements/007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees.md)
- [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](amendements/008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md)
- [`009-la-reponse-du-mainteneur-au-controle-des-specs`](amendements/009-la-reponse-du-mainteneur-au-controle-des-specs.md)
- [`010-les-retouches-demandees-par-la-conformite-du-controle`](amendements/010-les-retouches-demandees-par-la-conformite-du-controle.md)
- [`011-les-retouches-de-la-seconde-conformite-du-controle-des-specs`](amendements/011-les-retouches-de-la-seconde-conformite-du-controle-des-specs.md)
- [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md)
- [`013-le-balayage-de-la-colonne-destructrice-du-9`](amendements/013-le-balayage-de-la-colonne-destructrice-du-9.md)
- [`014-les-surfaces-du-systeme-dec-275`](amendements/014-les-surfaces-du-systeme-dec-275.md)
- [`015-les-boutons-du-systeme-a-gauche-de-notre-en-tete`](amendements/015-les-boutons-du-systeme-a-gauche-de-notre-en-tete.md)
- [`016-le-plein-ecran-du-systeme-l-en-tete-entier-ses-trois-boutons`](amendements/016-le-plein-ecran-du-systeme-l-en-tete-entier-ses-trois-boutons.md)
- [`017-les-textes-que-le-systeme-dessine-pour-nous-parlent`](amendements/017-les-textes-que-le-systeme-dessine-pour-nous-parlent.md)
- [`018-l-accord-a-la-forme-de-la-surface-de-gpu`](amendements/018-l-accord-a-la-forme-de-la-surface-de-gpu.md)
- [`019-les-renvois-de-ce-design-changes-par-core`](amendements/019-les-renvois-de-ce-design-changes-par-core.md)
- [`020-les-deux-essais-confies-par-gpu-md-au-critere-de-fin`](amendements/020-les-deux-essais-confies-par-gpu-md-au-critere-de-fin.md)
- [`021-le-nom-du-module-des-entrees`](amendements/021-le-nom-du-module-des-entrees.md)
- [`022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design`](amendements/022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design.md)
- [`023-comment-present-pose-ses-etages-et-atteint-l-appareil`](amendements/023-comment-present-pose-ses-etages-et-atteint-l-appareil.md)
- [`024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement`](amendements/024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement.md)
- [`025-ce-que-le-premier-resultat-visible-exemple-l1-demande`](amendements/025-ce-que-le-premier-resultat-visible-exemple-l1-demande.md)
- [`026-present-layer-images-attend-ses-surfaces`](amendements/026-present-layer-images-attend-ses-surfaces.md)
- [`027-la-boucle-des-fenetres-s-attache-a-la-premiere-vie-qui-vit`](amendements/027-la-boucle-des-fenetres-s-attache-a-la-premiere-vie-qui-vit.md)
- [`028-present-thread-class-et-present-fallback-refresh-hz-pris`](amendements/028-present-thread-class-et-present-fallback-refresh-hz-pris.md)
- [`029-la-liste-des-fenetres-dit-une-fenetre-sautee-la-liste`](amendements/029-la-liste-des-fenetres-dit-une-fenetre-sautee-la-liste.md)
- [`030-le-harnais-d-un-essai-en-fenetre-ecrit-une-fois`](amendements/030-le-harnais-d-un-essai-en-fenetre-ecrit-une-fois.md)
- [`031-les-types-et-les-plans-des-boutons-d-une-fenetre-ecrits`](amendements/031-les-types-et-les-plans-des-boutons-d-une-fenetre-ecrits.md)
- [`032-le-harnais-d-un-essai-en-fenetre-ne-lit-plus-les-arguments`](amendements/032-le-harnais-d-un-essai-en-fenetre-ne-lit-plus-les-arguments.md)
- [`033-les-drapeaux-d-un-enregistrement-d-entree-ecrits`](amendements/033-les-drapeaux-d-un-enregistrement-d-entree-ecrits.md)
- [`034-une-ligne-prise-en-retard-apprend-les-fenetres-deja-ouvertes`](amendements/034-une-ligne-prise-en-retard-apprend-les-fenetres-deja-ouvertes.md)
- [`035-les-deux-parties-d-un-point-du-plan-prises-du-socle`](amendements/035-les-deux-parties-d-un-point-du-plan-prises-du-socle.md)
- [`036-les-ecritures-uniques-de-la-couche-et-de-la-bibliotheque`](amendements/036-les-ecritures-uniques-de-la-couche-et-de-la-bibliotheque.md)
- [`037-la-sorte-d-un-mode-de-fenetre-ecrite-une-fois`](amendements/037-la-sorte-d-un-mode-de-fenetre-ecrite-une-fois.md)
- [`038-la-charge-d-un-evenement-ecrite-une-fois-eventwords`](amendements/038-la-charge-d-un-evenement-ecrite-une-fois-eventwords.md)
- [`039-les-noms-des-producteurs-de-input-status-ecrits-une-fois`](amendements/039-les-noms-des-producteurs-de-input-status-ecrits-une-fois.md)
