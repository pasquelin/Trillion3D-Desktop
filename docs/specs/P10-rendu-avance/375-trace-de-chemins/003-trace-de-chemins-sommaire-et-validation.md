# Design — Tracé de chemins : même scène que le temps réel, front d'onde, référence juste, comparaison chiffrée, débruiteurs spatial et temporel à nous, film

| | |
|---|---|
| **Chantier** | P10 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 |
| **Specs d'entrée** | `001-etude-unreal-trace-de-chemins.md` (en entier) ; étude `002-etude-recherche-trace-de-chemins.md` (2026-12-19) ; brief `docs/specs/P10-rendu-avance/000-presentation-du-chantier/001-chantier-rendu-avance.md` |
| **Crates concernées** | `t3dd_path_tracer` (neuve, module `path_tracer` : traceur, réseau en U, filtre du film) ; `t3dd_oidn` (neuve, crate-frontière, option, lot `trace-de-chemins-oidn`) ; lues sans y écrire : `t3dd_denoise` (propriétaire `022`), scène tracée et `gi_trace.slang` de `022` |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/006-sequenceur-et-film-sommaire-et-validation.md` (§3.10 à §3.15) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (§3.19) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` ; `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` (§3.66, §3.67, §3.70) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` (gigue pure) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (groupe `capture`) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` (B-li-1) ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (§3.18, §3.19) ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` (module `measure`) ; en cours : `021`, `022`, `031` de P10 (demandes au §13.1 de `008`) |

Sources de ce design, lues le 2026-12-19 : l'étude `001` et l'étude `002` en entier ; les décisions DEC-060,
DEC-069, DEC-075, DEC-083, DEC-086, DEC-101, DEC-141, DEC-142, DEC-148, DEC-149, DEC-182, DEC-264, DEC-265,
DEC-313, DEC-322, DEC-323 ; les techniques T-RND-9, T-RND-18, T-RND-28, T-FILM-5, T-FILM-6, T-GPU-17 ;
les specs ci-dessus aux sections citées. Rien ne vient du source de l'app de référence : ses constats sont
ceux de l'étude `001`. « Unreal » nomme l'app de référence, le concurrent à battre, jamais un modèle.

## Parties du document

| Partie | Contenu |
|---|---|
| [001-etude-unreal-trace-de-chemins.md](001-etude-unreal-trace-de-chemins.md) | étude d'Unreal : ce qu'il fait, défauts TDC-F1 à TDC-F13, exigences, questions |
| [002-etude-recherche-trace-de-chemins.md](002-etude-recherche-trace-de-chemins.md) | état de l'art sourcé au 2026-12-19, licences, brevets |
| [004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-12 et leurs réponses, techniques et décisions, existant réutilisé, propriété, face à Unreal, brevets, défauts locaux |
| [005-architecture-scene-integrateur-et-chemins.md](005-architecture-scene-integrateur-et-chemins.md) | 3.1 à 3.12 : vue d'ensemble, même scène, fonctions, front d'onde, échantillons et lumières, rebonds, volumes, spectre, modes, changements, lots, table des chemins |
| [006-comparaison-debruiteurs-film-et-editeur.md](006-comparaison-debruiteurs-film-et-editeur.md) | 3.13 à 3.20 : référence, comparaison, passes, débruiteur spatial, débruiteur temporel, aperçu progressif, vue partagée, export web |
| [007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) | 4. API ; 5. Exécution ; 6. Mémoire ; 9. Commandes, événements, réglages |
| [008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) | 10. Stack ; 12. Tests et bancs ; 13. Demandes, écarts, risques, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que ce design fait.** Il donne au moteur un **traceur de chemins** qui sert la vue de l'éditeur, la
comparaison au temps réel, le film et les bancs de lumière. Il fixe :

1. **la même scène** que le rendu temps réel : mêmes instances, même code de matière, mêmes lumières,
   même détail de géométrie ; aucune copie ;
2. un traceur **en front d'onde** piloté par la carte, sans permutation, avec requêtes de rayons et repli
   par traversée en calcul ;
3. une **référence juste** par défaut : aucun plafond, aucune approximation, roulette russe par énergie,
   arrêt au bruit mesuré ;
4. une **comparaison chiffrée** au temps réel : HDR-FLIP global et par classe de chemin, avec une règle qui
   refuse une référence trop bruitée ;
5. deux **étapes de débruitage hors temps réel**, posées sur le seul cadre de débruitage du moteur (celui
   de `022`) : le réseau en U spatial (poids Apache-2.0, exécuté par nos shaders) et le filtre du film
   (étape à part du travail de `367`, sans patch de couleur, reprojection du cadre de `022`) ;
6. un **aperçu progressif** : image lisible dès les premiers échantillons ; un changement ne ramène jamais
   le bruit à l'écran ; la vue qui bouge passe par le mode `path_traced` du cadre de `022` ;
7. le **film** : un moteur de sous-image pour `367`, avec classes de chemins et groupes de lumières ;
8. **rien ne coûte** quand l'image a convergé et que rien ne change.

**Ce qu'il ne fait pas.**

| Sujet | Où |
|---|---|
| accumulation du film, clé d'échantillon, obturateur, affinage, sorties | `367` |
| mode de référence par tramage, passes d'identifiants | `014` §3.19 |
| scène tracée et sa configuration « référence », traversée (matérielle et exacte en calcul, `gi_trace.slang`), cadre de débruitage `t3dd_denoise` et ses réglages, MetalFX (`gi_denoise_system`) | `022` |
| arbre de lumières, `sample_lights` | `015` |
| cuisson de la lumière (sondes précalculées sur toute carte, sans carte de lumière) | `370` §3.20 |
| détail de la géométrie virtualisée | `021` |
| fonctions de matière, lumières | `015` |
| ciel, atmosphère, lentille, fin d'image, mesure de C-11 | `024` |
| FLIP, stabilité, four | module `measure` de `t3dd_test_scenes` (`011`) |
| lumière indirecte temps réel | `370`, `022` |

**En quoi ce système fait mieux que l'app de référence.** Unreal montre du bruit jusqu'au dernier
échantillon, remet tout l'écran à zéro au moindre geste, biaise sa référence par défaut (plafond de 24,
caustiques approchées), trace une autre géométrie que la vue, n'a aucun traceur sans rayons matériels,
compile une permutation par matière et par option, et débruite le temps par une méthode brevetée sur un
mouvement estimé. Ce design répond à chacun (§2.7 de `004`) et vise **l'erreur d'Unreal en moins de la
moitié de son temps**, et une image lisible **dix fois plus tôt** après un changement. Ces chiffres ne sont
pas mesurés ; les bancs du §12 les publieront.

**C-10 et C-11.** Le traceur n'est pas sur le chemin de l'image d'un jeu : il n'enlève rien à C-10. Il sert
C-11 deux fois : il donne aux modules la référence qui mesure leur erreur (`bench/trace-meme-image`), et il
rend le film plus beau à temps égal (`bench/trace-film`).

## 2. Exigences reprises des specs

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) : EX-1 à EX-12, exigences
des briefs et des techniques, questions, décisions, face à Unreal, brevets, TDC-F1 à TDC-F13.

### 2.6 Ce qui existe déjà et que ce design réutilise

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.5)

### 2.7 Qui possède quoi

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.6)

## 3. Architecture

### 3.1 à 3.12 Scène, front d'onde, échantillons, rebonds, volumes, spectre, modes, changements, chemins

[005-architecture-scene-integrateur-et-chemins.md](005-architecture-scene-integrateur-et-chemins.md)

### 3.13 à 3.20 Référence, comparaison, passes, débruiteurs, aperçu, vue partagée, web

[006-comparaison-debruiteurs-film-et-editeur.md](006-comparaison-debruiteurs-film-et-editeur.md)

## 4. API publique

[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) (§4)

## 5. Modèle d'exécution

[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) (§5)

## 6. Mémoire

[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) (§6)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | état du traceur en données simples dans une ressource du monde ; numéros de trace, pas de pointeurs ; aucun `Rc` ni `Arc` | revue |
| D2 | oui | aucun travail du traceur sur le fil principal ; le graphe des passes se prépare en tâche de rendu (`012`) | revue |
| D3 | oui | simulation N+1, préparation N, carte N−1 : le traceur n'en bloque aucun ; seul le film attend la carte, hors temps réel (`367`) | revue ; essai de `367` |
| D4 | oui | files, plans et arbre réservés au démarrage de la trace, tailles tirées de la vue et des faits ; aucune allocation par image | **C-2** : `trace_allocates_nothing_per_frame` |
| D5 | oui | réglages déclarés par la dérivation de `163` ; aucune réflexion à l'exécution | revue |
| D6 | oui | front d'onde : un noyau par étape ; une variante « rayons » par matière à l'inventaire de `013` ; options en données | **C-3** : `trace_compiles_nothing_after_load` |
| D7 | oui | lancements indirects remplis par la carte ; aucune boucle processeur par objet, lumière ou pixel | revue ; `bench/trace-convergence` |
| D8 | oui | toutes les passes dans le graphe de `012`, structures lues par `accel_read` ; file de calcul asynchrone | revue |
| D9 | sans objet | aucune logique de jeu | — |
| D10 | oui | une matière éditée change sa variante « rayons » par le rechargement de `013` ; la trace repart sans relancer l'éditeur | `scene_change_keeps_previous_until_better` |
| D11 | oui | le film trace dans son processus (`367`) ; un plantage du traceur n'emporte pas l'éditeur | essai de `367` |
| D12 | sans objet | le traceur ne touche pas la simulation | — |
| D13 | oui | textures par pages résidentes, jamais d'attente ; avancement lu par l'anneau de `010` une image plus tard | revue ; compteur de manques |
| D14 | oui | une crate neuve (`t3dd_path_tracer`), aucune générique publique ; la crate-frontière `t3dd_oidn` est isolée et facultative | C-1 |
| D15 | oui | budget de lot mesuré ; la vue de l'éditeur reste fluide ; débruitage asynchrone | `bench/trace-reprise` |
| D16 | oui | convergé et immobile : zéro passe ; arbre, ciel, volumes refaits à leur changement seulement | **C-5** : `idle_converged_trace_costs_nothing`, `bench/trace-immobile` |

Défauts locaux relevés par l'étude : `TDC-F1` à `TDC-F13`, chacun avec sa réponse et sa vérification, en
[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.9).

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-18` rendu de référence par tracé de chemins | SHOULD | oui | ce design ; `pathtrace.render`, `pathtrace.compare` | conçu sans être mesuré |
| `T-RND-28` banc de calibration (FLIP, four, tracé de chemins) | MUST | oui | référence de `bench/trace-meme-image` ; four blanc en essai | conçu sans être mesuré |
| `T-FILM-5` accumulation, flou et profondeur exacts, repère de convergence | MUST | oui, avec `367` | moteur de sous-image ; bruit par demi-images | conçu sans être mesuré |
| `T-FILM-6` débruitage de film | SHOULD | oui | `006` §3.16, §3.17 ; Q-A | conçu sans être mesuré |
| `T-RND-9` sans réservoirs, arbre de lumières, filtre à nous | SHOULD | oui | §3.5 ; DEC-149 | conçu sans être mesuré |
| `T-GPU-17` structures d'accélération | SHOULD | par `022` et `010` | lecture seule | M2 sans unité de rayons |

