# mires — Exigences aux autres specs, et le mot « mire »
Index : [mires](001-mires-sommaire-et-validation.md)

## Exigences aux autres specs

Cette spec ne modifie aucune autre spec. Chaque ligne ci-dessous est une **exigence** que la spec nommée
doit tenir, par un texte dans sa propre spec, écrit sur la branche du lot qui la livre (plus aucun
amendement, DEC-322). Aucune exigence ne retire une promesse (DEC-264). La colonne « Bloque » dit le lot de
cette spec qui ne peut pas fusionner sans elle. Les chemins partent de `docs/specs/`. L'état est celui du
2026-12-19, lu dans les specs et dans le code.

### Le cœur (P1)

| Id | Spec | Exigence | État au 2026-12-19 | Bloque |
|----|------|----------|--------------------|--------|
| E-ECS-1 | [ecs](../../P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md) | **Les statistiques de nœud**, que la spec de l'ECS nomme sans les livrer (table des nœuds, ligne « statistiques de nœud (lignes vues, blocs sautés) », compteurs `WorkerLocal<u64>`, [006](../../P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md)) : (1) par système et par pas : exécutions, blocs lus, blocs sautés sur leur marque, lignes lues, lignes écrites (marquées) ; (2) lisibles depuis un essai d'une autre crate (une lecture du monde par système) et par commande (`system.list` ou une commande à part) ; (3) sans coût quand personne ne les lit, aucune allocation ; (4) un lot nommé qui les livre (proposé : `ecs-statistiques-de-noeud`, dans les fichiers de `ecs-L8`, déjà fusionné) | **manque** : aucun compteur dans `crates/t3dd_ecs` ; aucun lot | **`mires-L1b`** |
| E-FRM-1 | [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md) | le compte des lignes publiées vers le rendu par pas, lisible depuis un essai d'une autre crate et dans `frame.status` | **à vérifier** à l'ouverture de `mires-L1a` : les voies de publication (`t3dd_frame::publish`) ne se lisent peut-être pas d'une autre crate | **`mires-L1b`**, seulement si `mires-L1a` trouve le compte illisible |
| E-FRM-2 | frame | `lockstep` rend la sortie fonction pure du numéro d'image pour une mire | tenu par la spec (horloge `lockstep`) ; **un essai le prouve** à `mires-L1a` (`motion_is_a_pure_function_of_sim_time`) | — |
| E-FRM-3 | frame | `bench/scene-immobile-cpu` joue le monde d'`idle-core`, en gardant ses cas S1 à S4 | le banc n'est pas écrit | aucun lot de cette spec ; le lot du banc |
| E-CORE-1 | [core](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md) | une clé du manifeste qui borne la marque d'un module (`development` ou `test` au plus) : `test_scenes` et les crates de mires des familles ne peuvent jamais être `all`, donc jamais dans un jeu livré (R8). L'éditeur livré peut porter les mires (exception du mainteneur du 2026-12-12, `tools/hors-livre.tsv`) ; un jeu, jamais | **en partie** : `default-only-in` existe (`crates/t3dd_project/src/catalog.rs`) ; aucune borne haute de la marque | **`mires-L3`** |
| E-WS-1 | [workspace](../../P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md) | l'étape nommée `mires` de `tools/check.sh`, jouée par la CI aux portes sur ses backends logiciels, et la commande `dev.test_scenes.check` derrière elle ; `mires-L3` écrit la commande dans `xtask` et les lignes de `tools/check.sh` et de `.github/workflows/ci.yml` | **manque** : aucune étape `mires` | **`mires-L3`** |
| E-WS-2 | workspace | `dev.crate_graph.check` admet qu'une crate de couche 5 de marque `development` dépende de `bench-runner` (`bench/shared`) | **manque** | **`mires-L3`** |
| E-WS-3 | workspace | à peser : les essais par mutation automatique (`cargo-mutants`, §8) comme contrôle de la force des essais du moteur, programme lancé à part | non tranché ; n'est pas une promesse de cette spec | — |

### La carte graphique et la présentation (P2)

