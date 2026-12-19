# Design — Textures virtuelles : deux chemins sous une interface (éparse matérielle, table de pages), grille de zones pour les surfaces géantes, besoin écrit seulement quand une page manque, pages produites par la carte graphique, aucun travail au repos

| | |
|---|---|
| **Chantier** | P10 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 |
| **Specs d'entrée** | `docs/specs/P10-rendu-avance/031-textures-virtuelles/001-etude-reference.md` (en entier, §1 à §16) ; étude `002-etude-recherche-textures-virtuelles.md` (2026-12-19) ; brief `docs/specs/P10-rendu-avance/000-presentation-du-chantier/001-chantier-rendu-avance.md` ; étude du chargement `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/003-etudes-etude-assets-streaming-comment-lire-ce-document.md` §2.9 ; demande `R-TV-17` de 030 (`021-exigences-reponses-existant-et-frontieres.md`) |
| **Crates concernées** | `t3dd_virtual_texture` (existe, vide ; module `virtual_texture`, couche 3) ; lignes partagées listées au §14.3 de la partie 008 |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (§3.8 tas, §3.13 lectures vers le processeur, §3.17 éparse) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` ; `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` ; `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (tampon de visibilité, dérivées exactes) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` (§3.19 canaux, `sample_material_texture`) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` (biais de détail) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` ; `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` (§3.25 à §3.29) ; `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (§3.43.1) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md` (§3.26) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` (§3.11, §3.15) ; `docs/specs/P8-editeur-complet-export-web-et-ia/365-outils-de-debogage/006-outils-de-debogage-sommaire-et-validation.md` ; noyaux de `docs/specs/P3-rendu-3d-editeur-et-personnages/333-carte-graphique-noyaux-somme-prefixe-et-tri/` ; à écrire en même temps : 021, 022, 025 de P10 (aucun lien bloquant) |

Sources de ce design, lues le 2026-12-19 : l'étude d'Unreal `001` et l'étude de recherche `002` en
entier ; le brief du chantier ; les techniques T-RND-8, T-IO-9, T-IO-10 ; les décisions DEC-069,
DEC-101, DEC-148, DEC-167, DEC-264, DEC-313, DEC-322, DEC-323, DEC-334, DEC-336, DEC-342 ; les
designs ci-dessus aux sections citées. Rien ne vient du code d'Unreal : ses constats sont ceux de
l'étude `001`. « Unreal » nomme l'app de référence, le concurrent à battre, jamais un modèle
(DEC-069).

**Numérotation des défauts de `001`.** L'étude `001` donne deux fois `VTX-F12` et deux fois
`VTX-F13`. Ce design les nomme ainsi : `VTX-F12` (texture adaptative), `VTX-F12b` (reconstruction
au changement de réglage), `VTX-F13` (Metal sans tampon persistant), `VTX-F13b` (bruit de choix de
niveau), `VTX-F14` (bordures figées).

## Parties du document

