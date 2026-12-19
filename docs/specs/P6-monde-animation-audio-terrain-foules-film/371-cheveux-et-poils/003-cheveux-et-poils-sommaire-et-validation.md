# Design — Cheveux et poils : brins rastérisés en calcul, niveau de détail continu par préfixe, cartes cuites, guides simulés sur la carte, fibre éclairée, fourrure

| | |
|---|---|
| **Chantier** | P6 (sujet neuf ; DEC-159 le rangeait au chantier des personnages, il est pris ici avec les autres specs restantes, DEC-323) |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 |
| **Specs d'entrée** | `001-etude-unreal-cheveux-et-poils.md` (ce dossier, en entier) ; `002-etude-recherche-cheveux-et-poils.md` (ce dossier) ; brief `docs/specs/P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/004-chantier-personnages.md` ; études d'entrée du brief : `015/007` §2.7, `015/003` §5.5, `025/003` §2.8 |
| **Crates concernées** | `t3dd_hair` (neuve : asset, attache, niveaux, rendu) ; `t3dd_hair_sim` (neuve : simulation) ; `t3dd_hair_cook` (neuve : cuiseur, dans le programme de cuisson de `018`, DEC-332) ; lignes partagées au §14.3 de la partie 009 |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (§3.39.1 import Alembic, sorte `hair_curves` ; §3.51 recettes) ; `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/` (budget unique, §3.26) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` (§3.31 sommets déformés, §3.35.2 ordre dans l'image) ; `docs/specs/P5-physique/027-physique/` (§3.16 champs, §3.17 collisionneurs d'effets) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` (§3.8 classes, §3.20 classes déclarées, arbre des lumières) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/` (ombres, vent du champ météo, ordre de la transparence) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` (masques, objets fins §3.25) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/006-sequenceur-et-film-sommaire-et-validation.md` (pistes, film) ; non validés : `369-niveaux-de-rendu` (groupe `characters`), `370-lumiere-indirecte` (sondes) |

Sources de ce design, lues le 2026-12-19 : l'étude d'Unreal `001` et l'étude de recherche `002` en
entier ; les décisions DEC-069, DEC-071, DEC-101, DEC-136, DEC-142, DEC-148, DEC-159, DEC-162, DEC-166,
DEC-264, DEC-313, DEC-322, DEC-323, DEC-332, DEC-334, DEC-348, DEC-363 ; les règles `02`, `03`, `07`,
`09`, `10` ; les designs ci-dessus, aux sections citées. Rien ne vient du source de l'app de référence :
ses constats sont ceux de l'étude `001`. « Unreal » nomme l'app de référence, le concurrent à battre,
jamais un modèle (DEC-323).

## Parties du document

| Partie | Contenu |
|---|---|
| [004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-14, questions Q-1 à Q-6, décisions reprises, existant réutilisé, qui possède quoi, face à Unreal choix par choix, brevets, défauts locaux CHV-F1 à CHV-F15 |
| [005-architecture-donnees-cuisson-et-attache.md](005-architecture-donnees-cuisson-et-attache.md) | 3.1 à 3.9 : vue d'ensemble, modules, l'asset de chevelure, les données cuites, l'ordre aléatoire et le préfixe, la cuisson, l'attache, les cartes et le maillage lointain, la table des chemins |
| [006-rendu-brins-lumiere-ombres-et-image.md](006-rendu-brins-lumiere-ombres-et-image.md) | 3.10 à 3.19 : passes, élimination, rastériseur, replis, niveau de détail continu, lumière de la fibre, ombre propre, ombre portée, composition et image temporelle, rayons et film |
| [007-simulation-fourrure-et-chevelure-animee.md](007-simulation-fourrure-et-chevelure-animee.md) | 3.20 à 3.26 : guides, solveur, collisions et vent, interpolation, coupure par distance, fourrure, chevelure animée importée |
| [008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Surface de commande, événements, réglages, valeurs par niveau |
| [009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) | 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes aux autres designs, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que ce design fait.** Il affiche des chevelures, barbes, sourcils, cils et fourrures, pour un
jeu, un film ou une visite. Il fixe :

1. **un asset de chevelure** : groupes, brins, guides, cartes et maillage lointain, cuits ensemble
   depuis les courbes que `018` importe ;
2. **un rastériseur de brins en calcul**, différé : profondeur et identité écrites par atomique, un
   échantillon et un filtre par défaut, trois couches aux niveaux hauts ; un repli écrit pour chaque
   carte (DEC-142) ;
3. **un niveau de détail continu** : les brins sont cuits dans un ordre aléatoire ; un niveau est un
   **préfixe** de cet ordre, épaisseur compensée ; le flux de `017` ne charge que le préfixe utile ;
4. **des cartes et un maillage lointain cuits** depuis les brins, en Rust, reproductibles ;
5. **une fibre éclairée** par un modèle à nous (lobes de reflet, de transmission, de reflet interne,
   diffusion multiple par table cuite), branchée sur l'arbre des lumières de `015` ;
6. **une ombre propre indépendante du nombre de lumières** : visibilité cuite par point plus volume
   de densité ; opacité profonde réservée au niveau sans plafond ;
7. **une simulation des guides sur la carte**, un seul lancement pour toutes les chevelures, bornée
   en points, coupée par distance ; collisions et vent lus chez `027` et `024` ;
8. **une fourrure** : poils courts générés à la cuisson, même rastériseur, coques au très loin ;
9. **une chevelure animée importée**, jouée par une piste du séquenceur de `367` ;
10. **rien ne coûte quand rien ne bouge** (D16).

**Ce qu'il ne fait pas.**

| Sujet | Où |
|---|---|
| Lire le fichier Alembic, créer la sorte `hair_curves` | `018` §3.39.1 ; ce design écrit le **cuiseur** que `018` attend |
| Déformer le maillage du personnage | `019` §3.31 ; ce design lit ses sommets déformés |
| Collisionneurs et champs de force du monde | `027` §3.16, §3.17 ; ce design les lit sans rien écrire |
| Vent et météo | `024` (DEC-334) ; ce design lit le vent de la fenêtre météo |
| Arbre des lumières, échantillon de lumière, classes de matière | `015` ; ce design déclare la classe des cartes et lit l'arbre |
| Cartes d'ombre du décor, ordre des transparents | `024` |
| Agrandisseur, historique, masques de pixel | `032` (masques écrits par `015`) |
| Les cinq niveaux et l'enveloppe de mémoire | `369` ; ce design donne ses valeurs par niveau |
| Lumière indirecte, sondes | `370` |
| Pistes, film, accumulation | `367` |
| Tissu simulé | hors de ce design (demande ouverte, §13) |

**En quoi ce système fait mieux que l'app de référence.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Les brins se dessinent en calcul par défaut ; Unreal rastérise par le matériel à huit échantillons, son chemin en calcul reste expérimental | `CHV-F2`, `CHV-F3` | `bench/cheveux-rasterisation` : ms de visibilité et mémoire, même chevelure, même machine, face à Unreal ; cible au plus la moitié du temps (DEC-069) |
| Aucun saut de niveau : préfixe continu ; Unreal saute de niveau, le continu est expérimental | `CHV-F13` | `bench/cheveux-niveaux` : FLIP entre images voisines pendant un travelling, ms au loin |
| Un préfixe épaissi garde la teinte et l'éclat de la mèche pleine, par la fibre agrégée ; les cartes suivent les mêmes guides que les brins | `CHV-F13` | `bench/cheveux-teinte` ; essai `cards_follow_guides_without_pop` |
| Mémoire bornée : seuls les préfixes utiles résident ; Unreal garde tout (800 Mo pour 50 humains) | `CHV-F5` | `bench/cheveux-foule` : mémoire de la carte pour 50 personnages, cible au plus le quart |
| L'ombre propre ne croît pas avec les lumières ; Unreal fait une carte d'opacité par lumière et par chevelure | `CHV-F4` | `bench/cheveux-ombres` (B-om-8) : ms pour 1, 8 et 64 lumières |
| Personnage et caméra immobiles : coût proche de zéro ; Unreal refait tout | `CHV-F1` | essai `idle_hair_costs_nothing` ; C-5 |
| Toutes les chevelures se simulent en un lancement ; Unreal fait un système par chevelure | `CHV-F7` | `bench/cheveux-simulation` : ms pour 1, 10 et 50 chevelures |
| Cartes cuites en Rust, reproductibles ; Unreal passe par Python et une bibliothèque d'apprentissage | `CHV-F9` | `bench/cheveux-cartes` : temps de cuisson, octets identiques à la recuisson |
| Une fourrure d'animal entier en brins | `CHV-F12` | `bench/cheveux-fourrure` |

C-11 (une image plus belle) : `bench/cheveux-face-a-unreal` publie FLIP face au rendu de référence
hors temps réel de `367`, sur une chevelure et une fourrure, au même temps d'image.

## 2. Exigences reprises des specs

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) : EX-1 à EX-14,
Q-1 à Q-6, décisions, existant, propriété, face à Unreal, brevets, CHV-F1 à CHV-F15.

### 2.6 Ce qui existe déjà et que ce design réutilise

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.6)

### 2.7 Qui possède quoi

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.7)

## 3. Architecture

### 3.1 à 3.9 Vue d'ensemble, modules, asset, données, préfixe, cuisson, attache, cartes, chemins

[005-architecture-donnees-cuisson-et-attache.md](005-architecture-donnees-cuisson-et-attache.md)

### 3.10 à 3.19 Rendu, lumière, ombres, image

[006-rendu-brins-lumiere-ombres-et-image.md](006-rendu-brins-lumiere-ombres-et-image.md)

### 3.20 à 3.26 Simulation, fourrure, chevelure animée

[007-simulation-fourrure-et-chevelure-animee.md](007-simulation-fourrure-et-chevelure-animee.md)

## 4. API publique

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) (§4)

## 5. Modèle d'exécution

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) (§5)

## 6. Mémoire

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) (§6)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Une chevelure est un composant de l'ECS (`HairInstance`) qui tient des handles vers l'asset et ses plages de carte ; aucun `Rc` ni `Arc` ; l'attache est une donnée cuite, pas un objet | revue ; `hair_instance_is_plain_data` |
| D2 | oui | Choix du niveau, élimination, simulation, interpolation et visibilité tournent sur la carte ; le processeur ne fait qu'écrire les changements d'instance, en tâche parallèle | `hair_systems_run_in_parallel` |
| D3 | oui | La simulation de l'image N lit les sommets déformés de `019` à l'image N, sur la carte ; aucune lecture vers le processeur ; aucun retour vers le jeu | `hair_never_reads_back` |
| D4 | oui | Tampons de la carte réservés au gel par bornes réglables (`hair.raster.segments_max`, `hair.sim.points_max`) ; aucune allocation par image côté processeur | **C-2** : `hair_frame_allocates_nothing` |
| D5 | oui | Les réglages se déclarent par la dérivation `Settings` de `163` ; aucun texte analysé | revue |
| D6 | oui | Une variante de chaque noyau par famille de carte et par chemin (§3.9) ; toutes compilées au chargement par `013` ; un changement de niveau ne compile rien | **C-3** : `hair_level_switch_compiles_nothing` |
| D7 | oui | Aucun appel de dessin par chevelure ni par mèche : un lancement indirect par passe pour toutes les chevelures | `hair_dispatch_count_is_constant` |
| D8 | oui | Toutes les passes se déclarent au graphe de `012` ; aucune barrière écrite | revue ; validation du graphe |
| D9 | oui | Aucun script ; la coiffure, la physique et la fourrure sont des données cuites et des réglages | revue |
| D10 | oui | Recuisson incrémentale par contenu (`018`) ; un réglage de rendu se change à chaud ; brins, cartes et maillages se commutent sans redémarrer | `hair_geometry_mode_switches_without_restart` |
| D11 | oui | La cuisson tourne dans le programme de cuisson de `018` ; un échec ne touche pas l'éditeur | essai de `018` |
| D12 | oui | Classe B, cosmétique (`019` §3.31) : rien n'est répliqué ; graine par entité, donc même mouvement sur deux machines au même pas ; positions relatives à la caméra en `f32` | `hair_sim_is_seeded_per_entity` |
| D13 | oui | Pages de brins lisibles sans désérialisation, par préfixe, par le flux de `017` ; aucune lecture dans une image | `hair_pages_are_zero_copy` |
| D14 | oui | Trois petites crates, aucune générique publique | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Bornes dures par image ; le niveau de `369` s'adapte par petits pas sur `hair.strands.max_per_view` ; aucune pointe à l'apparition (attache cuite) | `bench/cheveux-apparition` : temps d'image à l'apparition de 20 personnages |
| D16 | oui | Rien ne bouge : simulation endormie, interpolation sautée, visibilité réutilisée si la vue et les instances n'ont pas changé | **C-5** : `idle_hair_costs_nothing`, `hair_off_costs_nothing` |

Défauts locaux relevés par l'étude : `CHV-F1` à `CHV-F15`, chacun avec sa réponse et sa vérification, en
[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.10).

## 8. Techniques appliquées

Le chemin de chaque plateforme vient de la table des chemins (§3.9, partie 005).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-23` cheveux et fourrure : brins rastérisés en calcul, bornes dures, troncature, auto-ombre cuite, cartes en repli | SHOULD | oui | §3.12 à §3.17 | conçu sans être mesuré ; bancs `bench/cheveux-*` |
| `T-RND-38` chaque matériau déclare son ombre ; cheveux : visibilité cuite, volume, proxy ; opacité profonde en cinématique | SHOULD | oui | §3.16, §3.17 | conçu sans être mesuré ; B-om-8 |
| `T-RND-21` contrat de matière | MUST | oui | les cartes déclarent leur classe par `015` §3.20 | voir `015` |
| `T-RND-28` banc de calibration | MUST | oui | `bench/cheveux-lumiere` contre le rendu de référence | conçu sans être mesuré |
| `T-REG-2` niveaux de rendu | MUST | par `369` | valeurs par niveau au §9 (partie 008), groupe `characters` | voir `369` |
| `T-PHY-9` effets sur GPU sans retour | SHOULD | oui | §3.20 à §3.24 | conçu sans être mesuré |