| Id | Spec | Exigence | État au 2026-12-19 | Bloque |
|----|------|----------|--------------------|--------|
| E-GPU-1 | [gpu](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md) | des comptes de travail par portée et par image (soumissions, groupes, sommets, arguments indirects relus, octets copiés), lisibles comme `gpu.timing.get` ; le nombre de soumissions par file et le nombre de réveils du fil de veille (`t3dd-gpu-watch-<n>`), lisibles comme `gpu.queue.list` ; un lot nommé qui les livre | **manque** : `gpu.queue.list` dit la dernière valeur soumise (`submitted`), pas un nombre de soumissions ; aucun compte de réveils | **non bloquant** : `mires-L5` juge ces comptes s'ils existent à son ouverture ; sinon `mires-L6` les mesure au banc |
| E-GPU-2 | gpu | `bench/scene-immobile-gpu` joue le monde d'`idle-host`, en gardant ses cas | le banc n'est pas écrit | le lot du banc |
| E-GPU-3 | gpu | l'exemple `p2-image-d-essai` accepte `--set nom=valeur` ([reglages](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md) §3.12), pour que l'image d'essai ouverte dans le calibreur suive les réglages de la carte | **manque** : l'exemple prend `--project`, `--file`, `--size`, `--backend`, `--window`… mais pas `--set` | la fin du **temps 1 du calibreur** (lot de l'éditeur) |
| E-GPU-4 | gpu | `gpu.memory.status {by: kind \| account \| heap}` et `gpu.resource.list` lisibles depuis un module du même processus, sans passer par une commande, pour la mire `gpu-memory` (§3.5) | **en partie** : les commandes existent (`crates/t3dd_gpu/src/commands/memory.rs`) ; la lecture directe d'un module est à vérifier à l'ouverture du lot | **`mires-L8`** |
| E-PRS-1 | [presentation](011-presentation-sommaire-et-validation.md) | **le crochet d'essai qui retarde la caméra** : texte exact ci-dessous | **manque** | **`mires-L7`** |
| E-PRS-2 | presentation | la lecture des marqueurs d'image (§3.14 de la présentation) depuis un module du même processus, sans passer par une commande ; `present.latency.read` reste la voie des surfaces | **manque** : `present.latency.read` n'existe pas encore dans le code (lot `presentation-L3`) | **`mires-L6`** |
| E-PRS-3 | presentation | `bench/pacing` joue le monde de `cadence-under-load` sans charge, en gardant ses cas de C-6 | le banc n'est pas écrit (lot `bancs-L2`) | le lot du banc |
| E-PRS-4 | presentation, et le plan | `presentation-L2` ne fusionne qu'avec `idle-host` vert ; tout lot qui touche le rythme, la présentation ou la soumission après `presentation-L3` ne fusionne qu'avec `cadence-under-load` verte, et après `bancs-L1` avec `latency` verte (R7) | **manque** dans la présentation et dans `A-FAIRE-DANS-L-ORDRE.md` | l'ordre des lots de la présentation |
| E-PRS-5 | presentation | le nombre de réveils du fil de présentation, dans `present.status`, et un lot nommé qui le livre | **manque** | **non bloquant** : comme E-GPU-1 |
| E-PRS-6 | presentation, gpu, le plan | **le mot** : « mire » = scène d'essai qui juge ; l'image fixe de la première fenêtre = « image d'essai » ; le blanc de papier = « image de réglage ». Liste des lignes à réécrire : ci-dessous | **manque** | aucun lot ; à faire avec la réécriture de la présentation |

**E-PRS-1, le crochet d'essai qui retarde la caméra. Texte exact à verser dans la présentation** (§3.11
« La caméra lue au dernier instant », et sa surface de commande) :

> **Le crochet d'essai de la latence.** Le module `present` déclare un crochet d'essai de **marque `test`**,
> absent de toute sortie qui n'est pas `test` ou `development`. Allumé avec un nombre `k` d'images, il fait
> lire à chaque image `n` la caméra de l'image `n − k`, aux trois lectures de §3.11 (début de l'image,
> chemin `submit`, chemin `gpu`), comme si le moteur lisait la caméra `k` images trop tard. Les
> transformations des `k` dernières images vivent dans un anneau de `k + 1` cases, réservé à l'allumage :
> aucune allocation par image. Les marqueurs d'image (§3.14) ne changent pas : la latence mesurée de geste à
> affichage grandit d'environ `k` périodes. Éteint (`k = 0`, le défaut), le crochet ne coûte rien : aucune
> lecture, aucune mémoire. Commande : `present.test.camera_hold.set {images}` (classe `control`, marque
> `test`) ; `images` va de 0 à 60 ; la valeur que la mire envoie vient de son réglage
> `test_scenes.mutant.latency_hold_images` (défaut 3). Essais : `camera_hold_delays_the_shown_camera_by_k_images`
> (l'image `n` montre la caméra de `n − k`, aux trois lectures) ; `camera_hold_off_costs_nothing` (éteint :
> aucune allocation, aucune lecture de l'anneau) ; `camera_hold_absent_from_a_production_output`. Lot : celui
> qui livre les marqueurs, `presentation-L3`, ou un lot juste après lui, nommé par la présentation.

Sans ce crochet, la mire `latency` n'a pas de mutant sûr : aucun réglage ne la garantit rouge (deux images en
vol n'ont pas de seuil dans la règle 05, et `present.late_latch.mode = off` n'ajoute pas à coup sûr plus d'une
période). Elle n'entre donc pas au catalogue (R1) : **E-PRS-1 bloque `mires-L7`**.

