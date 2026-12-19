# Spec — Tissu et vêtements : solveur par sommets sur la carte, contact sans interpénétration, couches, niveaux sans saut, foule cuite en os, duvet

| | |
|---|---|
| **Chantier** | P6 (sujet neuf, vu à la relecture de la spec 371 ; DEC-159 rangeait le tissu au chantier des personnages, il est pris ici avec les autres specs restantes, DEC-323) |
| **Date** | 2026-12-19 |
| **Specs d'entrée** | `001-etude-unreal-tissu-et-vetements.md` (ce dossier, en entier) ; `002-etude-recherche-tissu-et-vetements.md` (ce dossier, en entier) ; brief `docs/specs/P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/004-chantier-personnages.md` (tissu, T-RND-25) ; étude physique `docs/specs/P5-physique/027-physique/004-…` §2.12 |
| **Crates concernées** | `t3dd_cloth` (neuve : asset, instance, passes de la carte, repli processeur) ; `t3dd_cloth_cook` (neuve : cuiseur, dans le programme de cuisson de `018`, DEC-332) ; `t3dd_material_fuzz` (neuve : classe de matière du duvet) ; lignes partagées au §14.3 de la partie 009 |
| **Specs dont celle-ci dépend** | validés : `docs/specs/P5-physique/027-physique/` (§3.16 champs et cache, §3.17 contrat du module `cloth`, §3.6.1 table des modules) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` (§3.10 codec, §3.30 décomposition au cuiseur, §3.31 sommets déformés, §3.33 et §3.34 foule) ; `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (§3.39 import, §3.51 recettes) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` (§3.20 classes déclarées) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/` (fenêtre météo, vent) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (groupe `characters`, enveloppe de mémoire) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/006-sequenceur-et-film-sommaire-et-validation.md` (pistes, régimes du film) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/371-cheveux-et-poils/003-cheveux-et-poils-sommaire-et-validation.md` (même contrat d'effets, même codec de cache) ; non validé : `373-pnj-navigation-et-foules` (niveaux d'IA des figurants) |

Sources de cette spec, lues le 2026-12-19 : l'étude d'Unreal `001` et l'étude de recherche `002` en
entier ; les décisions DEC-069, DEC-071, DEC-101, DEC-136, DEC-142, DEC-148, DEC-159, DEC-162, DEC-166,
DEC-173, DEC-174, DEC-180, DEC-264, DEC-313, DEC-322, DEC-323, DEC-332, DEC-334, DEC-348, DEC-363 ; les
règles `02`, `03`, `07`, `09`, `10` ; les specs ci-dessus, aux sections citées. Rien ne vient du source
de l'app de référence : ses constats sont ceux de l'étude `001`. « Unreal » nomme l'app de référence,
le concurrent à battre, jamais un modèle (DEC-323).

## Parties du document