### État de l'art

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Rastérisation logicielle différée, un échantillon, filtre de reconstruction, niveau en pré-passe | Lipp et coll., PACMCGIT 9-4, 2026 (`002` §2.2) | 3,1 contre 13,6 ms (mesh shaders) ; 0,4 ms au loin | oui (§3.12, §3.14) | `bench/cheveux-rasterisation`, `bench/cheveux-niveaux` |
| Trois fragments les plus proches, rastériseur conservateur, bornes par tuile | MachineGames, SIGGRAPH 2025, Vulkanised 2026 (`002` §2.1) | moins de crénelage de près | oui, aux niveaux `haut` et `sans plafond` (§3.12) | `bench/cheveux-rasterisation` |
| Fibre agrégée pour une mèche représentée par un brin épais | Huang et coll., EGSR 2025 (`002` §3) | même teinte et même éclat à tout préfixe (C-11) | **oui**, pour tout brin épaissi par le niveau continu (§3.15) | `bench/cheveux-teinte` |
| Brins épais elliptiques par grappe (géométrie) | Huang et coll., EGSR 2025 (`002` §3) | jusqu'à 13× | à mesurer, éteint par défaut (§3.14) | `bench/cheveux-niveaux` |
| Cartes par rendu différentiable, textures partagées entre niveaux | Zheng et coll., 2025 (`002` §4) | aucun outil externe, transitions douces | oui, réécrit en Rust (§3.8) | `bench/cheveux-cartes` |
| Tiges de Cosserat stables | Hsu et coll., SIGGRAPH 2025 (`002` §5) | 1,46 M sommets en 7 ms (RTX 3090) | oui (§3.21) | `bench/cheveux-simulation` |
| Interpolation guidée par la physique | Hsu et coll., SIGGRAPH 2024 (`002` §5) | +20 % de coût pour des brins justes | oui, aux niveaux `haut` et au-dessus (§3.23) | `bench/cheveux-simulation` |
| Visibilité cuite et volume de densité | MachineGames 2025 (`002` §2.1, `025/003` §2.8) | coût indépendant des lumières | oui (§3.16) | `bench/cheveux-ombres` |
| Sphères balayées, courbes de Metal | NVIDIA 2025, Apple 2023 (`002` §8) | rayon primaire 1,71 → 0,7 ms | oui, chemin P10 (§3.19) | `bench/cheveux-rayons` |
| « Hair meshes » | Bhokare et coll. 2024 (`002` §2.3) | 2 ms pour 100 personnages | non : brevets (§2.9) | — |
| Simulation apprise par coiffure | Meta 2025 (`002` §5) | rapide | non : entraînement par coiffure | — |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Trillion3D n'a ni brins ni cartes de cheveux (aucune étude ne les relève) | **sans objet** ; l'export web prend le chemin du §3.9 | `hair_web_path_is_declared` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| brins rastérisés | réduite | WebGPU n'a pas d'atomique 64 bits : chemin 32 bits du §3.13, un échantillon ; s'il manque, cartes |
| cartes et maillage lointain | gardée | mêmes données cuites |
| simulation des guides | réduite | même solveur en calcul WebGPU, borne de points plus basse |
| fourrure | réduite | coques seulement |
| rayons | perdue | aucun rayon dans le navigateur ; dit par `hair.status` |