### Le rendu, l'éditeur et les chantiers suivants

| Id | Spec | Exigence | État au 2026-12-19 | Bloque |
|----|------|----------|--------------------|--------|
| E-RG-1 | [render-graph](../../P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md) | les comptes par passe ; couper et rallumer une passe par commande (l'isolement), sans compiler de pipeline (C-3) | à vérifier au premier lot de mire d'image | le premier lot de mire d'image (P3) |
| E-SHP-1 | [shaders-et-pipelines](../../P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md) | un noyau de calcul de durée réglée, de marque `development`, pour la charge GPU de `cadence-under-load` après P3 | **tenu** : listé dans [004](../../P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/004-chaine-de-compilation-et-rechargement.md) (« noyau de durée réglée de `cadence-under-load` ») | — |
| E-REN-1 | [renderer](../../P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md), [image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md) | le **mode de référence** (échelle 1, N échantillons, aucune histoire, aucun cache, déterministe) ; chaque passe qui garde une histoire **déclare** ses images d'histoire, pour suivre et d'oubli ; le recensement d'une image ; nommer `motion-reprojection`, `fine-detail-flicker`, `object-detail`, `scale-render` et leurs lots ; la partie loin de l'origine en image (D12) au premier lot de mire d'image | **tenu** : mode de référence (renderer §3.19) ; `TemporalProfile { history_images, follow_images, forget_images, … }` avec « images pour suivre = 0 » (image temporelle, 009 et 014) ; les quatre mires nommées dans les lots du renderer (011) ; `ghost-resolve` nommée par l'image temporelle | — |
| E-ECL-1 | [éclairage et matières](../../P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md) | le banc de calibration de T-RND-28 prend FLIP dans `t3dd_test_scenes::measure` (un seul endroit) ; nommer `direct-light` et son lot | **en partie** : la spec nomme `lighting-calibration` ; `direct-light` n'est pas nommée | le lot de mire de la lumière directe |
| E-NIV-1 | [niveaux de rendu](../../P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md) | les niveaux nommés listables par commande ; aucune mire ne se joue en `auto` | à vérifier au premier lot de mire d'image | le premier lot de mire d'image |
| E-UI-1 | [interface en jeu](../../P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md) | écrire deux courtes lignes de texte sur l'image d'un hôte de développement qui n'est pas l'éditeur, pour les deux phrases d'une mire en mode regarder | non vérifié ; avant lui, les phrases vont au titre de la fenêtre et au journal | non bloquant |
| E-EDI-1 | [éditeur](../../P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md) | la part éditeur du calibreur (§3.14) : temps 0 à 4, sous ses noms `editor.calibrator.*` et ses fichiers | **tenu** : pas 7 et [018](../../P3-rendu-3d-editeur-et-personnages/009-editeur/018-editeur-calibreur-et-document-de-scene.md) ; temps 0 et 2 faits, temps 1 en partie | — |
| E-EDI-2 | éditeur | le temps 5 et la forme définitive : un programme par mire, son image renvoyée par la surface partagée de T-EDI-1, aucun programme de mire qui survive à l'éditeur, la lecture des comptes hors de la boucle (abonnement ou requête) et son essai d'allocation ; `editor-cadence` en plein écran et son lot ; `bench/editeur-au-repos` et `bench/editeur-vue-3d` jouent le monde d'`editor-cadence` | **en partie** : `editor-cadence` nommée au pas 3b (`editeur-cadence`) ; le temps 5 suit le pas 11 | le temps 5 |
| E-P3C-1 | [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md), [lumière indirecte](../../P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md) | nommer les mires du §3.7 et leurs lots ; la mesure de stabilité de C-11 (O-18) se range dans `measure` | **en partie** : `transparency` et des mires propres (ombres, ciel) nommées ; `mires-indirect-echelle`, `mires-indirect-fuites` nommées par la lumière indirecte ; `ghost-indirect`, `ghost-shadow-cache`, `ghost-reflection`, `ghost-fog`, `ghost-street`, `indirect-light`, `reflections`, `shadows` **pas encore nommées sous ces noms** | le lot de chaque mire (R7) |
| E-P3D-1 | personnages : [cheveux et poils](../../P6-monde-animation-audio-terrain-foules-film/371-cheveux-et-poils/003-cheveux-et-poils-sommaire-et-validation.md), [tissu et vêtements](../../P6-monde-animation-audio-terrain-foules-film/376-tissu-et-vetements/003-tissu-et-vetements-sommaire-et-validation.md) ; peau et yeux (spec à écrire, brief [004](../../P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/004-chantier-personnages.md)) | nommer les mires des personnages et leurs lots, sur ce contrat | **manque** | le lot de chaque mire |
| E-MONDE-1 | [registre et cuisson](../../P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md), [chargement](../../P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md), [monde ouvert](../../P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md) | nommer `object-detail` (fabrication des niveaux) et `world-detail` ; compter les cellules voulues non arrivées ; pour la bascule, une seule règle d'erreur projetée (Q-3), que la mire départage ; EX-13 (chaque niveau construit à partir des objets d'origine, clé par contenu) | **en partie** : `object-detail` nommée par le renderer ; `world-detail` **pas nommée** | le lot de `world-detail` |
| E-P6-1 | [particules](../../P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md), [terrain et végétation](../../P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md) | nommer les mires des particules, de l'eau, du terrain et de la végétation, et leurs lots | **en partie** : le terrain nomme ses mires (`foret`, `herbe`, `vallee`, `terrain-ombre-aretes`…) ; les particules reprennent `ghost-resolve` | le lot de chaque mire |
| E-P10-1 | [géométrie à détail infini](../../P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md), [éclairage global](../../P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md), [ombres détaillées](../../P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md), [textures virtuelles](../../P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md) | nommer leurs mires (`texture-detail`, et les mires de P3c qu'ils étendent) | **en partie** : `texture-detail` nommée ; l'éclairage global nomme `mires-gi-*` ; les ombres détaillées nomment `page-seams`, `thin-casters-far`… | le lot de chaque mire |

### Le plan

| Id | Où | Exigence | Bloque |
|----|----|----------|--------|
| E-PLAN-1 | [A-FAIRE-DANS-L-ORDRE](../../A-FAIRE-DANS-L-ORDRE.md) ; tables des lots [P1](../../P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md) et [P2](../000-presentation-du-chantier/002-table-des-lots.md) | inscrire `mires-L1a` à `mires-L8` et `calibreur-temps-0b`, chacun avec sa propre case, dans l'ordre de DEC-266 et de DEC-285 (1) ; l'ordre de `presentation-L2` après `mires-L5` (E-PRS-4). L'agent qui conduit les inscrit | le départ de chaque lot |

## Le mot « mire » dans les autres specs (E-PRS-6)

**La règle.** « Mire » désigne toujours **une scène d'essai qui juge** (le mot de DEC-285). L'image fixe que
montrent `p2-image-d-essai` et la première fenêtre s'appelle **« image d'essai »**. Le blanc de papier
s'appelle **« image de réglage »**. Le code ne change pas : ses noms sont anglais (`test_scene`,
`test_pattern`). Un compte rendu passé, une décision écrite ou une citation du mainteneur restent tels
quels. Lignes à réécrire, lues le 2026-12-19 :

