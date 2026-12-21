# Design — L'animation de personnages : clips et codec, lots, transitions, solveurs, visages, peau sur GPU, foules

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 |
| **Specs d'entrée** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/001-etude-reference.md` (en entier, §14 à §18 compris) ; études `002-…` à `008-…` du même dossier (2026-11-18, mises à jour le 2026-12-18) ; brief `docs/specs/P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/002-chantier-animation-audio-interface.md` |
| **Crates concernées** | `t3dd_animation` (existe, vide) ; neuves : `t3dd_animation_solve`, `t3dd_animation_face`, `t3dd_animation_match`, `t3dd_animation_learned`, `t3dd_animation_cook` ; lignes de couture dans `t3dd_math`, `t3dd_scene`, `t3dd_renderer`, `t3dd_editor` (§14) |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `…/163-reglages-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` ; brouillons voisins lus : `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md`, `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md`, `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md` (tous brouillons du 2026-12-18, lus pour ce qu'ils disent de l'animation) ; spec sans design encore : `367-sequenceur-et-navigation` |

Sources de ce design, lues le 2026-12-18 : la spec et les sept études du dossier, en entier ; le brief du
chantier ; les décisions DEC-024, DEC-133, DEC-134, DEC-171, DEC-173, DEC-178 à DEC-182, DEC-296, DEC-313,
DEC-323 à DEC-350, DEC-360, DEC-362 (texte complet de les specs) ; les règles `02` à `05`
et `07` à `11` ; les designs ci-dessus, leurs parties qui touchent l'animation (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12 et §3.20,
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, §3.9, §3.16, `ordonnanceur.md` §3.23, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20, `014-rendu-de-la-scene` §3.5,
§3.6, §3.21) ; le code des crates `t3dd_math` et `t3dd_collections` (exports publics) ; les pages web
citées en §8, vérifiées le 2026-12-18 (DEC-313). Rien ne vient du source de l'app de référence : les
constats sur elle sont ceux de la spec et des études. « Unreal » nomme l'app de référence, le concurrent à
battre, jamais un modèle (DEC-323).

## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par
les contrôles (§7, §8, §9, « Dans l'éditeur », §11, §16, Statut) et, pour chaque section déplacée, son
titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [010-exigences-reponses-et-existant.md](010-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-52, questions Q-1 à Q-31, décisions, ce qui existe déjà et que ce design réutilise, qui possède quoi, face à Unreal choix par choix, brevets, défauts locaux ANI-F1 à ANI-F36 |
| [011-architecture-modules-et-place-dans-le-pas.md](011-architecture-modules-et-place-dans-le-pas.md) | 3.1 à 3.7 : vue d'ensemble, crates, modules au choix, classes A et B, lots, place dans le pas (§5), quatre niveaux, table des chemins, mémoire (§6), scène immobile, multijoueur |
| [012-squelettes-poses-clips-et-codec.md](012-squelettes-poses-clips-et-codec.md) | 3.8 à 3.14 : squelette, pose et lot, codec d'exécution, archive et cuisson, bornes cuites, courbes, événements |
| [013-programme-transitions-budget-et-partage.md](013-programme-transitions-budget-et-partage.md) | 3.15 à 3.18 : programme compilé, états et transitions, budget, partage de pose |
| [014-solveurs-sol-reciblage-et-physique.md](014-solveurs-sol-reciblage-et-physique.md) | 3.19 à 3.26 : objectifs et solveurs, précision en pixels, sol, racine, rig cuit, reciblage, physique et poupée active, attaches |
| [015-visages-recherche-de-mouvement-et-controleurs-appris.md](015-visages-recherche-de-mouvement-et-controleurs-appris.md) | 3.27 à 3.29 : visages, recherche de mouvement, contrôleurs appris, formats cuits |
| [016-peau-sur-gpu-et-foules.md](016-peau-sur-gpu-et-foules.md) | 3.30 à 3.35 : peau compacte, pose sur la carte et passe de peau, morphs, foule, variété, replis |
| [017-sequence-clip-enregistrement-et-outils.md](017-sequence-clip-enregistrement-et-outils.md) | 3.36 à 3.46 : un seul outil de séquence et de clip, enregistrement, débogage, import, panneaux, chargement, sorties, film |
| [018-api-publique.md](018-api-publique.md) | 4. API publique |
| [019-commandes-reglages-tests-et-bancs.md](019-commandes-reglages-tests-et-bancs.md) | 9. Surface de commande, Réglages, constantes ; 12. Plan de tests et de mesures |
| [020-dependances-ecarts-questions-et-lots.md](020-dependances-ecarts-questions-et-lots.md) | 10. Stack et dépendances, Frontières non Rust ; 13. Écarts, risques, demandes aux autres designs, questions, non vérifié ; 14. Découpage en lots |

## 1. Objectifs et non-objectifs

Ce design anime les personnages, du héros à la foule, avec **un seul format** de squelette, de clip et
de pose (DEC-335). Il établit :

- **le codec de clips à nous** (DEC-179), à accès direct en mémoire, et son **niveau d'archive** pour le
  disque (DEC-339) ;
- **l'évaluation par lots** de personnages qui partagent un squelette, en SIMD sur le CPU, et la même
  donnée lue sur la carte pour la foule (DEC-180, DEC-335) ;
- **le programme compilé** (mélanges, champs, états, transitions par inertialisation, actions, couches),
  en données ou en Rust, sans script visuel (DEC-024, D9) ;
- **deux classes d'état** : l'autorité (identique entre machines, rejouée) et le cosmétique (DEC-180) ;
- **les courbes en trois niveaux d'identité** et **les événements en messages triés** (DEC-339) ;
- **les solveurs sans état par lots**, à la précision d'un pixel, avec le **sol lu avant le calcul**
  (DEC-339) ; le rig procédural en suite d'opérations cuite ; le reciblage mixte (DEC-335) ;
- **le raccord avec la physique** sans retard près du joueur, et **le choix des actes et des profils** de la
  poupée active, dont les réflexes sont ceux de la bibliothèque `Trillion3D-Physics` (DEC-133, DEC-335, DEC-362) ;
- **les visages** en module creux séparé, visèmes cuits, importeur OpenRigLogic facultatif (DEC-339) ;
- **la recherche de mouvement** en module, et **l'interface d'inférence par lots** des contrôleurs appris
  (DEC-180, DEC-339) ;
- **la peau sur la carte** : un seul chemin, compacte à 8 influences, une fois par image pour toutes les
  passes (DEC-335), quaternions duaux actifs par défaut sur les régions détectées (DEC-349) ; **la foule**
  sur la carte ; **les décalques sur personnages** en espace UV (DEC-349, T-EFX-17) ;
- **l'apport de l'animation à l'outil unique de séquence et de clip** (DEC-335) et l'enregistrement.

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| document de séquence, transport, éditeur de courbes, plans, prises, rendu d'une séquence | design du séquenceur (`367`) |
| solveur physique, poupée (asset, modes, moteurs, poids par corps, contrat de retard), porte de requêtes, mouvement de personnage | `027-physique` (DEC-296, DEC-330) |
| requête de sol du terrain | `030-terrain-et-vegetation` (`GroundQuery`) |
| registre, cuiseur, paquets ; chargement, résidence | `018`, `017` |
| scène de la carte, culling, vecteurs de vitesse, géométrie virtualisée | `014-rendu-de-la-scene`, P10 |
| modèles appris entraînés ; squelette et poids automatiques | P8 (DEC-180, DEC-135) |
| décisions de l'IA des PNJ | chantier P6 des PNJ et foules |
| recherche de mouvement à plusieurs rôles | après la première version (DEC-335) |

**En quoi ce système fait mieux qu'Unreal.** L'animation touche au temps de l'image et à sa beauté : elle
apporte à **C-10** un coût par personnage plus bas (lots, aucune complétion par personnage, pose
inchangée gratuite, peau une fois par image) et à **C-11** un mouvement plus juste (aucun événement perdu,
pieds au sol à la précision d'un pixel, reciblage avec contacts, transitions sans double évaluation,
foule mélangée au lieu de textures figées). Les deux se lisent ensemble sur `bench/cmp-personnages`
(§12.5). **Aucun chiffre de cette table n'est mesuré** : ce sont des cibles, chacune avec son banc.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| plus de personnages par image : lots de 4 à 16 personnages par tâche, aucun travail du fil principal, pose inchangée gratuite ; cible ≤ 50 µs de CPU par héros et ≤ 10 µs par proche | `ANI-F1`, `ANI-F2`, `ANI-F5`, `ANI-F10` | **C-10** sur `bench/cmp-personnages` (10 à 10 000 personnages) ; `prep-anim-eval-lots` |
| une foule animée par squelette et mélangée, là où Unreal recommande des textures cuites ; nombre de lancements GPU fixe ; cible 10 000 figurants ≤ 1 ms de carte | `ANI-F12`, `ANI-F35` ; forum d'Unreal du 2025-08-05 | `bench/animation-foule`, `prep-foule-vs-textures` |
| moins de mémoire : pose `f32` de 40 octets par os contre 96 ; clips à parité d'ACL 2.2 en mémoire, archive plus petite sur disque (à mesurer) ; formes de visage factorisées (QMF-Blend : 3,2 à 4,6 fois mieux que la décomposition) | `ANI-F4`, `ANI-F6`, `ANI-F20` | `prep-anim-codec`, `prep-anim-codec-disque`, `prep-face-qmf` |
| mouvement plus réaliste : zéro événement perdu ; pieds à un pixel avec plancher en mm et orteil verrouillé ; reciblage cuit avec contacts (ReConForM : 70 % de pénétration du sol en moins) ; aucun retard avec la physique près du joueur | `ANI-F9`, `ANI-F13`, `ANI-F14`, `ANI-F18`, `ANI-F19`, `ANI-F30` | **C-11** sur `bench/cmp-personnages` (glissement, pénétration, sauts de pose) ; `prep-anim-evenements`, `prep-ik-sol` |
| la même scène coûte pareil sur Apple : SIMD des lots par `t3dd_math` sur toutes les cibles (Unreal éteint son chemin vectorisé sur macOS et iOS) | `ANI-F22` | `prep-anim-eval-lots` sur x86-64 et arm64 |

## 2. Exigences reprises des specs
[010-exigences-reponses-et-existant.md](010-exigences-reponses-et-existant.md)
### 2.6 Ce qui existe déjà et que ce design réutilise
[010-exigences-reponses-et-existant.md](010-exigences-reponses-et-existant.md)
### 2.7 Qui possède quoi
[010-exigences-reponses-et-existant.md](010-exigences-reponses-et-existant.md)
## 3. Architecture
[011-architecture-modules-et-place-dans-le-pas.md](011-architecture-modules-et-place-dans-le-pas.md)
### 3.8 à 3.14 Squelette, pose, codec, archive, bornes, courbes, événements
[012-squelettes-poses-clips-et-codec.md](012-squelettes-poses-clips-et-codec.md)
### 3.15 à 3.18 Programme, transitions, budget, partage
[013-programme-transitions-budget-et-partage.md](013-programme-transitions-budget-et-partage.md)
### 3.19 à 3.26 Solveurs, sol, racine, rig, reciblage, physique, attaches
[014-solveurs-sol-reciblage-et-physique.md](014-solveurs-sol-reciblage-et-physique.md)
### 3.27 à 3.29 Visages, recherche de mouvement, contrôleurs appris
[015-visages-recherche-de-mouvement-et-controleurs-appris.md](015-visages-recherche-de-mouvement-et-controleurs-appris.md)
### 3.30 à 3.35 Peau sur la carte, morphs, foule
[016-peau-sur-gpu-et-foules.md](016-peau-sur-gpu-et-foules.md)
### 3.36 à 3.46 Séquence et clip, enregistrement, outils, chargement, sorties
[017-sequence-clip-enregistrement-et-outils.md](017-sequence-clip-enregistrement-et-outils.md)
## 4. API publique
[018-api-publique.md](018-api-publique.md)
## 5. Modèle d'exécution
[011-architecture-modules-et-place-dans-le-pas.md](011-architecture-modules-et-place-dans-le-pas.md) (§3.6 et §3.7.6) ; dans l'image : [016-peau-sur-gpu-et-foules.md](016-peau-sur-gpu-et-foules.md) (§3.35.2)
## 6. Mémoire
[011-architecture-modules-et-place-dans-le-pas.md](011-architecture-modules-et-place-dans-le-pas.md) (§3.7.2)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun objet à rappels, aucun ramasse-miettes : un personnage est une entité et une ligne de lot ; les os ne sont pas des entités ; aucune donnée de jeu en `Rc` ni `Arc` ; les événements sont des messages, pas des objets | revue ; `events_never_mutate_during_step` |
| D2 | oui | Tout en lots sur les workers : un nœud par famille, plusieurs lots par tâche, aucune tâche ni complétion par personnage ; le déplacement de racine et le débogage ne quittent pas les lots | `no_task_per_character` ; C-4 du socle sur `bench/animation-foule` |
| D3 | oui | La simulation publie des échantillons de pose ; la carte les prend dans l'image suivante ; aucune lecture de la carte dans l'image (DEC-173) ; la recherche de mouvement sert au pas suivant | `bench/frame-pipeline` avec animation ; revue des accès |
| D4 | oui | Registres dans l'arène du worker, magasins à capacité réservée, cases de transition en réserve ; zéro allocation dans tous les systèmes et passes | **C-2** : `anim_*_allocates_nothing` |
| D5 | oui | Composants réfléchis par les macros d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; formats cuits lus sans réflexion | revue |
| D6 | oui | Un seul chemin de peau, une variante par classe d'influences, pipelines compilés au chargement ; aucune permutation par option | **C-3** |
| D7 | oui | Pose et peau calculées sur la carte pour tous ; foule sur la carte ; nombre de lancements constant | `prep-anim-gpu-arbre` (lancements de 1 à 100 000 personnages) |
| D8 | oui | Passes contribuées au graphe de rendu, barrières posées par lui, file asynchrone si présente | revue ; `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` |
| D9 | oui | Programmes en données compilées ou en Rust ; aucun interprète, aucune machine virtuelle de rig | revue ; `program_has_no_recursion` |
| D10 | oui | Assets rechargeables à chaud par `swap` (clip, programme, visage) entre deux pas ; cuisson adressée par contenu | essais de `swap` (§3.44) |
| D11 | oui | Les panneaux n'appellent que des commandes ; le jeu tourne dans le processus enfant du mode Play | parité des panneaux (PIL-11) |
| D12 | oui | Classe A dans la photo et répliquée, classe B locale ; racine en `WorldPosition`, pose relative à la racine en `f32` ; effets dédoublonnés au retour en arrière | `class_a_identical_across_architectures` ; essai de retour en arrière |
| D13 | oui | Formats cuits lus sans désérialisation ; archive transcodée dans `prepare`, hors des pas ; aucun chargement dans un pas | revue ; sonde de C-2 |
| D14 | oui | Six petites crates, aucune générique publique entre elles ; le cuiseur hors du jeu | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Pas fixes, cadences entières, interpolation à τ ; budgets qui font descendre les niveaux sans ralentir le pas | C-6 sur `bench/animation-foule` |
| D16 | oui | Personnage immobile : aucune pose, aucun envoi, aucune peau ; visage au repos : une comparaison ; passes éteintes sans travail ; trace éteinte : un drapeau | **C-5** ; `still_character_costs_nothing_on_gpu`, `face_at_rest_costs_one_compare` |

Défauts locaux relevés par la spec : les trente-six lignes `ANI-F1` à `ANI-F36`, chacune avec sa réponse et
sa vérification, sont en [010-exigences-reponses-et-existant.md](010-exigences-reponses-et-existant.md)
(§2.10).

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (§3.7.1).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-ANI-1` codec à nous, erreur en distance de sommet, ACL en étalon | MUST | oui | §3.10, §3.11 | mesurable (`prep-anim-codec`) |
| `T-ANI-2` lots SoA et SIMD, graphe compilé, inertialisation par défaut, zéro allocation | MUST | oui | §3.5, §3.9, §3.15, §3.16 | mesurable |
| `T-ANI-3` un format du héros à la foule | MUST | oui | §3.7, §3.33 | mesurable |
| `T-ANI-4` recherche de mouvement en module, 5 à 20 Hz, sans phases | SHOULD | oui | §3.28 | mesurable |
| `T-ANI-5` modèles appris en modules éteints, après P8 | NICE | interface oui ; modèles plus tard (P8) | §3.29 | conçu |
| `T-ANI-6` solveurs à nous, verrouillage d'orteil par contacts cuits, classe B | MUST | oui | §3.19 à §3.21 | mesurable |
| `T-ANI-7` poupée active par moteurs, boîtes de combat déterministes, requêtes de sol en lots | SHOULD | oui (part de l'animation) | §3.4, §3.21, §3.25 | mesurable avec `027` |
| `T-ANI-8` visage creux, correspondance d'import, visèmes cuits | SHOULD | oui | §3.27 | mesurable |
| `T-ANI-9` voix vers visage appris, éteint | NICE | plus tard (P8) | §3.27 | — |
| `T-ANI-10` peau linéaire, quaternions duaux par région, os correctifs ; déformeur appris éteint | MUST | oui (déformeur : plus tard, P8) | §3.30 | mesurable |
| `T-ANI-11` un seul chemin de peau en calcul, tampons par plages, pose inchangée gratuite, chemin CPU écrit | MUST | oui | §3.31, §3.35 | mesurable |
| `T-ANI-12` foule sur la carte, quatre niveaux alignés sur l'IA, phase par graine, textures en repli | MUST | oui | §3.7, §3.33 à §3.35 | mesurable |
| `T-ANI-13` reciblage au cook | SHOULD | oui pour la foule et les PNJ ; à l'exécution pour les héros (DEC-335) | §3.24 | mesurable |
| `T-ANI-14` classes A et B, identité entre architectures | MUST | oui | §3.4, §3.7.4 | mesurable en CI |
| `T-ANI-15` budget de famille lu par la boucle, dégradation par niveaux, version GPU déclarée | MUST | oui | §3.17 | mesurable |
| `T-ANI-16` outils de débogage dès le design | SHOULD | oui | §3.38, §3.42 | mesurable |
| `T-RND-12` animation et peau en calcul sur GPU | MUST (brief) | oui pour la pose affichée, la foule et la peau ; la pose des héros reste sur le CPU (écart §13.1) | §3.31, §3.33 | mesurable |
| `T-EFX-17` décalques sur personnages : rendu-cible en espace UV, positions avant peau, plafond de mémoire par personnage | MUST | oui (DEC-349) | §3.35.7 | mesurable (`prep-decalques`, partie « personnages ») |
| `T-RND-43` vecteurs de mouvement | MUST | oui : matrices et positions précédentes gardées par échange | §3.31 | mesurable |
| `T-CPU-1`, `T-CPU-2`, `T-CPU-3` SoA, SIMD, arènes | MUST | oui | §3.9 | mesurable (NEON) |
| `T-FILM-2`, `T-FILM-3` image par image, temps en entiers | MUST | oui | §3.14, §3.46 | mesurable |
| `T-IA-1` niveaux de l'IA | MUST (chantier des PNJ) | oui (alignement) | §3.7 | avec le chantier des PNJ |
| `T-NON-16`, `T-NON-17`, `T-NON-18` | — | respectées | §3.27 à §3.29, §10 | revue |

Aucune technique MUST du chantier n'est en écart du fait de ce design, hors des deux lignes de §13.1, chacune
tranchée par une décision du mainteneur.

### État de l'art

Recherches du 2026-11-18 (études 002 à 005) et du 2026-12-18 (études 006 à 008), reprises et vérifiées le
2026-12-18 pour ce design (DEC-313).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| ACL 2.2 : rotation sans sa plus grande composante, erreur avec l'arithmétique de l'exécution, 25,74 pour 1 sur 6 558 clips de jeu | blog de l'auteur, https://nfrechette.github.io/2026/12/12/acl_v2.2.0/ (2026-12-12) ; version publiée le 2026-12-10 | mémoire des clips, justesse | **oui** (idées, en code à nous) ; étalon | `prep-anim-codec` |
| « trois plus petits » pour un quaternion | G. Fiedler, « Snapshot Compression », gafferongames.com (2015) | octets | **oui** | idem |
| CurveCodec 2 : prédiction de chaque courbe par son passé, 0,37 fois les octets d'ACL | préimpression (étude 006 §14.3), non reproduite | disque, téléchargement | **en partie** : la prédiction, sans réseau | `prep-anim-codec-disque` |
| lots de personnages qui partagent un squelette (4,3 fois ozz à 16 384 instances) | marrow, README (2026), mesures de l'auteur, Ryzen 7 7700X | CPU par personnage | **oui** (forme) ; comparateur | `prep-anim-eval-lots` |
| vectorisation du mélange : « pose blend ~2× » | présentation « ISPC: The Next Chapter », GIC 2026 (chiffres attribués à Epic) | CPU, et Apple au même niveau | **oui** par `t3dd_math` | idem |
| inertialisation à polynôme de degré 5 et ses deux gardes | D. Bollo, GDC 2018 ; guide AnimForge (2026-11-10) | une pose par transition | **oui** (défaut) | `prep-anim-melange` |
| « dead blending » à demi-vie par axe et vitesse plafonnée | D. Holden, theorangeduck.com (2023-02-25, 2023-08-13) ; Unity, `AnimationDeadBlendingPlayable` (2026-10-25) | transitions entre poses très différentes | **oui** (option, défaut par banc) | `prep-anim-melange` |
| recherche de mouvement exacte à boîtes à deux niveaux, 20 fois la force brute ; 6 µs par personnage en lots | Clavet, Bergamin, Holden, « High Performance Ragdoll Motion Matching », GDC 2020 (diapositives publiques d'Ubisoft) | CPU par héros | **oui** | `prep-mm-recherche` |
| recherche sur la carte, départage par indice, phases étalées ; 250 personnages en 0,18 à 0,36 ms | Traverse, « Motion matching on the GPU » (2026-09-25) | PNJ proches | **oui** (version GPU déclarée, niveau 1) | `prep-mm-recherche` |
| apprentissage de la recherche : 213,53 µs et 12,40 Mo en réseaux pleins | Kleanthous et Martini, MIG 2023 | contrôleurs appris par lots | **oui** (interface) ; mélange d'experts **non** (brevet) | `prep-anim-appris-lot` |
| hiérarchie sur la carte : un fil par os feuille, 137 envois → 8, trois fois plus rapide | Remedy, GDC 2024, compte rendu tiers (2026-04-23) | GPU de la foule | **oui** | `prep-anim-gpu-arbre` |
| préfixes parallèles par blocs de 64 os, meilleurs au-delà de 30 niveaux | arXiv 2505.06703, https://arxiv.org/html/2505.06703, §4 « Experiment », figure 4 et sa conclusion (« when the number of bone levels > 30 ») (2025-05-10) | squelettes profonds | **oui** (au-delà du seuil) | idem |
| foule en 7 envois quel que soit le nombre | Traverse, « Ray tracing animated crowds » (2023-12-24) | GPU | **oui** (cible) | idem |
| formes de visage factorisées et quantifiées | Fedotov, Budge, Kavan, QMF-Blend, SIGGRAPH Asia 2025, https://dl.acm.org/doi/10.1145/3757377.3763961 (page lisible de l'ACM, 2025-12-14) | mémoire et temps des visages | **oui** (au cuiseur, à nous) | `prep-face-qmf` |
| reciblage sous contraintes de contact, 70 % de pénétration du sol en moins | Cheynel et coll., ReConForM, CGF 44(2) e70028 (2025-05-01) | pieds au sol de la foule reciblée | **oui** (au cuiseur) | `prep-anim-reciblage-contacts` |
| verrouillage d'orteil, contacts à 0,1–0,5 m/s et 0,1 m | D. Holden, « Foot Locking IK » (2026-07-30) | glissement | **oui** | `prep-ik-sol` |
| seuils perçus de glissement (21 mm ; tout glissement sur sol quadrillé) | Pražák, Hoyet, O'Sullivan, SCA 2011 | précision des pieds | **oui** (plancher) | `prep-ik-sol` |
| sondes de sol planifiées, résultats de l'image précédente | Guerrilla, GDC 2017 | aucun verrou | **oui** | `prep-ik-sol` |
| noyau du solveur séparé du « mieux paraître », mode déterministe | Godot 4.6, billet de l'auteur (2025-12-16) | solveurs modulaires | **oui** | `prep-ik-solveurs` |
| cinématique inverse différentiable : 43,55 ms | Voß et Kopp, IVA 2025 | — | **non** au pas ; au cuiseur seulement | — |
| événements par détection de front entre deux échantillons | ozz-animation, documentation ; Bevy 0.15 (2024-11-29), issue n° 21122 (2025-09-18) | zéro événement perdu | **oui** (en ticks) | `prep-anim-evenements` |
| peau par quaternions duaux : 7 instructions de plus | Kavan et coll., I3D 2007 | volume des épaules | **oui** (par région) | `prep-skin-qualite` |

### Notions tirées de Trillion3D

Règle : `docs/regles/11-trillion3d.md` ; notions, pas plafond. Source : l'étude du séquenceur de
Trillion3D (`367-sequenceur-et-navigation/002-…`, §9.5, journal S24) et DEC-134.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| mélangeur 1D et 2D, mouvement de racine, événements de clip | **retenu et dépassé** : champs de mélange, déplacement de racine en classe A, événements sans perte | essais de §3.18.5 |
| allocations par image dans l'animation (S24, corrigé le 2026-11-12) | **retenu** : zéro allocation prouvé par système | C-2 |
| séquenceur en secondes flottantes | **dépassé** : ticks entiers partout | `request_expires_in_ticks`, `prep-anim-evenements` |
| réglages et réflexes de la poupée (DEC-134) | **retenu** par la bibliothèque `Trillion3D-Physics` (DEC-362) ; ici, la table de choix des actes et des profils au moment du chantier | `prep-poupee-trillion3d` |

### Export web

| Fonction du système | Chemin 1 : par Trillion3D | Chemin 2 : notre moteur avec WebGPU | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| clips, lecture, mélanges 1D et 2D, racine, événements | réduite | gardée | chemin 1 : clips convertis au format de la cible, programme réduit à ses mélanges et à ses états ; ce qui ne passe pas est listé |
| lots SIMD | réduite | gardée (SIMD128 de WebAssembly) | chemin 2 : largeur 4 ; fils selon l'isolation de la page |
| solveurs, poupée active | réduite | gardée | chemin 1 : ce que la cible sait faire, avertissement pour le reste |
| visages, recherche, inférence | perdue (chemin 1) | gardée, sauf matrices coopératives | avertissement nommé |
| peau et foule sur la carte | réduite | gardée (calcul WebGPU) ; repli par textures cuites | chemin 1 : peau de la cible |
| classe A identique | perdue (chemin 1) | gardée | — |

## 9. Surface de commande
[019-commandes-reglages-tests-et-bancs.md](019-commandes-reglages-tests-et-bancs.md) : lecture (§9.1), actions sur un personnage (§9.2), édition, cuisson, reciblage, enregistrement (§9.3), événements du domaine. Le brief demande au minimum : lister les squelettes et les clips (`anim.skeleton.list`, `anim.clip.list`), jouer un clip (`anim.play`), lire l'état d'une machine (`anim.state.get`), forcer une transition (`anim.state.force`), lire la pose d'un os (`anim.character.pose`) ; événements fin de clip (`anim.clip.finished`) et événement d'animation (`anim.event`).
### Réglages
[019-commandes-reglages-tests-et-bancs.md](019-commandes-reglages-tests-et-bancs.md) : table complète, constantes gardées en dur et leur raison. Le brief demande la fréquence des personnages lointains (`anim.levels.cadence_steps.*`) et le nombre d'influences par sommet (8, constante de format, DEC-335).
### Dans l'éditeur

Décision : DEC-063. Détail des gestes : §3.42 ([017-sequence-clip-enregistrement-et-outils.md](017-sequence-clip-enregistrement-et-outils.md)).

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| squelette, niveaux d'os, os de combat | panneau | `t3dd_editor` | `animation-outils-et-editeur` | `anim.skeleton.get`, `anim.skeleton.set_combat_bone` |
| clip : bloc source, couches, événements, marques, contacts | panneau (dans l'outil de séquence) | `t3dd_editor` | `animation-sequence-et-enregistrement` | `anim.clip.event.add`, `anim.edit.key_bone`, `anim.edit.flatten` |
| codec d'un clip | lignes d'inspecteur | `t3dd_editor` | `animation-outils-et-editeur` | `anim.clip.error_report`, `anim.clip.recook` |
| programme : table d'états en graphe, champs, couches | panneau | `t3dd_editor` | `animation-outils-et-editeur` | `anim.program.get`, `anim.program.compile`, `anim.preview.set_param` |
| personnage en jeu : trace | panneau | `t3dd_editor` | `animation-outils-et-editeur` | `anim.character.trace`, `anim.state.force`, `anim.action.play`, `anim.level.force` |
| reciblage : appariement coloré par confiance | panneau | `t3dd_editor` | `animation-outils-et-editeur` | `anim.retarget.pair`, `anim.retarget.preview`, `anim.retarget.cook` |
| manipulateur d'os, cibles d'objectifs | outil de la vue 3D | `t3dd_editor` | `animation-outils-et-editeur` | `anim.edit.key_bone`, `anim.goal.set` |
| niveaux, bornes, contacts, sondes, trajectoires | vue de diagnostic | `t3dd_animation` (données) ; rendu (modes) | `animation-outils-et-editeur` | `anim.stats`, modes du rendu |
| décalques d'un personnage : rendu-cible UV, mémoire | lignes d'inspecteur | `t3dd_editor` | `animation-decalques` | `anim.decal.stats`, `anim.decal.clear` |
| visage, recherche, foule, budget | panneaux | `t3dd_editor` | `animation-outils-et-editeur` | `anim.face.stats`, `anim.match.explain`, `anim.crowd.stats`, `anim.stats` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances
[020-dependances-ecarts-questions-et-lots.md](020-dependances-ecarts-questions-et-lots.md) : aucune dépendance tierce nouvelle dans le jeu livré ; aucune crate-frontière demandée.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Lier ACL** (C++) comme codec | le meilleur codec publié | DEC-179 : codec à nous, ACL en étalon ; une crate-frontière C++ pour un besoin que Rust sûr couvre ; pas de décodeur GPU d'ACL |
| **`ozz-animation-rs`** comme socle | lots SoA, échantillonnage, solveurs simples | MPL-2.0, refusé (DEC-061, T-NON-18) ; compilateur de nuit |
| **Un personnage par tâche**, comme Unreal | simple, isolation | coût d'ordonnancement par personnage, aucun SIMD entre personnages (ANI-F1) |
| **Pose en `f64`** | même précision que le placement | 2,4 fois la mémoire par os, aucune précision utile à la pose relative à la racine (spec §12) |
| **Graphe de nœuds évalué par récursion** | lisible, familier | appels par nœud et par personnage, pile non bornée (ANI-F10, CL-8) |
| **Machine virtuelle pour le rig procédural** | souplesse pour les artistes | verrou, copies, coût imprévisible (spec §18.3) ; une suite cuite suffit (DEC-339) |
| **Courbes par nom fusionnées à chaque mélange** | aucune cuisson | coût par courbe et par mélange (ANI-F10, ANI-F20) |
| **Identifiant de courbe seul (32 bits) dans le mélange** | pas de case par squelette | le mélange chercherait encore l'identifiant ; la case dense supprime la recherche (DEC-339) |
| **Événements à rappels** | faciles à poser | réentrance, tir manqué, hors parallèle (ANI-F13) |
| **Réduction de fréquence par temps accumulé** | aucun pas fixe à tenir | grands pas, transitions manquées, rafales d'événements (ANI-F9) |
| **Tout évaluer à 120 Hz** | aucune interpolation | 2 à 4 fois plus de travail pour les secondaires (DEC-339) |
| **Pose de tous les personnages sur la carte** | le GPU est large | solveurs, physique, jeu et classe A ont besoin de la pose CPU, et la carte ne rend rien dans l'image (DEC-173) |
| **Matrices de peau calculées sur le CPU et envoyées** | la carte n'a rien à calculer | envoi de 48 octets par os à chaque image, matrices précédentes recalculées (ANI-F5) ; la pose locale de 40 octets, envoyée seulement au changement, suffit |
| **Peau dans le shader de chaque passe** | aucun tampon de sommets déformés | coût multiplié par le nombre de passes et de lumières (ANI-F36) |
| **Influences illimitées** | aucune perte | permutations ou chemin à part (CL-13) ; 8 et l'écart mesuré à la cuisson suffisent (DEC-335) |
| **Textures d'animation pour toute la foule** | le chemin le plus simple | ni mélange ni couche, mémoire en clips × échantillons × os ; gardées en repli seulement (DEC-180) |
| **Bornes calculées sur la carte** | serrées | une image trop tard pour l'élimination (DEC-173) ; bornes cuites par clip (DEC-335) |
| **Requête de sol pendant l'évaluation** | aucun retard | verrou, coût non plafonné (ANI-F30) ; DEC-339 |
| **Reciblage sur la pose évaluée d'un autre personnage** | aucun clip source à garder | ordre d'évaluation imposé, double évaluation (ANI-F18) |
| **Arbre kd approché pour la recherche** | rapide sur de grosses bases | la qualité change selon la base (CL-23) ; la recherche exacte à boîtes est rapide et sûre |
| **Recherche sur variété de phases** | qualité publiée | brevets EA US 12,403,400 B2 et US 11,562,523 B1 (DEC-180) |
| **Mélange d'experts épars** pour les contrôleurs appris | 25,37 µs publiés | demande de brevet Tencent US 2026/0260388 A1 ; décodeur unique par lots |
| **Lèvres par réseau** | qualité | brevets Samsung ; visèmes cuits (DEC-180) |
| **Inertialisation par ressort critique** | aucun minuteur | ne finit jamais à un instant connu ; le polynôme rend sa case à l'heure |
| **Un module `anim` unique avec options** | une seule crate | compile tout à chaque retouche (C-1) et lie le code de modules non pris (DEC-101) |

## 12. Plan de tests et de mesures
[019-commandes-reglages-tests-et-bancs.md](019-commandes-reglages-tests-et-bancs.md) (§12.1 à §12.7)
## 13. Écarts, risques, questions ouvertes
[020-dependances-ecarts-questions-et-lots.md](020-dependances-ecarts-questions-et-lots.md) (§13.1 à §13.8)
### Questions pour le mainteneur
[020-dependances-ecarts-questions-et-lots.md](020-dependances-ecarts-questions-et-lots.md) (§13.4)
### Ce qui n'a pas pu être vérifié
[020-dependances-ecarts-questions-et-lots.md](020-dependances-ecarts-questions-et-lots.md) (§13.5)
## 14. Découpage en lots
[020-dependances-ecarts-questions-et-lots.md](020-dependances-ecarts-questions-et-lots.md) (§14.1 à §14.5)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet ; aucun point grave.