| Partie | Contenu |
|---|---|
| [004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-18, questions Q-1 à Q-10, décisions reprises, existant réutilisé, qui possède quoi, face à Unreal choix par choix, brevets, défauts locaux TIS-F1 à TIS-F16 |
| [005-architecture-asset-cuisson-et-attache.md](005-architecture-asset-cuisson-et-attache.md) | 3.1 à 3.9 : vue d'ensemble, modules, l'asset de vêtement, la matière du tissu, les masques peints, la cuisson, la liaison du rendu, l'attache, la table des chemins |
| [006-solveur-contact-couches-et-vent.md](006-solveur-contact-couches-et-vent.md) | 3.10 à 3.19 : ce qui se simule, le pas fixe, le solveur par sommets, les énergies, le corps, le contact sans interpénétration, le contact contre soi, les couches et la tenue, le vent et les champs, l'inertie et la téléportation |
| [007-niveaux-foule-cache-film-et-rendu.md](007-niveaux-foule-cache-film-et-rendu.md) | 3.20 à 3.29 : états, niveaux de simulation, budget, sommeil, foule cuite en os, patrons et drapé, tailles, cache et film, écriture des sommets, duvet, rayons |
| [008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Surface de commande, événements, réglages, valeurs par niveau |
| [009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) | 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes aux autres designs, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que cette spec fait.** Elle habille des personnages animés et fait bouger le tissu du décor (drapeau,
rideau, voile, bâche), pour un jeu, un film, une visite ou une simulation. Elle fixe :

1. **un seul asset de vêtement** (sorte `garment`) : maillage de rendu, maillage de simulation par
   niveau, masques peints, matière du tissu, rang de couche, liaison du rendu ; cuit depuis un maillage
   importé ou depuis des **patrons** cousus et drapés à la cuisson ;
2. **un solveur par sommets sur la carte** (descente par bloc de sommet, « VBD ») : raideurs en unités
   physiques, pas fixe, aucune dépendance à la cadence ; **un lancement par étape pour tous les
   vêtements de la scène**, avec une coloration commune à tous les rangs ; un départ multirésolution ;
   flambage, pression d'un vêtement fermé et attaches entre pièces d'une tenue ;
3. **un contact sans interpénétration** (décalage géométrique, « OGC ») contre le corps, contre les
   couches voisines et contre soi, aux niveaux hauts ; capsules analytiques partout ;
4. **des couches ordonnées** : une tenue de plusieurs vêtements se simule ensemble, chaque couche
   s'appuie sur celle du dessous ;
5. **trois états sans saut** (simulé, mélangé, peau seule), des niveaux de maillage de simulation
   cuits, un budget dur et un sommeil : rien ne coûte quand rien ne bouge (D16) ;
6. **une voie de foule** : le mouvement du tissu des figurants est cuit en os par la décomposition de
   `019` ; leur coût est celui d'une peau ;
7. **un cache de tissu** joué par une piste de `367`, et un tissu vivant rejouable en film ;
8. **le duvet du tissu** (velours, laine, coton brossé) : une classe de matière déclarée à `015` ;
9. **des tailles continues** : un vêtement suit la morphologie du corps par des formes cuites ;
10. **tout réglable, tout pilotable** : réglages `cloth.*`, commandes `cloth.*`.

**Ce qu'elle ne fait pas.**

| Sujet | Où |
|---|---|
| Contrat des effets sur la carte : liste des collisionneurs d'effets, aucun retour vers le jeu, deux versions, repli visible | `027` §3.17 ; cette spec le respecte et ne le redéfinit pas |
| Corps mous **de jeu** (un drapeau qui pousse un objet, une corde de jeu) | `027` §3.17 : module des corps mous de la bibliothèque, commandes `physics.soft.*` |
| Champs de force, cache des corps rigides | `027` §3.16 ; cette spec lit les champs |
| Déformer le corps par la peau, matrices d'os, sommets déformés | `019` §3.31 ; cette spec lit et écrit dans la même table |
| Décomposition d'un cache en os rigides | `019` §3.30 (outil du cuiseur) ; cette spec lui donne le cache |
| Déformeur appris générique | `019` (T-ANI-10, module éteint, après P8) ; question au mainteneur (§13.5, A) |
| Lire les fichiers glTF, FBX, USD, Alembic | `018` §3.39 ; cette spec écrit le **cuiseur** du vêtement |
| Cache de géométrie importé (cuisson et lecture) | `019`, demande R-CHV-10 de `371` ; cette spec s'y appuie |
| Vent et météo | `024` (DEC-334) ; cette spec lit la fenêtre météo |
| Matière de base, lumières, ombres | `015`, `024` ; cette spec déclare seulement la classe du duvet |
| Les cinq niveaux, l'enveloppe de mémoire | `369` ; cette spec donne ses valeurs par niveau |
| Pistes, film, régimes d'état | `367` ; cette spec déclare sa piste et son régime |
| Cheveux et poils | `371` ; une demande croisée au §13.3 |
| Choix des figurants, niveaux d'IA | `373`, `019` §3.33 ; cette spec suit leur niveau |
| Végétation fine | `030` |

**En quoi ce système fait mieux que l'app de référence.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Tout le tissu de la scène sur la carte, en un lancement par étape ; Unreal simule sur le processeur, un solveur et une attente par personnage | `TIS-F2`, `TIS-F3` | `bench/tissu-solveur` : ms pour 1, 10 et 50 personnages habillés, face à Unreal, même machine ; cible au plus la moitié du temps (DEC-069) |
| Même drapé à toute cadence : pas fixe, raideurs en unités ; Unreal lie les itérations à la durée de l'image | `TIS-F4` | essai `drape_is_independent_of_frame_rate` ; `bench/tissu-solveur` à 30, 60 et 144 images par seconde |
| Aucun croisement visible entre couches, ni du corps : contact sans interpénétration aux niveaux hauts ; Unreal compte sur un numéro de couche par face | `TIS-F7`, CL-9 | `bench/tissu-couches` : intersections après 10 s de danse, trois vêtements |
| Coût nul au repos et hors de la vue ; Unreal ne dort pas | `TIS-F5` | essai `idle_cloth_costs_nothing` ; C-5 |
| Passage de niveau sans saut ; Unreal saute de pose | `TIS-F9` | `bench/tissu-niveaux` : FLIP entre images voisines pendant un travelling |
| Liaison du rendu à 12 octets par sommet (28 à trois triangles, niveaux hauts) ; Unreal environ 60 | `TIS-F10` | `bench/tissu-memoire` : octets par sommet de rendu ; `bench/tissu-niveaux` : FLIP de la liaison |
| Une foule habillée au coût d'une peau ; Unreal n'a pas de voie | `TIS-F15` | `bench/tissu-foule` : ms et mémoire pour 1 000 et 10 000 figurants |
| Un seul asset, un seul outil de peinture, un seul jeu de défauts ; Unreal en a trois | `TIS-F1`, `TIS-F6`, `TIS-F14` | revue ; `level_values_match_the_spec_table` |
| Vent lu dans un champ 3D, par sommet ; Unreal : un vecteur par composant | `TIS-F8` | `bench/tissu-vent` : réponse à une rafale qui passe |
| Tailles continues ; Unreal : tailles figées | `TIS-F16` | `bench/tissu-tailles` : écart au drapé de référence entre deux tailles |

C-11 (une image plus belle) : `bench/tissu-face-a-unreal` publie FLIP face au rendu de référence hors
temps réel de `367` (même vêtement drapé par le solveur au niveau sans plafond), au même temps d'image.

## 2. Exigences reprises des specs

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) : EX-1 à EX-18,
Q-1 à Q-10, décisions, existant, propriété, face à Unreal, brevets, TIS-F1 à TIS-F16.

### 2.6 Ce qui existe déjà et que cette spec réutilise

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.6)