### État de l'art

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Tri des rayons par la carte (DXR 1.2, Vulkan EXT) | Microsoft, GDC 2025 et 2026-02-26 ; Khronos, 2025-11-12 | jusqu'à 2× selon Microsoft, sur des jeux tracés | oui, second chemin | `bench/trace-convergence` |
| Cartes d'opacité | Microsoft, DXR 1.2 | jusqu'à 2,3× sur le feuillage découpé | oui, là où elles existent | `bench/trace-convergence` (scène de feuillage) |
| Front d'onde | Laine et coll., HPG 2013 | occupation, aucune permutation | oui | `bench/trace-convergence` |
| Sobol d'Owen par hachage ; erreur en bruit bleu | Burley, JCGT 2020 ; Ahmed et Wonka, SIGGRAPH Asia 2020 | moins d'erreur visible à échantillons égaux | oui | `bench/trace-convergence` |
| Arbre de lumières | Conty Estevez et Kulla, 2018 | milliers de lumières sans bruit croissant | oui | `bench/trace-convergence` (scène à 10 000 lumières) |
| Guidage par voxels englobants | Lu et coll., ACM TOG 2024 | moins d'erreur perçue à temps égal | oui, option | `bench/trace-guidage` |
| Réseau d'Open Image Denoise 2.5 (poids Apache-2.0) | Intel, 2026-08-18 | image lisible après quelques échantillons | oui | `bench/trace-debruitage` |
| Open Image Denoise 3, temporel | annoncé ; non publié au 2026-12-19 | moins de scintillement | à évaluer à sa sortie | `bench/trace-debruitage` |
| Débruiteur-agrandisseur de MetalFX | Apple, WWDC 2025 et 2026 | aperçu interactif plus fluide sur Apple | par `gi_denoise_system` de `022` seulement (ligne « aperçu du tracé de chemins ») | B-eg-6 de `022` ; `bench/trace-reprise` |
| Reconstruction neuronale d'Intel pour le tracé de chemins temps réel (débruitage et agrandissement joints) | Intel, billet « Neural Image Reconstruction for Real-Time Path Tracing », 2025 ; son débruiteur spatial de départ prédit des noyaux | aperçu à très peu d'échantillons | non : temps réel, donc cadre de `022` ; un réseau à noyaux prédits tombe sous US 10,475,165 | — |
| Agrandissement d'Open Image Denoise 3 (1× à 3×) | résumé non officiel d'un exposé de 2026 `[à vérifier]` | film rendu plus petit puis agrandi | à évaluer à sa sortie, après lecture de US 11,532,073 et US 10,475,165 | `bench/trace-debruitage` |
| AMD FSR Ray Regeneration | AMD, kit 2.4.0 | temps réel sur RX 9000 | non : une seule famille de cartes, Direct3D 12 seulement, licence de la partie neuronale non établie | — |
| ReSTIR PT, cache neuronal | NVIDIA | fort à peu d'échantillons | **non : DEC-149** | — |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Traceur et débruiteurs avec les défauts d'Unreal (2 048, 32, 6, 2 048, 0,001) | **non repris** : ces valeurs viennent de l'app de référence (DEC-071) | — |
| La matière d'un impact lue dans l'image éclairée ou un atlas | **dépassé** : la vraie matière est évaluée à chaque impact (§3.2) | `bench/trace-meme-image` |
| Une scène sans structure de rayons n'est jamais tracée | **dépassé** : traversée exacte en calcul de `022` (§3.12) | `compute_traversal_matches_hardware` |
| Atmosphère et nuages non tracés | **dépassé** : volumes justes (§3.7) | four blanc des volumes |