## 9. Surface de commande

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) :
lectures (§9.1), actions (§9.2), diagnostic (§9.3), événements (§9.4), exemples (§9.5). Tout réglage
s'écrit par `setting.set` (`163` §3.5).

### Réglages

[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) :
table complète (`hair.*`), défauts, origines, valeurs par niveau (§9.6, §9.7).

### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes de §9.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| éditeur de chevelure : groupes, nombre de brins, guides, points, cartes, mémoire par niveau | panneau | `t3dd_editor` | `cheveux-et-poils-editeur` | `hair.asset.info`, `cook.report` |
| réglages par groupe : largeur, racine, pointe, couleur, rugosité, ombre, simulation | inspecteur | `t3dd_editor` | `cheveux-et-poils-editeur` | `hair.asset.group.get`, `hair.asset.group.set` |
| aperçu avec le personnage, vent et gravité, lecture et pause de la simulation | vue 3D | `t3dd_editor` | `cheveux-et-poils-editeur` | `hair.sim.play`, `hair.sim.pause`, `hair.sim.reset` |
| curseur de niveau : brins dessinés, épaisseur compensée, passage aux cartes et au maillage | inspecteur | `t3dd_editor` | `cheveux-et-poils-editeur` | `hair.lod.force`, `hair.lod.status` |
| vues de diagnostic : grappes, préfixe, tuiles pleines, guides, attache, densité, visibilité cuite | vue de diagnostic | `t3dd_editor` | `cheveux-et-poils-editeur` | `hair.debug.view` |
| coût par passe et mémoire par chevelure | lignes d'inspecteur | `t3dd_editor` | `cheveux-et-poils-editeur` | `hair.cost`, `hair.memory` |
| peinture de densité et de direction de la fourrure | outil de la vue 3D | `t3dd_editor` | `cheveux-et-poils-fourrure` | `hair.fur.paint` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances

[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) (§10) :
aucune dépendance tierce nouvelle ; aucune crate-frontière.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Rastérisation matérielle à échantillons multiples**, comme Unreal | marche partout, simple | segments minces mal servis par le matériel ; huit échantillons par pixel en mémoire (`CHV-F2`, `CHV-F3`) ; 4× plus lent publié (`002` §2.2) |
| **Tuiles, grappes de profondeur et couleur accumulée pendant la rastérisation** | voie publiée par un moteur concurrent | brevet actif US 11,551,387 jusqu'en 2041 (`002` §9) ; notre différé l'évite |
| **« Hair meshes » (brins générés depuis une cage)** | mémoire minime, 2 ms pour 100 personnages | brevets ; perd la coiffure exacte importée |
| **Cartes seulement** | coût faible, tout matériel | image moins belle que la barre (C-11) ; reste le repli |
| **Opacité profonde par lumière** | ombre juste en mouvement | coût par lumière (`CHV-F4`) ; gardée au niveau sans plafond |
| **Système de particules générique pour la simulation** | un seul outil d'effets | un système par chevelure (`CHV-F7`) ; nos guides vont en un lancement |
| **XPBD pour les guides** | simple, courant | moins stable en raideur ; Cosserat stable est plus rapide (`002` §5) |
| **Simulation apprise** | très rapide | entraînement par coiffure ; cuisson non reproductible |
| **Générateur de cartes en Python** | outils d'optimisation prêts | tout en Rust ; dépendance hors du moteur (`CHV-F9`) |
| **Un asset d'attache par couple chevelure et maillage** | sépare les données | casse au changement de maillage (`CHV-F8`) ; notre attache est un produit de cuisson du couple |
| **Coques et ailerons pour toute la fourrure** | très peu coûteux | trous aux angles rasants ; gardés au très loin seulement |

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

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques comblés après relecture : cartes et maillage lointain suivent les guides sans saut, guides tirés d'os et simulation locale, fibre agrégée pour les brins épaissis.