### 2.7 Qui possède quoi

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.7)

## 3. Architecture

### 3.1 à 3.9 Vue d'ensemble, modules, asset, matière, masques, cuisson, liaison, attache, chemins

[005-architecture-asset-cuisson-et-attache.md](005-architecture-asset-cuisson-et-attache.md)

### 3.10 à 3.19 Solveur, contact, couches, vent

[006-solveur-contact-couches-et-vent.md](006-solveur-contact-couches-et-vent.md)

### 3.20 à 3.29 Niveaux, foule, patrons, tailles, cache, film, rendu, duvet

[007-niveaux-foule-cache-film-et-rendu.md](007-niveaux-foule-cache-film-et-rendu.md)

## 4. API publique

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) (§4)

## 5. Modèle d'exécution

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) (§5)

## 6. Mémoire

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) (§6)

## 7. Défauts évités

| # | S'applique ? | Réponse de la spec | Vérification |
|---|:---:|---|---|
| D1 | oui | Un vêtement porté est un composant de l'ECS (`ClothInstance`) qui tient des handles vers l'asset et ses plages de carte ; une tenue est une liste de handles ; aucun `Rc` ni `Arc` ; aucun « composant chef » qui pointe un autre composant | revue ; `cloth_instance_is_plain_data` |
| D2 | oui | Cibles, prédiction, contact, solveur et écriture des sommets tournent sur la carte ; le processeur écrit seulement les changements d'instance, en tâche parallèle ; le repli processeur découpe par couleur, en tâches | `cloth_systems_run_in_parallel` |
| D3 | oui | La simulation de l'image N lit les sommets de peau de `019` à l'image N, sur la carte ; aucune lecture vers le processeur ; aucun retour vers le jeu (`027` §3.17) | `cloth_never_reads_back` ; `effects_never_write_game_physics` (`027`) |
| D4 | oui | Tampons de la carte réservés au gel par bornes réglables (`cloth.sim.vertices_max`, `cloth.contact.pairs_max`) ; aucune allocation par image côté processeur | **C-2** : `cloth_frame_allocates_nothing` |
| D5 | oui | Réglages déclarés par la dérivation `Settings` de `163` ; aucun texte analysé en jeu | revue |
| D6 | oui | Une variante par famille de carte et par chemin (§3.9) ; toutes compilées au chargement par `013` ; un changement de niveau ou d'état ne compile rien | **C-3** : `cloth_level_switch_compiles_nothing` |
| D7 | oui | Aucun appel par vêtement : un lancement indirect par étape et par couleur pour tous les vêtements ; aucun facteur de rang (coloration commune, §3.10.1) | `cloth_dispatch_count_is_constant`, `shared_colouring_has_no_rank_factor` |
| D8 | oui | Toutes les passes se déclarent au graphe de `012` ; l'écriture dans la table des sommets déformés est un second écrivain déclaré | revue ; validation du graphe |
| D9 | oui | Aucun script ni graphe exécuté : la construction est une recette de `018` à étapes fixes, les masques sont des données peintes | revue |
| D10 | oui | Recuisson incrémentale par contenu (`018`) ; une touche de peinture recuit seulement la liaison et les masques touchés ; un réglage de solveur se change à chaud | `cloth_paint_recooks_only_masks` |
| D11 | oui | La cuisson et le drapé tournent dans le programme de cuisson de `018` ; un échec ne touche pas l'éditeur | essai de `018` |
| D12 | oui | Classe B, cosmétique (`019`) : rien n'est répliqué ; graine du vent par entité ; positions en `f32` relatives à la caméra ou à la région | `cloth_sim_is_seeded_per_entity` |
| D13 | oui | Données cuites lisibles sans désérialisation, par niveau, par le flux de `017` ; aucune lecture dans une image | `cloth_pages_are_zero_copy` |
| D14 | oui | Trois petites crates, aucune générique publique | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Pas fixe, au plus `cloth.sim.max_steps_per_frame` pas par image ; budget de sommets réglé par `369` ; aucune pointe à l'apparition (état de départ cuit, §3.12) | `bench/tissu-apparition` : temps d'image à l'apparition de 20 personnages habillés |
| D16 | oui | Vêtement au repos ou hors de la vue : endormi, aucune étape, aucune écriture ; tissu non choisi : aucun système | **C-5** : `idle_cloth_costs_nothing`, `cloth_off_costs_nothing` |