Le texte de ce design est rangé en parties. Cet index garde le titre, la table, les sections tenues
par les contrôles (§7, §8, §9, « Dans l'éditeur », §11, §16, Statut) et, pour chaque section
déplacée, son titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-14 et questions Q-1 à Q-14 de `001`, demande `R-TV-17`, décisions reprises, ce qui existe déjà, qui possède quoi, face à Unreal fonction par fonction, défauts `VTX-F1` à `VTX-F14` |
| [005-architecture-chemins-adresses-et-echantillonnage.md](005-architecture-chemins-adresses-et-echantillonnage.md) | 3.1 à 3.9 : vue d'ensemble, module, deux chemins, grille de zones, pages et bordures, réserves physiques, table de pages et carte de niveau, échantillonnage et filtrage, table des chemins, petite et grosse machine |
| [006-besoin-production-residence-et-repos.md](006-besoin-production-residence-et-repos.md) | 3.10 à 3.19 : besoin (prédiction, écriture conditionnelle, retour matériel), traitement des demandes, producteurs (disque, calcul, dessin, procédural, couche écrite, redirection par niveau), compression sur la carte, résidence et éviction, pression et biais, invalidation par versions, texture adaptative, racines, rien quand rien ne change |
| [007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Commandes, événements, réglages |
| [008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) | 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes aux autres designs, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que ce design fait.** Il permet d'employer des textures plus grandes que la mémoire de la carte,
ou produites à la demande. Seules les parties vues restent en mémoire, à la résolution utile. Une
seule interface sert deux chemins : l'éparse matérielle, où l'API l'offre ; une table de pages
logicielle ailleurs. Une grille de zones se pose au-dessus pour les surfaces plus grandes qu'une
texture. Le besoin n'est écrit que quand une page manque. Les pages produites à l'exécution le sont
par la carte, sans aller-retour par le processeur.

| Ce que ce design ajoute | Section |
|-------------------------|---------|
| l'interface unique, le registre des textures virtuelles, les deux chemins, la grille de zones | §3.1 à §3.4 |
| les pages, les bordures du chemin à table, les réserves physiques par famille de format | §3.5, §3.6 |
| la table de pages, la carte de niveau résident, la fonction d'échantillonnage `vt_sample` et le filtrage | §3.7, §3.8 |
| le besoin mixte : plancher de `017`, écriture par le shader seulement pour une page qui manque, retour matériel en option | §3.10 |
| le traitement des demandes sur la carte, puis sur le processeur pour le disque | §3.11 |
| les producteurs : disque, composition en calcul, dessin, procédural, couche écrite, redirection par niveau | §3.12 |
| la compression des pages produites, sur la carte | §3.13 |
| l'âge des pages et l'éviction choisis sur la carte, la pression, le biais par classe | §3.14, §3.15 |
| l'invalidation par versions, sans mise à jour au hasard | §3.16 |
| la texture adaptative par zones, sans va-et-vient | §3.17 |
| les racines résidentes avant toute publication | §3.18 |
| rien quand rien ne change | §3.19 |

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|---|---|
| lecture des blocs, budget mémoire, priorité, classes de lecture, étage froid, deux chemins de la texture **ordinaire** par mips entiers | 017 (§3.25 à §3.29) ; ce design en est un client |
| cuisson des textures, tuiles de 64 Kio, section `vt_pages` du conteneur | 018 (§3.43.1) ; ce design dit ce qu'elle contient (§3.12.1) |
| capacités éparses, tas, lectures vers le processeur, mise à jour des correspondances | 010 (§3.8, §3.13, §3.17) |
| composition du sol, carte d'indices, décalques du sol | 030 (§3.26) ; le sol est un producteur |
| canaux et formats des matières, échantillonneurs | 015 (§3.19) |
| valeurs par niveau de rendu | 369 fixe seulement les niveaux et le groupe `textures` ; ce design possède les réglages `vt.*` et leurs valeurs par niveau (partie 007, Réglages) |
| lointain et carte réduite du monde | 372 (§3.11, §3.15) |
| géométrie à détail infini, ombres à pages | 021, 025 (P10, en cours d'écriture) |
| peinture de texture sur un maillage dans l'éditeur (l'outil) | P8 ; ce design fournit la couche écrite (§3.12.5) |
| cartes de lumière 2D | aucune en P3 (370, Q-LI-1) ; si un module s'ouvre, il devient un producteur (§3.12) |

**En quoi ce système fait mieux qu'Unreal.** Unreal est le minimum (DEC-069).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **zéro travail au repos** : aucune écriture de besoin, aucune compaction, aucune lecture vers le processeur, aucune analyse quand vue, visibilité et matières sont immobiles ; Unreal rejoue toute sa chaîne à chaque image | `VTX-F1`, `VTX-F2`, `VTX-F3` | C-5 : `vt_idle_costs_nothing` ; `bench/scene-immobile-gpu` avec le module actif |
| **page nette plus tôt** : une page produite par la carte est prête à l'image N+1 ; une page du disque à N+1 plus le temps de lecture ; Unreal attend au moins trois images | `VTX-F6`, CL-2 | `prep-vt-reaction` : images entre le besoin et la page nette, des deux côtés |
| **aucune perte silencieuse** : toute saturation est comptée, dite par un événement, et compensée (capacité qui grandit, biais local) | `VTX-F8`, CL-3, CL-4 | `vt_feedback_overflow_is_reported` ; `prep-retroaction` |
| **aucune attente sur un fil de rendu**, éditeur compris | `VTX-F5`, CL-8 | `vt_never_blocks_a_frame` ; `prep-streaming-coupure` (99,9e centile) |
| **moins de mémoire et une lecture de moins** sur le chemin éparse : aucune bordure (12,9 % de texels), anisotropie entière | `VTX-F14`, CL-11 | `prep-eparse-contre-table` |
| **image sans bruit de niveau** au chemin à table aux niveaux hauts ; filtrage stochastique avec réemploi aux niveaux bas | `VTX-F13b` | `prep-vt-filtrage` ; C-11 |
| **budget en temps mesuré**, pas en nombre de pages | `VTX-F7` | `prep-vt-production` |
| **aucune limite d'espaces ni de 4 096 pages par axe** ; une texture ne floute pas une autre | CL-4, CL-5, `VTX-F8` | `vt_no_space_limit` ; `vt_bias_is_per_class` |
| **changer un réglage ne recrée rien** : la réserve grandit ou rend des blocs | `VTX-F12b`, CL-13 | `vt_pool_resize_recreates_nothing` |
| **plus d'images par seconde à image égale ou meilleure** (C-10, C-11) | §10 de `001` | `bench/cmp-textures-virtuelles` : images par seconde, pixels flous pendant un trajet, des deux côtés |

## 2. Exigences reprises des specs
[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md)
### 2.6 Ce qui existe déjà et que ce design réutilise
[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md)
### 2.7 Qui possède quoi
[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md)
## 3. Architecture
[005-architecture-chemins-adresses-et-echantillonnage.md](005-architecture-chemins-adresses-et-echantillonnage.md)
### 3.1 à 3.9 Chemins, zones, pages, réserves, table, échantillonnage, table des chemins
[005-architecture-chemins-adresses-et-echantillonnage.md](005-architecture-chemins-adresses-et-echantillonnage.md)
### 3.10 à 3.19 Besoin, production, résidence, invalidation, adaptative, racines, repos
[006-besoin-production-residence-et-repos.md](006-besoin-production-residence-et-repos.md)
## 4. API publique
[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md)
## 5. Modèle d'exécution
[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md)
## 6. Mémoire
[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun objet à ramasse-miettes : textures virtuelles et producteurs par handles générationnels (`VirtualTextureId`, `ProducerId`) ; aucun `Rc` ni `Arc` | revue ; `vt_handle_reuse_is_detected` |
| D2 | oui | Traitement des demandes réparti par tranches de clés sur les workers ; aucune tâche d'analyse unique ; aucun verrou global (§5) | `prep-vt-production` (C-4) |
| D3 | oui | Besoin écrit à l'image N, traité au point de service de N+1, pages visibles à N+1 ou plus tard, sans attente ; la carte produit pendant que le processeur prépare | `vt_request_answered_next_frame` |
| D4 | oui | Tampons de demandes, listes et tables réservés au départ et dimensionnés sur l'occupation mesurée ; aucune allocation par image | **C-2** : `vt_service_allocates_nothing` |
| D5 | oui | Descripteurs et en-têtes de pages en format lisible sans désérialisation (018) ; réglages et commandes déclarés par les macros du socle | revue |
| D6 | oui | Une seule fonction `vt_sample` dans le programme de matière ; le chemin (entière, éparse, table) est un champ du descripteur lu par branche uniforme ; aucune variante par texture ; pipelines du producteur créés au chargement | **C-3** ; `vt_sampling_adds_no_variant` |
| D7 | oui | Demandes, allocation, composition, compression et mise à jour de la table pilotées par la carte ; aucune boucle du processeur par page produite par la carte | `vt_gpu_pages_touch_no_cpu` |
| D8 | oui | Passes déclarées au graphe de rendu (012) avec leurs accès ; barrières automatiques ; écriture de la réserve à un point déclaré | revue ; validation de 012 |
| D9 | sans objet | aucune logique de jeu ; les producteurs procéduraux sont des graphes de matière cuits (015), pas des scripts | — |
| D10 | oui | Un changement de taille de réserve ajoute ou rend des blocs ; une recette changée se recuit seule ; une texture virtuelle se recharge à chaud page par page | `vt_pool_resize_recreates_nothing` ; `vt_hot_reload_keeps_pages` |
| D11 | oui | Le mode Play garde ses textures virtuelles dans le processus enfant ; l'éditeur ne lit que des commandes | essai de plantage du mode Play (P8) |
| D12 | oui | Grille de zones pour les surfaces du monde ouvert ; adresses en zones entières, aucune coordonnée en `f32` au-delà d'une zone | `vt_zone_precision_at_100_km` |
| D13 | oui | Lectures par 017, en fond ; tuiles prêtes pour la carte ; production jamais attendue ; aucune lecture de la carte attendue (sondage de la clôture, 010 §3.13) | `vt_never_blocks_a_frame` ; `prep-streaming-coupure` |
| D14 | oui | Une crate de couche 3 ; aucune générique publique ; le producteur est un trait objet | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Production sous budget en temps mesuré ; aucune image ne porte un pic de pages ; repli sur l'ancêtre résident, jamais de trou | **C-6** sur `prep-streaming-coupure` |
| D16 | oui | Époques immobiles : le shader n'écrit rien, aucune passe, aucune lecture ; tout résident : tampon vide, dispatch à zéro groupe ; module éteint : rien | **C-5** : `vt_idle_costs_nothing`, `vt_off_costs_nothing` |

Défauts locaux relevés par l'étude : `VTX-F1` à `VTX-F14`, chacun avec sa réponse et sa
vérification, en [004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md)
(§2.9).

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-8` texture virtuelle à deux chemins | SHOULD | oui | éparse matérielle et table logicielle sous une interface (§3.3) ; 017 garde le chemin des mips entiers | éparse Metal : mesurable ; table : mesurable ; D3D12, Vulkan : conçus |
| `T-IO-9` gestionnaire de résidence unique, budget en millisecondes | MUST | oui (client) | `ResidencyClient` de 017 ; pages du disque comme unités ; réserve comptée dans le budget `Gpu` (§3.14) | mesurable |
| `T-IO-10` rétroaction à coût nul au repos, mixte, racines résidentes, aucune perte silencieuse | SHOULD | oui | §3.10, §3.18, §3.19 ; brevets lus (étude `002` §6) | mesurable (`prep-retroaction`) |
| `T-IO-6` conteneur à blocs, un codec par bloc | MUST | oui (usage) | tuiles du disque = étendues de 018 | mesurable |
| `T-REG-2` une valeur par niveau de rendu | MUST | oui | groupe `textures` de 369 (§9) | mesurable |
| `T-MON-10` terrain, même producteur que la texture virtuelle | MUST | oui (contrat) | producteur de composition de 030 (§3.12.2) | mesurable |
| `T-GPU-11` pilotage par la carte | MUST | oui | §3.11, §3.12.2, §3.13 | mesurable |
| noyaux de tri et de somme de préfixe | MUST | oui (usage) | compaction des demandes, sélection des pages à évincer (`333`) | mesurable |
| `T-NON-1` | — | respecté | aucun réservoir gardé d'une image à l'autre | — |

### État de l'art

| Technique récente | Source (lue le 2026-12-19) | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|---|---|---|:---:|---|
| textures éparses à placement, correspondances mises à jour par la file | Apple, page de référence `MTL4CommandQueue.updateTextureMappings(_:heap:operations:count:)` ; table des capacités de Metal : palier Apple8 (étude `002` [R3]) | aucun encodeur dédié ; mises à jour groupées par point de service | oui, là où l'appareil l'offre | `prep-eparse-contre-table` |
| compteurs d'accès par tuile, palier 2 | Apple, `getTextureAccessCounters` ([R1], [R2]) | besoin sans écriture dans le shader | à mesurer (Q-VT-3) | `prep-retroaction` |
| retour d'échantillonnage `MinMip` | Microsoft, Sampler Feedback ([R7], [R8]) | besoin exact sans code de matière | oui, Direct3D 12 | conçu sans être mesuré |
| dédoublonnage par opérations de vague | HLSL modèle 6.5 `WaveMatch` ([R13]) | une écriture par vague au lieu d'une par pixel | oui | `prep-retroaction` |
| filtrage stochastique après le shading | Pharr et coll., I3D 2024 ([R14]) | une lecture de moins au chemin à table | oui, niveaux bas | `prep-vt-filtrage` |
| réemploi d'échantillons, filtrage collaboratif | Wronski, I3D 2025 ([R15]) ; Akenine-Möller et coll. 2025 ([R16]) | moins de crénelage en agrandissement | oui, avec le précédent | `prep-vt-filtrage` |
| texture virtuelle adaptative | Ubisoft, Far Cry 4, GDC 2015 ([R11]) | 10 texels par cm sur 10 km | oui, en mieux (§3.17) | `prep-vt-adaptative` |
| carte d'indices de matière + texture virtuelle pour le sol | études de 030 (Ubisoft, Activision, Sucker Punch) | deux à trois lectures au lieu de douze, forme tassée à deux couches (§3.8.5) | oui (030), écart dans la bande trilinéaire au chemin à table (Q-VT-6) | `prep-terrain-matiere` |
| compression des pages en calcul | Betsy (Godot) ; encodeurs ASTC en calcul ([R18], [R19]) | page rendue sans aller-retour | oui, encodeur à nous | `prep-vt-compression` |

### Notions tirées de Trillion3D

Le dossier de cette spec n'a pas d'étude de Trillion3D : sans objet. Trillion3D a ses propres
textures virtuelles (étude de l'export, `P7-…/023-…/015-…` ligne « Runtime ») ; le chemin 1 de
l'export les emploie (« Export web » ci-dessous). Aucune notion n'en est reprise ici.

### Export web

| Fonction du système | Chemin 1 : par Trillion3D | Chemin 2 : notre moteur avec WebGPU | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| texture virtuelle lue du disque | réduite | gardée (table) | chemin 1 : textures virtuelles de Trillion3D, tuiles recuites à son format ; chemin 2 : chemin à table, pages `vt_pages` cuites pour le profil web |
| chemin éparse | perdu | perdu | WebGPU n'a pas d'éparse ; le chemin à table le remplace, dit par `reduced.sparse` (374) |
| pages produites par la carte (sol, décalques) | réduite | gardée | chemin 1 : pages précuites à une résolution fixe, avertissement nommé |
| texture adaptative | réduite | gardée | chemin 1 : niveau de zone figé à la cuisson |
| couche écrite (peinture) | réduite | gardée | chemin 1 : aplatie dans une texture ordinaire |
| retour matériel | perdu | perdu | écriture par le shader seule |

## 9. Surface de commande
[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) : lectures d'état, réserves, pages, besoin, producteurs, invalidation, préchargement, traces, vues de diagnostic, événements (§9.1 à §9.6). L'étude `001` §16 demande : vider le cache de pages, vider aussi le cache du disque, recréer les réserves, lire l'état, lister les réserves, l'usage par producteur, voir la résidence, voir le niveau demandé, colorer les bordures, signaler les erreurs de décodage, statistiques, couper le besoin, régler budgets, péremption, staging, réserves, biais, choisir si une texture est virtuelle, régler une texture produite, construire ses bas niveaux, invalider, précharger, demander des tuiles pour une taille d'écran, enregistrer et rejouer, capturer. Tout y est, sans interface graphique.
### Réglages
[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) : table complète `vt.*`, défauts et leur origine, valeur par niveau de rendu, constantes gardées et leur raison.
### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes de §9.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| réserves : occupation par famille de format, budget, pression, biais par classe, chemin pris | panneau « Textures virtuelles » | `t3dd_editor` | `textures-virtuelles-editeur` | `vt.status`, `vt.pool.list` |
| liste des textures virtuelles : taille, zones, pages résidentes, producteur, priorité | tableau du panneau | `t3dd_editor` | `textures-virtuelles-editeur` | `vt.list`, `vt.get` |
| propriétés d'une texture virtuelle produite (taille, page, couches, format, priorité, adaptative, bas niveaux cuits) | lignes d'inspecteur | `t3dd_editor` | `textures-virtuelles-editeur` | `vt.get`, `vt.set`, réglages de recette (018) |
| « texture virtuelle ou non » d'une texture | case de l'inspecteur de l'asset | `t3dd_editor` | `textures-virtuelles-editeur` | `cook.texture.virtual` (018) |
| construire les bas niveaux cuits d'une texture produite | bouton de l'inspecteur | `t3dd_editor` | `textures-virtuelles-editeur` | `vt.bake_low_levels`, `job.*` |
| niveau demandé, niveau résident, pages en retard, bordures colorées par niveau, erreurs de décodage | vue de diagnostic de la vue 3D | `t3dd_editor` | `textures-virtuelles-editeur` | `vt.debug.view` |
| besoin : demandes par image, saturation, capacité, coût de la passe | courbes du panneau | `t3dd_editor` | `textures-virtuelles-editeur` | `vt.stats`, `vt.feedback.status` |
| enregistrer et rejouer les demandes d'un trajet | boutons du panneau | `t3dd_editor` | `textures-virtuelles-editeur` | `vt.trace.record`, `vt.trace.stop`, `vt.trace.replay` |
| emprises : poser, caler sur le terrain ou une sélection, texture portée, boîte dans la vue 3D | outil de placement, lignes d'inspecteur, poignées de la vue 3D | `t3dd_editor` | `textures-virtuelles-editeur` | `vt.footprint.add`, `vt.footprint.fit`, `vt.footprint.set`, `vt.footprint.list` |
| options d'une primitive : textures où elle écrit, dessin dans la passe principale, niveaux grossiers sautés, couverture minimale, ordre d'écriture | lignes d'inspecteur de la primitive | `t3dd_editor` | `textures-virtuelles-editeur` | `vt.primitive.set`, `vt.primitive.get` |
| nœuds « écrire dans la texture virtuelle », « remplacer à l'écriture », « lire la texture virtuelle », niveau écrit | nœuds de l'éditeur de matière (015, `R-VT-8`) | `t3dd_editor` | lot de 015 | commandes du graphe de matière (015) |
| import d'un groupe UDIM en un asset | case et aperçu des tuiles de l'import (018, `R-VT-9`) | `t3dd_editor` | lot de 018 | commandes d'import (018) |
| la ligne d'essai `world.texture_pool` de la fenêtre de réglages (`sample_data.rs`) | remplacée par les réglages réels `vt.pool.*` | `t3dd_editor` | `textures-virtuelles-editeur` | réglages `vt.pool.*` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) : aucune dépendance tierce neuve. Encodeur des pages en Slang, écrit par nous ; liaisons éparses par `t3dd_gpu` (010) ; aucune crate-frontière neuve.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| table de pages logicielle seule, partout | un seul code, portable | refuse le gain matériel : bordure de 12,9 %, une lecture de plus, anisotropie bornée (DEC-167) |
| éparse matérielle seule | aucune table, aucune bordure | absente du web et de certains appareils ; bornée par le côté maximal d'une texture (étude `002` §2.2) |
| besoin écrit par un pixel sur 256 à chaque image (forme d'Unreal) | simple | `VTX-F1` : coût constant au repos ; l'écriture conditionnelle ne coûte rien quand tout est résident |
| besoin par la visibilité seule, sans shader | aucune écriture | ne voit ni le niveau exact ni les coordonnées de texture dépendantes (étude `002` §3.1) |
| âge des pages tenu sur le processeur | simple | une lecture par page vue et par image (`VTX-F1`, `VTX-F9`) |
| table de pages en espaces partagés, identifiant sur 4 bits | mot de 32 bits | `VTX-F8`, CL-4 : 16 espaces au plus ; nous adressons par l'index du descripteur dans la table des ressources |
| remplir la table par des quads dessinés | forme connue | un calcul par page, borné et compté, n'a ni état de dessin ni passe par niveau et par couche |
| niveau tiré au hasard partout | une lecture | `VTX-F13b` : bruit en pause et en capture ; gardé seulement aux niveaux bas, avec réemploi |
| mise à jour continue au hasard des pages produites | masque les pages périmées | `VTX-F3` : travail sans besoin, non déterministe ; les versions disent quoi refaire |
| production forcée et synchrone en éditeur | qualité de cuisson | `VTX-F5` : chemin à part, non testé ; l'éditeur prend le chemin du jeu ; une capture hors temps réel attend hors de l'image (`vt.settle`) |
| fondu d'arrivée porté par une carte de résidence fractionnaire | arrivée douce | brevet US 10 388 058 actif jusqu'en 2037 (étude `002` §6) ; l'image temporelle (032) adoucit déjà |
| reprendre un encodeur de texture tiers en calcul | gain de temps | licences non lues, aucun ne couvre BC7, BC5, BC4 et ASTC 4×4 ensemble (étude `002` §5.2) |
| budget en nombre de pages | simple | `VTX-F7` : ignore le coût réel ; le temps de la carte se mesure |

## 12. Plan de tests et de mesures
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§12.1 à §12.4)

## 13. Écarts, risques, questions ouvertes
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.1 à §13.6)
### Questions pour le mainteneur
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.5)
### Ce qui n'a pas pu être vérifié
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.4)
## 14. Découpage en lots
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§14 à §14.3)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Relue contre Unreal (fonctions), D1–D16 et l'état de l'art du web 2025-2026 ; manques comblés : époque des objets qui bougent, compte des lectures du sol par chemin et par niveau (promesse de 030 tenue, un écart borné posé en Q-VT-6), emprise et écriture par la matière pour fondre les objets dans le sol, UDIM, bord de tuile au chemin éparse, paliers Metal. Deux lectures d'Unreal restent à faire au lot des raccords.