### Export web

[006-comparaison-debruiteurs-film-et-editeur.md](006-comparaison-debruiteurs-film-et-editeur.md) (§3.20) :
traceur gardé par la traversée exacte en calcul de `022`, réseau en U gardé sur WebGPU, filtre du film perdu, bibliothèque d'Intel perdue,
plusieurs cartes et spectre perdus.

## 9. Surface de commande

[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) :
commandes `pathtrace.*` et `denoise.*` (§9.1), événements (§9.2), exemples (§9.3).

### Réglages

[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md)
(§9.4) : table complète, défauts et origines, constantes gardées en dur et leur raison.

### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes du §9.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| mode de vue « tracé de chemins », avec le mode `preview` ou `reference` | menu de la vue 3D | `t3dd_editor` | `trace-de-chemins-editeur` | `pathtrace.start`, `pathtrace.stop` |
| avancement : échantillons, bruit estimé, convergé, biais actifs, chemin de traversée | barre et ligne d'état de la vue | `t3dd_editor` | `trace-de-chemins-editeur` | `pathtrace.status` |
| vue partagée temps réel et tracé, carte HDR-FLIP, chiffre de chaque côté | vue de diagnostic | `t3dd_editor` | `trace-de-chemins-comparaison` | `pathtrace.split_view`, `pathtrace.compare` |
| rapport de comparaison par classe de chemin | panneau | `t3dd_editor` | `trace-de-chemins-comparaison` | `pathtrace.compare` |
| vues de diagnostic : échantillons, bruit, lumières, rebonds, guidage, coût | vue de diagnostic | `t3dd_editor` | `trace-de-chemins-editeur` | `pathtrace.debug_view` |
| réglages du traceur et des débruiteurs | page de réglages | `t3dd_editor` | `trace-de-chemins-editeur` | `setting.set` |
| rendu d'une image de référence vers un fichier | action de la vue | `t3dd_editor` | `trace-de-chemins-editeur` | `pathtrace.render` |