Défauts locaux relevés par l'étude : `TIS-F1` à `TIS-F16`, chacun avec sa réponse et sa vérification,
en [004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.10).

## 8. Techniques appliquées

Le chemin de chaque plateforme vient de la table des chemins (§3.9, partie 005).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-PHY-9` effets sur GPU sans retour, deux versions, repli visible | MUST | oui | §3.10 à §3.19 ; repli processeur §3.9 | conçu sans être mesuré ; `bench/tissu-solveur` |
| `T-PHY-10` une seule porte pour les requêtes ; le tissu en est un lecteur | MUST | oui | liste des collisionneurs d'effets de `027` §3.17 (§3.14) | voir `027` |
| `T-MON-13` un seul champ de vent pour végétation, tissu, particules et son | MUST | oui | fenêtre météo de `024` (§3.18) | voir `024` |
| `T-RND-25` tissu : duvet par sheen LTC à multi-diffusion compensée, tables refaites par nous | SHOULD | oui | classe `fuzz` (§3.28) | conçu sans être mesuré ; `bench/tissu-duvet` |
| `T-RND-21` contrat de matière | MUST | oui | classe déclarée par `015` §3.20 | voir `015` |
| `T-REG-2` niveaux de rendu | MUST | par `369` | valeurs par niveau au §9.7 (partie 008), groupe `characters` | voir `369` |
| `T-ANI-10` déformeur appris éteint | MUST | respecté | aucun déformeur appris ici ; la foule passe par les os cuits (§3.24) | voir `019` |
| `T-EDI-16` choses à état : pré-roulement et cache déclarés | SHOULD | oui | régime `checkpointed`, piste `cloth_cache` (§3.26) | voir `367` |

### État de l'art

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Descente par bloc de sommet (VBD), coloration des sommets | Chen, Liu, Yang, Yuksel, SIGGRAPH 2024 (`002` §2.2) | 0,031 s contre 0,32 s pour XPBD, même scène, RTX 4090 ; 8 couleurs au lieu de 76 | oui (§3.12) | `bench/tissu-solveur` |
| Lagrangien augmenté pour les contraintes dures (AVBD) | Giles, Diaz, Yuksel, SIGGRAPH 2025 (`002` §2.3) ; démonstrations publiques `avbd-demo2d` et `avbd-demo3d` (MIT) | coutures et épinglages raides sans la dérive de la pénalité | à mesurer, après l'avis du conseil demandé avant le lot `-solveur` (§13.5, D) | `bench/tissu-solveur` (rapport de raideur 1 pour 10 000) |
| Contact par décalage géométrique (OGC), sans détection continue | Chen et coll., SIGGRAPH 2025 (`002` §3.2) ; code public dans Newton et Gaia (Apache-2.0) | 6,3 ms pour 246 000 sommets, aucune interpénétration | oui, aux niveaux `haut` et au-dessus (§3.15) ; code écrit par nous, leurs codes en oracles | `bench/tissu-contact` |
| JGS2 : Jacobi et Gauss-Seidel presque d'ordre 2 sur la carte | Lan et coll., SIGGRAPH 2025, arXiv 2506.06494 (résumé lu le 2026-12-19) | convergence « 50 à 100 fois » meilleure annoncée | candidat du banc (§3.12.1) | `bench/tissu-solveur` |
| Départ du maillage fin par le maillage grossier | inférence ; Unreal pilote le fin par un ressort (`001` §6.6) | moins d'itérations fines | à mesurer, niveaux `high` et au-dessus (§3.12.1) | `bench/tissu-solveur` |
| « Divide and Truncate », sans pénétration ni inversion, couplage multiphysique | Chen, Hsu, Ayman, Macklin, SIGGRAPH 2026 (cité par les références de `SolverVBD` de Newton) | à lire | à lire au lot `-contact` | — |
| Paires prédites contre soi, en indices | Frostbite, GDC 2018 (`002` §3.3) | moins de mémoire de contact | oui (§3.16) | `bench/tissu-autocollision` |
| Vent par triangle, traînée et portance | Disney, « cloth hair wind » (`002` §8) | rafales locales crédibles | oui (§3.18) | `bench/tissu-vent` |
| Couches à rang déclaré, épaisseur cumulée, sens unique | inférence de `002` §5 (aucun procédé temps réel publié) | aucun croisement entre couches | oui (§3.17) | `bench/tissu-couches` |
| Ordonnancement partagé processeur et carte sur mémoire unifiée | He et coll., SIGGRAPH 2025 (`002` §2.4) | 40 à 60 % publiés sur XPBD | à mesurer, éteint par défaut (§3.9) | `bench/tissu-hetero` |
| Un groupe de travail par petit vêtement | inférence de `002` §2.5 | moins de lancements | à mesurer (§3.12) | `bench/tissu-solveur` |
| Sheen par LTC à multi-diffusion | Zeltner, Burley, Chiang, SIGGRAPH 2022 (talk ; https://history.siggraph.org/?p=126824 ; code et tables : https://github.com/tizian/ltc-sheen, Apache-2.0) | duvet juste, coût d'une table | oui, tables refaites par nous, les leurs en oracle (§3.28) | `bench/tissu-duvet` |
| Déformeur appris (Swish, UNIC, HyperBones) | `002` §6 | 1 à 5 ms publiés, entraînement par vêtement | non comme défaut ; brevet US 11,957,976 ; reste à `019` | — |
| XPBD à multiplicateur accumulé | `002` §2.1, §11 | — | non : brevet US 11,270,041 | — |
| IPC et ses versions sur la carte, à l'exécution | `002` §3.1 | exact | non à l'exécution ; oui pour le drapé de cuisson au niveau `unbounded` (§3.25) | `bench/tissu-cuisson` |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que cette spec en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Trillion3D n'a pas de tissu simulé (aucune étude ne le relève) | **sans objet** ; l'export web prend le chemin du §3.9 | `cloth_web_path_is_declared` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| solveur par sommets | réduite | même solveur en calcul WebGPU ; borne de sommets plus basse ; aucune file asynchrone |
| contact sans interpénétration | réduite | capsules et arrière-butée seulement ; dit par `cloth.status` |
| couches | gardée | sens unique, sans contact contre soi |
| foule cuite en os | gardée | même peau |
| cache de tissu | gardée | même codec |
| duvet | gardée | même table |

## 9. Surface de commande

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) :
lectures (§9.1), actions (§9.2), diagnostic (§9.3), événements (§9.4), exemples (§9.5). Tout réglage
s'écrit par `setting.set` (`163` §3.5).

### Réglages

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) :
table complète (`cloth.*`, `material.fuzz.*`), défauts, origines, valeurs par niveau (§9.6, §9.7).

### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes de §9.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| éditeur de vêtement : maillages, niveaux, sommets simulés, couleurs, mémoire, rang de couche | panneau | `t3dd_editor` | `tissu-et-vetements-editeur` | `cloth.asset.info`, `cook.report` |
| matière du tissu : préréglage, curseurs compris (souplesse, poids, tenue, glisse), valeurs physiques en mode avancé | inspecteur | `t3dd_editor` | `tissu-et-vetements-editeur` | `cloth.fabric.get`, `cloth.fabric.set` |
| peinture des masques : pinceau, dégradé, lissage, remplissage, plage ; un seul outil pour tous les canaux | outil de la vue 3D | `t3dd_editor` | `tissu-et-vetements-editeur` | `cloth.paint.stroke`, `cloth.paint.fill`, `cloth.paint.smooth` |
| patrons : vue plate des panneaux, coutures, vue drapée, relance du drapé | vue 2D et vue 3D | `t3dd_editor` | `tissu-et-vetements-patrons` | `cloth.pattern.get`, `cloth.pattern.seam.set`, `cloth.cook.drape` |
| tenue : pièces, couches, ordre, essai sur plusieurs morphologies | panneau | `t3dd_editor` | `tissu-et-vetements-couches` | `cloth.outfit.get`, `cloth.outfit.set` |
| aperçu avec animation, vent et gravité ; lecture, pause, pas, remise à zéro | vue 3D | `t3dd_editor` | `tissu-et-vetements-editeur` | `cloth.sim.play`, `cloth.sim.pause`, `cloth.sim.step`, `cloth.sim.reset` |
| curseur d'état et de niveau : simulé, mélangé, peau ; niveau du maillage de simulation | inspecteur | `t3dd_editor` | `tissu-et-vetements-niveaux` | `cloth.state.force`, `cloth.lod.force`, `cloth.lod.status` |
| vues de diagnostic : masques, couleurs, contacts, couches, étirement, vent, liaison, état | vue de diagnostic | `t3dd_editor` | `tissu-et-vetements-editeur` | `cloth.debug.view` |
| coût par passe et mémoire par vêtement | lignes d'inspecteur | `t3dd_editor` | `tissu-et-vetements-editeur` | `cloth.cost`, `cloth.memory` |
| enregistrement d'un cache, cuisson de la foule | actions de panneau | `t3dd_editor` | `tissu-et-vetements-cache-et-film`, `tissu-et-vetements-foule` | `cloth.cache.record.start`, `cloth.cache.record.stop`, `cloth.cook.crowd` |
| conversion d'un vêtement importé d'un autre outil (masques en attributs de sommet) | assistant d'import | `t3dd_editor` | `tissu-et-vetements-donnees` | `asset.import` (`018`), `cloth.asset.info` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§10) :
aucune dépendance tierce nouvelle ; aucune crate-frontière.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Positions et contraintes sur le processeur, un solveur par personnage**, comme Unreal | simple, éprouvé | coût par personnage, un cœur par vêtement (`TIS-F2`, `TIS-F3`) |
| **XPBD sur la carte** | courant, simple, publié partout | brevet US 11,270,041 actif jusqu'en 2040 (`002` §11) ; convergence lente en raideur ; VBD 10× plus rapide publié |
| **PBD sans unités** | défaut d'Unreal | raideur liée à la cadence (`TIS-F4`) ; brevet US 7,616,204 jusqu'en 2027 |
| **IPC ou sa version sur la carte, à chaque image** | aucune interpénétration, exact | système linéaire global, trop lourd par personnage ; gardé pour le drapé de cuisson |
| **Déformeur appris par défaut** | très rapide | entraînement de 2 à 20 h par vêtement ; robes et capes mal servies ; brevet US 11,957,976 ; reste à `019` |
| **Champ de distance appris par articulation** | contact du corps précis | entraînement par personnage (`002` §4) |
| **Collisionneur enveloppant à cellules de surface** | contact du corps rapide | brevet US 12,387,432 (`002` §4) ; nos capsules sont analytiques |
| **Opérateur de suréchantillonnage appris** du maillage grossier au fin | détail fin pour 1 ms | brevet US 8,831,919 jusqu'en 2032 ; notre liaison est barycentrique |
| **Couche par numéro de face** | simple, déjà dans Unreal | ne dit rien des épaisseurs ; croisements possibles ; nos rangs portent une épaisseur cumulée |
| **Graphe de flux de données pour construire le vêtement** | souple, voie d'Unreal | un graphe exécuté est de la logique (D9) ; une recette à étapes fixes plus la peinture couvre les mêmes besoins |
| **Simulation partagée par un « suiveur »** | voie d'Unreal (`001` §4.5) | aucun figurant n'a la même pose (phase par graine, `019` §3.34) ; la foule a ses os cuits (§3.8) |
| **Liaison à un seul triangle partout** | 12 octets | facettes de près ; la liaison à trois triangles sert les niveaux hauts (§3.7) |
| **Tailles figées par points de contrôle** | voie d'Unreal | pas de taille continue (`TIS-F16`) ; nos formes cuites suivent les poids de morphologie |
| **Vent en un vecteur par vêtement** | coût minime | aucun pan dans une rafale (`TIS-F8`) |

## 12. Plan de tests et de mesures

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§12.1 à §12.3)

## 13. Écarts, risques, questions ouvertes

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.1 à §13.4)

### Questions pour le mainteneur

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.5)

### Ce qui n'a pas pu être vérifié

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.4)

## 14. Découpage en lots

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§14 à §14.3)

## 15. Précisions après validation

Une précision s'écrit dans le texte de la spec, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Relue contre Unreal (fonctions), D1–D16 et l'état de l'art du web 2025-2026 ; manques comblés : pression, attaches entre pièces, départ multirésolution et candidat JGS2, liaison du rendu à trois triangles aux niveaux hauts, codes publics cités comme références de banc avec leurs licences, flambage, capsule effilée. Plus rapide qu'Unreal par le banc tissu-solveur (au plus la moitié de son temps) ; foule habillée au coût d'une peau. Un relevé sur le nombre de sous-pas d'OGC reste à lire à la source : le banc tranche.