| Fichier (sous `docs/specs/P2-fenetre-carte-graphique-et-affichage/`) | Lignes | Nouveau mot |
|---|---|---|
| `011-affichage-a-l-ecran-et-latence/012-presentation-objectifs-et-non-objectifs.md` | 66 | image de réglage |
| `011-…/022-presentation-le-rythme-des-images.md` | 408 | image de réglage |
| `011-…/031-presentation-plan-de-tests-et-de-mesures.md` | 24, 28, 290, 293 | image d'essai |
| `011-…/040-presentation-suite-lot-contenu-fichiers-possedes.md` | 9, 14 | image d'essai |
| `011-…/041-presentation-suite-le-premier-resultat-visible-un.md` | 25 | image d'essai |
| `011-…/063-presentation-decision-014-3-jeu.md` | 134 | image d'essai |
| `011-…/086-presentation-decision-018-2-apple-t3dd-window-avec-son-mainthreadtoken.md` | 17 | image d'essai |
| `011-…/087-presentation-decision-018-3-presentation-amendement-18-suite-3.md` | 6 | image d'essai |
| `011-…/094-presentation-decision-023-a-reprendre.md` | 10 | image d'essai |
| `011-…/095-presentation-decision-024-ce-que-le-premier-temps-de-presentation-l1-a.md` | 12 | image d'essai |
| `011-…/096-presentation-decision-025-ce-que-le-premier-resultat-visible-exemple-l1.md` | 4, 8, 9, 10, 11, 12, 14, 16, 17, 18, 19 | image d'essai |
| `010-carte-graphique/` : `012-…` l. 54, `035-…` l. 5, `041-…` l. 8, `044-…` l. 51, 57, 58, `065-…` l. 7, `067-…` l. 6, `075-…` l. 6, `076-…` l. 6, `085-…` l. 26, `086-…` l. 7, `093-…` l. 6, `105-…` l. 11, `114-…` l. 6, `147-…` l. 4 | — | image d'essai |
| `000-presentation-du-chantier/002-table-des-lots.md` | 48, 58, 62, 64 | image d'essai |

Restent tels quels : `074-presentation-decision-016-6-jugement.md` l. 24 (citation du mainteneur, où « mires »
a déjà le bon sens) ; `107-presentation-decision-036-validation.md` l. 4 (nom d'une branche).
