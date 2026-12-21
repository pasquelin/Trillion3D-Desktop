# Design — L'éclairage global par rayons : l'étage avancé posé sur la lumière indirecte de P3

| | |
|---|---|
| **Chantier** | P10 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 (décisions DEC-138, DEC-141, DEC-142, DEC-146, DEC-148, DEC-149, DEC-303, DEC-313, DEC-322, DEC-323, DEC-325, DEC-346, DEC-349, DEC-364) |
| **Specs d'entrée** | `001-etude-reference.md` de ce dossier (lecture de l'app de référence, version 5.8) ; `002-etudes-etude-brevets-lumiere.md` (brevets, 2026-11-18) ; `003-etude-recherche-eclairage-global.md` (état de l'art, licences et brevets, 2026-12-19) ; brief `../000-presentation-du-chantier/` |
| **Crates concernées** | neuve : `t3dd_gi` (moteur) ; neuve : `t3dd_denoise` (cadre de débruitage partagé, propriétaire `022`, lu par `025` et `375`) ; neuve : `t3dd_test_scenes_gi` (mires de la famille « éclairage global ») ; touchées par une ligne de déclaration : `t3dd_indirect` (`370`), `t3dd_editor` (panneau) |
| **Designs dont celui-ci dépend** | validés : `370-lumiere-indirecte` (**l'étage du dessous**), `369-niveaux-de-rendu`, `015-eclairage-et-matieres`, `024-ombres-ciel-et-image`, `032-image-temporelle-et-montee-en-resolution`, `012-graphe-de-rendu`, `013-shaders-et-pipelines`, `014-rendu-de-la-scene` ; P2 : `010-carte-graphique` (rayons, §3.18) ; écrits en même temps, sans recouvrement : `P10/021-geometrie-a-detail-infini`, `P10/025-ombres-detaillees`, `P10/031-textures-virtuelles` |

Sources lues le 2026-12-19 : la spec `370` en entier (`003` à `010`) ; les études `001`, `002`, `003` de
ce dossier ; le brief de P10 ; `015` §3.27 à §3.29 (filtre à trous, arbre de lumières, interfaces) ;
`010` §3.18 (structures d'accélération) ; `369` §3 (groupe `indirect_light`) ; `032` §3.36 (brevets
d'Arm) ; DEC-149, DEC-303, DEC-346, DEC-349, DEC-364 en texte complet. Rien ne vient du source de
l'app de référence : les constats sur elle sont ceux de la spec `001`.

## Parties du document

| Partie | Contenu |
|---|---|
| [005-architecture-emboitement-et-frontieres.md](005-architecture-emboitement-et-frontieres.md) | 3.1 à 3.10 : ce que P10 ajoute, remplace et garde de `370` ; contrat ; ordre de l'image ; niveaux et bascule ; qualité et budget ; table des chemins ; vues |
| [006-scene-tracee-et-champ-de-distance.md](006-scene-tracee-et-champ-de-distance.md) | 3.11 à 3.18 : une source de triangles ; structures d'accélération persistantes ; champ de distance épars et briques de matière ; objets mobiles ; géométrie à détail infini ; lumière d'un impact ; bibliothèque de tracé |
| [007-sondes-tracees-collecte-et-reflets.md](007-sondes-tracees-collecte-et-reflets.md) | 3.19 à 3.27 : sondes de `370` mises à jour par rayons ; collecte d'écran ; reflets tracés ; translucide ; champ lointain ; précalcul par rayons ; rien ne change |
| [008-debruiteur-commun.md](008-debruiteur-commun.md) | 3.28 à 3.33 : le cadre commun de débruitage (DEC-303 (4)), ses modes, l'agrandisseur débruitant du système |
| [009-api-execution-memoire-commandes-et-reglages.md](009-api-execution-memoire-commandes-et-reglages.md) | 4. API ; 5. Exécution ; 6. Mémoire ; 9. Commandes, réglages, constantes |
| [010-stack-tests-bancs-ecarts-questions-et-lots.md](010-stack-tests-bancs-ecarts-questions-et-lots.md) | 10. Stack ; 12. Tests et bancs ; 13. Écarts, demandes, risques, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Objectifs.** Fermer, là où un traceur existe, les trois retards que `370` dit face à l'éclairage
global d'Unreal (`370` §1) : rebond des objets mobiles hors de l'écran, reflets hors de l'écran sans
sonde, détail fin entre les sondes. Le faire **au-dessus** de `370`, par la même interface
(`AmbientProvider`, `IndirectQuery`, `indirect_light`), sans second cache de lumière, sans second
jeu de réglages pour ce qui existe, et sans rien recalculer quand rien ne change. Fournir la scène
tracée, le champ de distance et le cadre commun de débruitage aux autres systèmes (DEC-303 (4),
DEC-349).

**Ce que P10 ajoute à `370`, en une table.**

| `370` (P3, sans rayons) | Ce que P10 ajoute | Retard fermé |
|-------------------------|-------------------|--------------|
| sondes remplies par capture tramée, puis rallumées ; objets mobiles absents des captures | sondes remplies par **rayons** ; les objets mobiles entrent dans la scène tracée | 1 |
| sondes de reflets, plans, reflets d'écran, ciel | **reflets tracés**, insérés dans la chaîne de repli de `370` §3.26 entre l'écran et les plans | 2 |
| occlusion d'écran ; diffus lu dans les sondes | **collecte d'écran** : rayons depuis les pixels, leur fin lit les sondes | 3 |
| aucun traceur, aucun champ de distance (DEC-364) | **scène tracée** (structures matérielles) et **champ de distance épars** (DEC-349), une source de triangles | — |
| historiques courts des termes d'écran | **cadre commun de débruitage** : indirect, reflets, ombres de `025` (DEC-303 (4)) | — |
| précalcul par capture | précalcul **par rayons**, même format de briques | — |

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|-------|----|
| sondes, codage, visibilité, cascades, volumes, sondes de reflets, plans, occlusion des personnages, précalcul et son format, qualité par terme, budget et repli ordonné | `370` : gardés tels quels (§3.2 ici) |
| arbre de lumières, tirage d'une lumière, matières et leur table, image des surfaces | `015` §3.25 à §3.29 ; ce design l'appelle aux impacts |
| ombres directes par rayons, lumières nombreuses à ombre tracée, pages d'ombre | `P10/025-ombres-detaillees` ; il lit la bibliothèque de tracé (§3.18) et prend un mode du débruiteur (§3.31) |
| hiérarchie de grappes de la géométrie à détail infini | `P10/021-geometrie-a-detail-infini` ; ce design trace une coupe de cette hiérarchie (§3.15) |
| ciel lointain, `shadow_visibility`, brouillard, translucide | `024` |
| agrandisseur, couleur résolue d'avant, causes de coupure | `032` |
| valeurs par niveau de rendu, groupe `indirect_light` | `369` ; ce design y écrit ses colonnes (demande R-EG-6) |
| rendu par tracé de chemins (film, référence, T-RND-18) | spec `375` (tracé de chemins) ; elle trace par la bibliothèque d'ici sur la configuration « référence » de la scène tracée (`006` §3.18) et débruite son aperçu par le mode `path_traced` de `t3dd_denoise` (`008` §3.28) |
| capacités de rayons, structures d'accélération comme ressources | `010-carte-graphique` §3.18, `012` (ressources du graphe) |

**En quoi ce système fait mieux que l'app de référence.** Unreal est le concurrent à battre, jamais
un modèle (DEC-323).

| Ce que le système fait mieux | Constat de la spec `001` | Mesure qui le montrera |
|------------------------------|--------------------------|------------------------|
| **scène immobile ≈ 0** : aucun rayon, aucune collecte, aucun débruitage, aucune reconstruction de la structure de haut niveau quand rien ne bouge ; Unreal rallume une fraction fixe de son atlas, retrace ses sondes d'écran et reconstruit sa scène de rayons à chaque image | LUM-F1, LUM-F2, LUM-F7, MEG-F1, EX-1, EX-17 | B-eg-2 ; `still_scene_traces_no_ray` ; **C-5** |
| **une seule représentation tracée** : structures matérielles et champ épars viennent de la même coupe de triangles ; aucune « carte de surface », aucun champ par maillage stocké, aucun maillage de repli distinct | LUM-F5, CL-11, EX-6 | B-eg-4 (fuites et auto-ombres) ; revue |
| **un seul cache de lumière** : les sondes de `370` ; aucun atlas de surfaces à rallumer, aucune collision de hachage | LUM-F1, LUM-F3, LUM-F10 | B-eg-2 (octets écrits au repos : zéro) ; B-eg-1 |
| **le traceur logiciel est un chemin complet** sur tout GPU, Mac compris ; le chemin matériel monte sans limite là où l'unité existe | LUM-F9, MEG-F6, RES-F1, EX-7, EX-8, EX-21 | B-eg-1 et B-eg-3, sur chaque chemin |
| **bascule à chaud sans saut ni reconstruction** : changer de traceur garde la lumière des sondes et se fond ; Unreal recrée l'état de rendu | LUM-F6, LUM-F11, EX-4, EX-12 | `switching_tracer_keeps_probe_light` ; B-eg-3 (pire image pendant une bascule) |
| **un débruiteur commun** pour l'indirect, les reflets et les ombres de `025`, sans variance gardée dans le temps ; Unreal en a trois | MEG-F4, Q-16 | B-eg-6 (FLIP, traînées, temps) |
| **retard borné et dit** : un changement de lumière atteint 95 % en `gi.probes.trace_images` images, publié | LUM-F14, CL-9, EX-15 | B-eg-5 |
| **aucun chemin réservé à une plateforme** ; aucun réservoir (DEC-149) | RES-F1 à RES-F4 | revue ; `no_reservoir_is_kept` |
| **zéro permutation par matière** aux impacts : les matières sont lues dans la table unique de `015` (DEC-325) | LUM-F4, EX-5 | C-3 ; `every_gi_variant_is_prepared_at_load` |

**Ce que le design apporte à C-10 et C-11** (DEC-069). C-10 : au repos, coût nul ; en mouvement,
budget par terme, repli ordonné ; la cible publiée est **au plus 70 %** du temps de carte de
l'éclairage global d'Unreal à même niveau, rayons matériels contre rayons matériels et logiciel contre
logiciel, sur `bench/cmp-eclairage-global`. C-11 : écart FLIP à la référence tracée plus faible que
celui d'Unreal, sur les mêmes scènes. **Règle du brief** : le niveau P10 se compare d'abord au niveau
de `370` (B-li-1) ; s'il ne mesure pas un gain d'image pour un coût publié, il ne s'ouvre pas par
défaut sur l'appareil (§3.6).

## 2. Exigences reprises des specs

### `001-etude-reference.md`, §14

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 scène immobile ≈ 0 | §3.27 ; `still_scene_traces_no_ray` ; B-eg-2 |
| EX-2 gestion qui croît avec ce qui change | §3.12 (structure de haut niveau partitionnée ou reconstruite au changement), §3.13 (briques sales seulement) |
| EX-3 budget explicite, priorité, dégradation prévisible | §3.8 : termes neufs dans le budget de `370` §3.9 |
| EX-4 survit à un changement d'exposition, de résolution, de qualité | sondes en valeurs absolues (`370` §3.6) ; historiques rééchantillonnés (§3.29) ; bascule fondue (§3.6) |
| EX-5 aucune permutation non préparée | §3.17 : matières lues dans la table de `015` ; une recette par passe ; C-3 |
| EX-6 une seule source de représentation | §3.11 |
| EX-7 chemin logiciel sans unité de rayons | §3.13 : champ épars ; chemin complet |
| EX-8 matériel selon les capacités réelles | §3.9 : table des chemins |
| EX-9 structure de haut niveau différentielle, budget de construction | §3.12 |
| EX-10 aucun retour de la carte attendu | §5 ; `gi_never_waits_for_a_readback` |
| EX-11 débordement signalé, jamais un rendu faux | §3.12, §3.13 : réserve pleine → repli dit |
| EX-12 réglages à chaud, sans recréation globale | §9 : prise d'effet `i` partout sauf formats de réserve |
| EX-13 états lisibles par un outil | §9 : `gi.status`, `gi.cost`, `gi.scene.status`, `gi.field.status`, `gi.denoise.status` |
| EX-14 l'éclairage aux impacts réutilise les ombres de la vue | §3.17 : `shadow_visibility` de `024` d'abord, rayon seulement hors couverture |
| EX-15 propagation bornée, progression lisible | §3.19 ; B-eg-5 |
| EX-16 lumières nombreuses, coût sous-linéaire, plafond dit | arbre de lumières de `015` §3.28 aux impacts ; ombres de lumières nombreuses : `025` |
| EX-17 aucune passe quand rien ne change | §3.27 |
| EX-18 poids borné, historique de visibilité constant | sans objet ici : le tirage direct est celui de `015` ; les ombres sont à `025` |
| EX-19, EX-20, EX-21 réservoirs | **aucun réservoir** (DEC-149) ; la collecte n'échange aucun échantillon entre pixels (§3.20) |
| EX-22 reflets étroits reprojetés par le point reflété | §3.30 |
| EX-23 reconstruction des reflets à visibilité bornée, plafond d'intensité réglable | §3.21 ; `gi.reflections.max_ray_luminance` |

| Question | Réponse |
|----------|---------|
| Q-1 représentation unique | une coupe de triangles par objet ; deux structures dérivées (matérielle, champ épars) ; aucune carte de surface (§3.11) |
| Q-2 cache de surface | aucun : les sondes de `370` portent la lumière ; les briques de matière du champ portent albédo et émission (§3.14) |
| Q-3 place du matériel | chemin principal là où l'unité existe (DEC-141) ; sur M2 Max, les deux chemins se mesurent et la table de politique choisit (§3.9, Q-EG-1) |
| Q-4 convergence | versions par source, écart sous seuil, aucune lecture attendue (§3.27) |
| Q-5 partage des ombres | `shadow_visibility` de `024` aux impacts dans sa couverture (§3.17) |
| Q-6 retard | borné par `gi.probes.trace_images`, publié par `gi.probes.status` et B-eg-5 |
| Q-7 grands mondes | cascades de `370` autour de la caméra ; champ épars en clipmaps relatifs à la caméra ; champ lointain par HLOD (§3.25) |
| Q-8 lumières nombreuses par rayons | arbre de `015` ; ombres tracées à `025` ; aucune exigence de rayons matériels (chemin logiciel) |
| Q-9 géométrie à détail infini | grappes d'accélération là où l'API existe ; sinon une coupe de la même hiérarchie, biais tiré de son erreur (§3.15) |
| Q-10 budgets | budget unique de `370` §3.9, termes P10 ajoutés, repli ordonné prolongé (§3.8) |
| Q-11 partage de la scène tracée | une scène par appareil ; lecteurs : `025`, `026`, `020` (audio), `375` sur la configuration « référence » (§3.18) ; masques par sorte de rayon (§3.12) |
| Q-12 format et exposition | sondes en valeurs absolues (`370`) ; débruiteur en pré-exposé, rapport corrigé (§3.29) |
| Q-13, Q-14, Q-15 | réservoirs écartés (DEC-149) ; arbre de lumières de `015` |
| Q-16 un ou trois débruiteurs | un cadre commun, trois modes (DEC-303 (4), §3.28) |

### Ce que le brief, les décisions et les autres designs demandent ici

| Demande | Réponse |
|---------|---------|
| brief P10 : dire ce qu'on **ajoute**, **remplace**, **garde** de la lumière indirecte de P3, et comment la bascule se fait sans saut | §3.1, §3.2, §3.6 |
| brief P10 : « si cela demande de modifier `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md`, c'est par amendement validé » | remplacé par DEC-322 : aucune promesse de `370` n'est retirée ; les précisions s'écrivent au texte de `370` par les lots nommés (§13.2, R-EG-1 à R-EG-4) |
| brief P10 : C-11 se compare à celle de P3c ; sans gain, le niveau ne s'ouvre pas | §1, §3.6 ; B-eg-1 |
| DEC-149 : aucun réservoir | §3.20, §3.21 ; essai `no_reservoir_is_kept` |
| DEC-303 (4) : débruitage à cadre commun, modes par signal, chacun coupé seul | §3.28 à §3.33 |
| DEC-349 : le champ de distance est construit par l'éclairage global ; les particules le lisent | §3.13 ; `field_sample` (§4) ; demande R-EG-9 à `026` |
| `370` R-LI-10 : garder `AmbientProvider`, `IndirectQuery`, les réserves, le codage, le format des briques ; insérer les reflets tracés dans la chaîne ; relire les brevets d'EA avant un repli par rayon | §3.2, §3.21 ; étude `003` §7 |
| `015` §3.28 : l'arbre de lumières est réutilisé aux impacts, une seule écriture | §3.17 |
| `015` 017 (DEC-303 (4)) : le cadre commun de P10 pourra remplacer `light_resolve` par la même entrée | §3.32 (mode `direct`, éteint par défaut) |
| `020-audio` : structures d'accélération sur la carte fournies par ce design | §3.18 |
| `369` R-NDR-4 : `gpu.rays.mode` dans le groupe `indirect_light` | les réglages `gi.*` marqués entrent dans ce groupe (R-EG-6) |

## 3. Architecture

### 3.1 à 3.10 Emboîtement avec `370`, contrat, ordre de l'image, niveaux, bascule, budget, chemins, vues
[005-architecture-emboitement-et-frontieres.md](005-architecture-emboitement-et-frontieres.md)

### 3.11 à 3.18 La scène tracée et le champ de distance
[006-scene-tracee-et-champ-de-distance.md](006-scene-tracee-et-champ-de-distance.md)

### 3.19 à 3.27 Sondes tracées, collecte d'écran, reflets tracés, translucide, lointain, précalcul
[007-sondes-tracees-collecte-et-reflets.md](007-sondes-tracees-collecte-et-reflets.md)

### 3.28 à 3.33 Le débruiteur commun
[008-debruiteur-commun.md](008-debruiteur-commun.md)

## 4. API publique · 5. Modèle d'exécution · 6. Mémoire
[009-api-execution-memoire-commandes-et-reglages.md](009-api-execution-memoire-commandes-et-reglages.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | aucune donnée de jeu neuve hors de l'ECS : `TraceProxy` et `GiVolume` sont des composants ; réserves de la carte indexées par handles générationnels ; aucun `Rc` ni `Arc` | revue de L1 ; graphe des crates |
| D2 | oui | extraction des changements de scène par les workers de la piste, par blocs ; planification des briques et des sondes en tâches courtes sans verrou | `scene_tracker_takes_no_lock` |
| D3 | oui | la planification de N lit les faits de N−1 ; tailles de compaction et listes de briques lues par l'anneau de lecture, jamais attendues (`010` §3.18) | `gi_never_waits_for_a_readback` |
| D4 | oui | réserves dimensionnées au chargement, agrandies hors de l'image ; zéro allocation par image ; tampons d'instances et de briques sur l'occupation, pas le pire cas | `gi_service_allocates_nothing` |
| D5 | non | sans objet : réflexion seulement pour les composants et réglages, par les macros du socle | — |
| D6 | oui | une recette par passe ; matières des impacts lues dans la table unique de `015` (aucune variante par matière) ; axes `Constant` seulement (traceur, qualité) ; tout préparé au chargement ; aucun matériau noir de remplacement | `every_gi_variant_is_prepared_at_load` ; C-3 |
| D7 | oui | tout est lancé par la carte : listes de rayons, de briques, de sondes écrites par la carte ; aucune boucle processeur par objet, par sonde ou par rayon | B-eg-2 (lancements) ; revue |
| D8 | oui | structures d'accélération, champ, historiques et réserves sont des ressources du graphe (`012`, T-GPU-17) ; barrières et file asynchrone décidées par lui | `gi_passes_declare_their_reads` |
| D9 | non | sans objet : aucun script | — |
| D10 | oui | aucune donnée par maillage à cuire (champ construit sur la carte) ; précalcul par rayons incrémental par brique (`370` §3.20) | `bake_by_rays_rebuilds_only_changed_bricks` |
| D11 | oui | le précalcul par rayons tourne dans l'outil de `370` (tâche de fond ou processus sans fenêtre) | `bake_crash_leaves_the_editor_alive` (de `370`) |
| D12 | oui | champ épars et structure de haut niveau relatifs à l'origine de la cellule et à la caméra ; positions `f64` côté processeur ; clipmaps recentrés par pas entiers | `far_from_origin_traces_are_stable` |
| D13 | oui | aucune donnée de champ ni de structure sur disque à désérialiser ; construction sur la carte au chargement de la cellule, sous budget | `cell_load_builds_under_budget` |
| D14 | oui | une crate, modules derrière des fonctions de compilation ; aucun générique public | carte des crates ; C-1 |
| D15 | oui | budgets de construction, de rayons et de débruitage dans le budget de `370` ; aucun travail d'un bloc ; bascule fondue | B-eg-3 |
| D16 | oui | **défaut central du chantier** : versions par source ; aucune passe enregistrée au repos ; structure de haut niveau intacte ; termes d'écran gelés après convergence | `still_scene_traces_no_ray` ; B-eg-2 ; C-5 |

Défauts locaux de la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `LUM-F1` coût de fond constant (haute) | aucun atlas à rallumer ; sondes tracées seulement à une version changée (§3.19, §3.27). Vrai face au chemin par défaut de la 5.8 ; face à son cache du monde piloté par la carte, **non vérifié** (étude `001` §17) | B-eg-2, scène immobile, cache du monde de la 5.8 allumé là où il existe |
| `LUM-F2` collecte refaite de zéro à chaque image (haute) | collecte gelée vue immobile, versions inchangées et historique convergé (§3.20) | B-eg-2 |
| `LUM-F3` gestion pilotée par le processeur (haute) | briques sales, listes de rayons, choix des sondes : sur la carte (§3.13, §3.19). Face au cache du monde de la 5.8, le gain tient à l'absence de toute carte de surface et de toute lecture de retour (étude `001` §17) | revue ; B-eg-2 et comparaison, contre le chemin par défaut et contre le cache du monde |
| `LUM-F4` permutations par matière, matériau noir (haute) | table unique de `015` ; aucun pipeline de rayons par matière (§3.17) | C-3 |
| `LUM-F5` trois ou quatre représentations (haute) | une coupe de triangles, deux structures dérivées (§3.11) | B-eg-4 |
| `LUM-F6` reconstruction au changement d'atlas (moyenne) | aucun atlas ; changer la taille du champ le reconstruit en fond, l'ancien sert jusque-là (§3.13) | `field_resize_keeps_tracing` |
| `LUM-F7` scène de rayons refaite à chaque image (haute) | structure de haut niveau persistante ; partitionnée si l'API le porte (§3.12) | `still_scene_rebuilds_no_tlas` |
| `LUM-F8` budgets de construction éteints (moyenne) | budget de construction et de remise en forme toujours actif, par défaut mesuré (§3.12) | B-eg-3 |
| `LUM-F9` Metal pauvre en capacités (moyenne) | chemin lu au démarrage, chemin logiciel complet (§3.9) | B-eg-1 sur M2 Max |
| `LUM-F10` débordements non gérés (moyenne) | réserves pleines : repli ordonné et dit, jamais un rendu faux (§3.12, §3.13) | `full_field_falls_back_and_says_so` |
| `LUM-F11` reconfiguration complète à la bascule (moyenne) | bascule à chaud, fondue (§3.6) | `switching_tracer_keeps_probe_light` |
| `LUM-F12` monde ouvert limité (moyenne) | clipmaps du champ suivent la caméra ; champ lointain par HLOD (§3.25) | B-eg-1 (vallée, 4 km) |
| `LUM-F13` ombres refaites à part aux impacts (moyenne) | `shadow_visibility` de `024` d'abord (§3.17) | `hit_shadow_reuses_view_shadows` |
| `LUM-F14` retard illisible, plusieurs étages (moyenne) | une accumulation de lumière (sondes) et une de couleur (débruiteur), chacune bornée et dite (§3.19, §3.29) | B-eg-5 |
| `LUM-F15` surface de réglage énorme (basse) | réglages de `370` repris ; `gi.*` court, déclaré, par niveau (§9) | revue |
| `MEG-F1` à `MEG-F6` | direct de lumières nombreuses hors d'ici (`015`, `025`) ; mode `shadows` du débruiteur pour `025` | `025` |
| `RES-F1` à `RES-F4` | aucun réservoir (DEC-149) | `no_reservoir_is_kept` |
| `REF-F1` raccord entre deux chemins de reflets (basse) | chaîne en poids continus de `370` §3.26 ; aucun seuil franc (§3.21) | B-eg-6 |
| `REF-F2` réutilisation spatiale sans visibilité (basse) | reconstruction bornée par la distance et la normale du voisin ; au-delà de `gi.reflections.reuse_max_depth_ratio`, rejet compté (§3.21) | `reflection_reuse_rejects_hidden_hits` |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-9` éclairage global et reflets par rayons, sans réservoir | SHOULD | oui | §3.19 à §3.25 ; arbre de `015` aux impacts | logiciel : à mesurer ; matériel en calcul (famille 8) : à mesurer ; unité dédiée : conçu sans être mesuré |
| `T-RND-19` débruitage joint à l'agrandissement par l'outil du système | SHOULD | oui, en option | §3.33 | MetalFX : à mesurer (B-eg-6) |
| `T-RND-18` rendu de référence tracé | SHOULD | lu | référence des bancs ; spec `375` (tracé de chemins) | — |
| `T-RND-28` banc de calibration (FLIP) | MUST | oui | B-eg-1, B-eg-6 | à mesurer |
| `T-RND-29` rien ne bouge, rien ne coûte | MUST | oui | §3.27 | à mesurer (B-eg-2) |
| `T-RND-40` niveaux de rendu | SHOULD | oui | §3.5 ; colonnes de §9 | à mesurer |
| `T-GPU-17` structures d'accélération du graphe, capacités séparées | SHOULD | oui | §3.12 | à mesurer |
| `T-GPU-12` pilotage par la carte | SHOULD | oui | listes écrites par la carte | à mesurer |
| `T-NON-1`, `T-NON-2` réservoirs, choix gardés | interdit | respecté | §3.20, §3.29 | revue à chaque lot |
| `T-EFX` (DEC-349) champ de distance pour les particules | — | oui | §3.13 | à mesurer |

Aucune technique MUST du chantier n'est absente de la première version.

### État de l'art

Vérifié sur internet le 2026-12-19 (DEC-313) ; détail et sources : étude `003`.

| Technique récente | Source et date | Gain attendu (images par seconde, qualité) | Retenue ? | Banc |
|-------------------|----------------|--------------------------------------------|:---:|------|
| champ de distance épars construit sur la carte depuis les triangles | AMD Brixelizer, GDC 2024 (MIT, non lu) | traceur logiciel sans données cuites | oui, écrit par nous (§3.13) | B-eg-1, B-eg-4 |
| cache d'écran et cache du monde à deux niveaux | GI-1.0, arXiv 2310.19855 (2022-2023) | collecte bornée par le cache du monde | oui, et mieux : cache du monde = sondes de `370`, sans hachage (brevet US 10,614,613) (§3.20) | B-eg-1 |
| surfels tracés | EA GIBS, Advances 2021 et 2024 | rebond dynamique sans précalcul | non : troisième représentation ; nos sondes portent déjà la lumière (§11) | — |
| cascades de radiance éparses par hachage | arXiv 2607.20384 (2026) | diffus à fréquence moyenne | non : hachage proche de US 10,614,613 ; coût non publié ; gardé en veille (§11) | — |
| structure de haut niveau partitionnée | `VK_NV_partitioned_acceleration_structure` (2025) ; aperçu Direct3D 12 (2026) | mise à jour au changement seulement | oui, là où porté (§3.12) | B-eg-2 |
| grappes d'accélération | aperçu Direct3D 12 (2026) | rayons sur la géométrie à détail infini | oui, là où porté (§3.15) | B-eg-4 |
| micro-cartes d'opacité, réordonnancement | DXR 1.2 (GDC 2025) | un tiers de coût de rayons en moins (Remedy, cité) | oui, là où porté (§3.9) | B-eg-3 |
| agrandisseur débruitant du système | MetalFX, WWDC 2025 et 2026 | moins de rayons par pixel | option (§3.33) | B-eg-6 |
| reconstruction des reflets par voisins repondérés | Stachowiak 2015 | un rayon par pixel au plus | oui (§3.21) | B-eg-6 |

### Notions tirées de Trillion3D

Le dossier n'a pas d'étude de Trillion3D propre. Les notions viennent du brief de P10
(« Lumière », `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/009-etudes-trillion3d-lumiere-et-reflets.md`) et des leçons déjà rangées par `370`.

| Leçon ou difficulté | Ce que ce design en fait | Test ou banc |
|---------------------|--------------------------|--------------|
| stabilité de l'indirect près des objets mobiles (traînées, scintillement) | historique coupé par le mouvement inconnu de `015` ; objets mobiles dans la scène tracée (§3.16) ; débruiteur à reprojection par objet (§3.29) | B-eg-6 (traînées) |
| perte de lumière par le décalage de sous-pixel de l'anticrénelage temporel | le débruiteur travaille sur des pixels de rendu non décalés : la gigue est retirée avant lui et jamais gardée (§3.29, règle de `032` §3.36) | `denoiser_keeps_energy_under_jitter` |
| coût du rebond (78 à 87 ms pour 10 M triangles sur le web, leçon D-8 citée par `370`) | rebond par sondes et cache du monde, jamais par pixel ; budget dit | B-eg-2 |
| rayon épuisé qui éclaire ou assombrit (D-13) | un rayon sans impact lit le ciel × visibilité de la sonde ; une sonde éteinte pèse zéro (`370` §3.16) | `exhausted_ray_reads_sky_never_black` |

### Export web

| Fonction | À l'export web | Ce que fait l'export |
|----------|:---:|----------------------|
| sondes tracées | réduite | converties comme `370` (`baked` ou `captured`) ; la source « rayons » se perd, dit |
| collecte d'écran, reflets tracés | perdues | correspondance vers les termes d'écran de Trillion3D ; dit avant l'export |
| champ de distance | perdu ou réduit | si la cible web porte un champ, l'export l'écrit ; sinon dit |
| débruiteur commun | perdu | les termes de `370` gardent leurs historiques courts |
| commandes et réglages `gi.*` | réduite | table de correspondance de l'export |

## 9. Surface de commande · Réglages
[009-api-execution-memoire-commandes-et-reglages.md](009-api-execution-memoire-commandes-et-reglages.md)

### Dans l'éditeur

Décision : DEC-063. Le panneau « Qualité » a sa section « Lumière indirecte » (`370` L11). Ce design
y ajoute une sous-section « Rayons ». Composants d'interface de l'éditeur seulement (DEC-265). Lot
`eclairage-global-L11-editeur`.

| Ce que le système montre | Forme | Crate | Lot | Commandes appelées |
|--------------------------|-------|-------|-----|--------------------|
| traceur voulu, traceur effectif, raison (capacité, banc, niveau) ; qualité par terme P10 | sous-section « Rayons » | `t3dd_editor` (`src/quality_gi.rs`) | L11 | `gi.status`, `settings.set gi.*` |
| coût par passe, rayons par image, octets | ligne et petit graphe | idem | L11 | `gi.cost` |
| scène tracée : instances, structures, mémoire, constructions en attente | ligne d'état | idem | L11 | `gi.scene.status` |
| champ épars : briques, mémoire, briques sales | ligne d'état | idem | L11 | `gi.field.status` |
| débruiteur : modes actifs, historique, choix de l'agrandisseur débruitant | ligne d'état | idem | L11 | `gi.denoise.status` |
| vues de diagnostic (rayons, impacts, champ, briques, matières des impacts, source de chaque sonde, collecte, reflets tracés, historique) | entrées de la section de diagnostic | idem | L11 | `gi.debug.view` |

Rien n'est accessible seulement par ce panneau.

## 10. Stack et dépendances
[010-stack-tests-bancs-ecarts-questions-et-lots.md](010-stack-tests-bancs-ecarts-questions-et-lots.md)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| atlas de cartes de surface éclairées (forme d'Unreal) | impacts éclairés à bas coût | troisième représentation, gestion par le processeur, coût de fond (LUM-F1, F3, F5) ; nos sondes et briques de matière suffisent |
| un second cache de lumière du monde (hachage de radiance) | cache dense aux impacts | doublon des sondes de `370` ; brevet US 10,614,613 (hachage, compteur, moyenne) ; collisions |
| réservoirs pour la collecte ou les reflets | peu de rayons | DEC-149, T-NON-1 |
| surfels tracés | rebond sans précalcul, livré | troisième représentation ; doublon des sondes |
| cascades de radiance en 3D | diffus sans bruit | mémoire forte en 3D ; la forme éparse de 2026 passe par un hachage ; veille, mesure si B-eg-1 montre un manque |
| champs de distance par maillage cuits | traceur précis par objet | données cuites par maillage (D10), mémoire disque ; le champ épars est construit sur la carte |
| maillage de repli distinct pour la géométrie à détail infini | triangles pour le matériel | source de désaccord (CL-11) ; une coupe de la même hiérarchie le remplace (§3.15) |
| débruiteur guidé par une variance gardée dans le temps | forme connue | brevets NVIDIA US 11,600,036 et US 12,423,905 ; cohérence avec `015` §3.27 |
| NRD, RTXGI, SHaRC | code prêt | licence fermée (DEC-061, DEC-149) |
| un seul traceur (matériel) | moins de code | DEC-142 et EX-7 : le logiciel est un chemin complet |
| rayons d'occlusion de même longueur, tirée de l'écart des sondes, puis retracés | occlusion fine | brevet US 12,354,210 ; la collecte trace avec une portée propre à chaque direction (`007` §3.20) |
| nombre de rayons de reflet qui croît avec la rugosité | flou propre | brevets US 10,621,774 et US 10,796,474 (EA) ; nombre de rayons fixé par niveau ; au-delà du seuil, les sondes servent |
| noyau d'ombre tiré de la distance à l'occulteur (cône projeté) | pénombre nette | brevet US 10,740,954 (NVIDIA) ; noyau isotrope, par l'âge et la variance spatiale (`008` §3.31) |
| boîte d'historique tirée de la moyenne et de l'écart | moins de fantômes | brevet US 11,600,036 (NVIDIA) ; boîte par minimum et maximum (`008` §3.29) |

## 12. Plan de tests et de mesures · 13. Écarts, risques, questions · 14. Lots
[010-stack-tests-bancs-ecarts-questions-et-lots.md](010-stack-tests-bancs-ecarts-questions-et-lots.md)

Questions au mainteneur : Q-EG-1 à Q-EG-3, recommandation en premier (§13.4).

## 15. Précisions après validation

Une précision s'écrit dans le texte de ce design, à sa place (DEC-322). Un changement de promesse
repasse par le mainteneur : statut `SOUMIS`, puis validation (DEC-264). Les défauts « à mesurer »
s'écrivent dans la table des réglages par le lot qui les mesure.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Relue contre Unreal 5.8 (fonctions, cache du monde piloté par la carte), D1–D16, l'état de l'art du web 2025-2026 et les brevets ; manques comblés : portée des rayons propre à chaque direction (hors US 12,354,210), US 10,796,474 et US 10,740,954 évités, tracé d'écran avant la scène, champ lointain logiciel par cellule HLOD, seul cadre de débruitage (crate t3dd_denoise, modes shadows et path_traced), scène de référence et traversée exacte en calcul pour 375 et 025, masques par sorte de rayon, micro-cartes d'opacité. US 10,740,954 à relire à la source avant L6.