Rien n'est accessible uniquement par ces panneaux.

## 10. Stack et dépendances

[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§10) :
poids Apache-2.0 livrés en données ; une crate-frontière facultative (`t3dd_oidn`, Apache-2.0, dossier
`unsafe` au lot).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Un grand noyau avec une permutation par matière**, comme Unreal | simple ; rapide où la carte trie | permutations et compilations (D6) ; gardé seulement comme second chemin trié, choisi par banc |
| **Copie de la scène propre au traceur** | indépendance | deux scènes qui divergent ; l'écart mesuré ne dit plus rien (EX-3) |
| **Plafond de luminance par défaut** (24 chez Unreal) | moins de lucioles | biais ; la référence ne juge plus rien (TDC-F3) |
| **Nombre fixe d'échantillons** | prévisible | gaspille sur les scènes simples, manque sur les difficiles ; l'arrêt au bruit tient la qualité |
| **Débruiteur temporel par régression du premier ordre** (Unreal) | qualité connue | brevet US 10,096,088 |
| **Moyenne non locale à poids de patchs de couleur** | méthode classique, forte | la revendication 1 de US 10,096,088 vise les poids tirés de patchs de couleur ; repli sans patch, en attendant l'avis du conseil (DEC-161) |
| **Fenêtre symétrique dans le rendu d'une image de film** | simple | casse la règle de `367` « une image ne dépend d'aucune autre » ; remplacée par l'étape `denoise` à part |
| **Un cadre de débruitage propre au traceur** | indépendance | deux cadres, deux espaces de réglages ; le cadre de `022` est le seul (décision du conducteur) |
| **Une traversée propre au traceur** | contrôle total | deux traversées divergent ; `gi_trace.slang` de `022` est la seule |
| **Réseau temporel neuronal** | état de l'art de production | brevets Disney (`002` §6.2) ; pas de poids ouverts au 2026-12-19 |
| **Bibliothèque de NVIDIA ou DLSS** | qualité | licence fermée (DEC-149) ; une seule famille de cartes |
| **ReSTIR PT** | très fort à peu d'échantillons | DEC-149 |
| **Bibliothèque d'Intel par défaut** | qualité égale, sans travail | C++, `unsafe`, pas de web ; gardée en option |
| **Traceur sur le processeur** | serveurs sans carte | lent ; une scène tracée de plus ; bloqué et dit (§3.12) |
| **Remise à zéro globale à tout changement** (Unreal) | simple | bruit à l'écran à chaque geste (TDC-F2) |

## 12. Plan de tests et de mesures

[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§12.1, §12.2)

## 13. Écarts, risques, questions ouvertes

[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.1 à §13.3)

### Questions pour le mainteneur

[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.5) :
Q-A débruiteur spatial par défaut ; Q-B lot du mode spectral ; Q-C nos propres poids. Le propriétaire de
la traversée en calcul (ancienne Q-E) et MetalFX (ancienne Q-D) sont tranchés : `022`.

### Ce qui n'a pas pu être vérifié

[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.4)

## 14. Découpage en lots

[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§14) :
seize lots, du lot `trace-de-chemins-brevets` au lot `trace-de-chemins-bancs`.

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Relue contre Unreal (fonctions du film et de la référence), D1–D16, l'état de l'art du web 2025-2026 et les brevets ; manques comblés : débruitage et scène tracée pris à 022 sans doublon, débruitage temporel du film en étape à part (règle de 367 tenue), repli hors US 10,096,088 avec avis du conseil avant le code, arbre de lumières de 015, fonctions du film d'Unreal ajoutées avec leurs propriétaires. Trois faits restent marqués « à vérifier ».
