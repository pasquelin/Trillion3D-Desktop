# Étude R&D : la physique d'un jeu à 120 images par seconde — partie 4/6
Index : [etude-physique.md](002-etudes-etude-physique.md)

## 3. Les brevets : ce que j'ai trouvé, et ce qui reste à lire

**Cette partie résume des textes publics ; ce n'est pas un avis juridique.** Elle s'arrête aux
brevets que mes recherches ont fait remonter (statut tel que Google Patents l'affiche, « non
conclusion juridique »).

| Brevet | Titulaire, dates | Ce qu'il semble couvrir | Pourquoi il compte chez nous |
|---|---|---|---|
| US 10 776 532 B2 « Modified effective mass for parallel rigid body simulation » | NVIDIA ; déposé le 2013-02-22, publié le 2020-09-15 ; actif ; échéance estimée 2033-09-27 **[source : Google Patents]** | Masses efficaces modifiées selon le nombre de contacts, pour résoudre des contacts en parallèle | Concerne les solveurs « Jacobi » parallèles (surtout GPU) ; le solveur par coloration de graphe de Box2D et de Jolt est une autre famille **[inférence]** |
| US 11 256 835 B2 « Parallel linear complementarity solver for rigid body dynamics » | NVIDIA ; priorité 2013-02-22, publié le 2022-02-22 ; actif ; échéance estimée 2033-03-16 **[source : Google Patents]** | Un corps coupé en sous-corps, un par contrainte, résolus isolément et contraints à la même position | Même zone : un solveur GPU « par contrainte » doit être relu avant écriture |
| US 10 614 541 B2 « Hybrid, scalable CPU/GPU rigid body pipeline » | NVIDIA ; déposé le 2017-06-29, accordé le 2020-04-07 ; échéance estimée 2037-06-30 **[source : Google Patents]** | Répartition des tâches : un sous-ensemble sur GPU (au moins phase étroite ou solveur), un sous-ensemble sur processeur (au moins génération d'îlots, filtrage de paires, déclencheurs ou contacts modifiables) | Notre chemin « physique d'effets sur GPU, physique de jeu sur processeur » doit être relu contre ce texte **[inférence : la répartition « effets / jeu » n'est pas la même que « solveur / îlots » mais ce n'est pas tranché]** |
| US 12 412 328 B2 « Primal solver for simulation and display of rigid bodies in a virtual environment » | Roblox (Christopher Giles) ; déposé le 2023-07-31, accordé le 2025-09-09 ; échéance estimée 2044-03-11 **[source : Google Patents]** | Solveur primal à deux étapes (position et vitesse, puis positions des contraintes) avec jacobiennes et hessiennes | C'est le sujet de l'AVBD pour corps rigides. **À ne pas employer pour les corps rigides sans la lecture du conseil de brevets** |

Je n'ai trouvé **aucun brevet** couvrant le Soft Step (publié dans un blog et sous licence MIT), ni de
brevet de Roblox sur VBD pour corps élastiques **[source : résultats de recherche, négatifs ; non
vérifié par une vraie base de brevets]**. Une recherche de brevets sur la destruction et les
véhicules n'a donné aucun document **[non vérifié]**. La recherche d'un brevet n'est pas
concluante tant qu'elle n'est pas faite sur les bases (Google Patents, l'office américain) avec les
bons mots-clés.

**Recommandation.** Ajouter à la liste du conseil de DEC-172 (qui relit déjà trois brevets de
l'étude PNJ) ces quatre brevets, avant le design de P5, et un deuxième tour sur la destruction, le
tissu et les véhicules.

## 4. Par plateforme

La règle d'or (DEC-148) : la machine de mesure du moment ne sert pas de modèle. Rien de ce qui
suit ne suppose un trait de la machine.

| Plate-forme | Ce que les sources disent | Ce que cela change pour la physique |
|---|---|---|
| **Windows, Linux (x86-64)** | Jolt tourne sur x86, x64, ARM64 et RISC-V, PowerPC, LoongArch, ARM32 **[source : dépôt de Jolt]**. Les plafonds de 16 cœurs et le coût d'un croisement de groupe de cœurs (CCX) viennent de bancs x86 **[source : Multicore Scaling]** | Affinité par domaine de cache, plusieurs mondes ou cellules en parallèle au-delà de 16 cœurs **[inférence]** |
| **Windows ARM, Linux ARM, macOS** | Jolt a été vérifié ARM64 ; la 5.6 corrige ARM64/x64 en double précision **[source : notes de version]** ; instance AWS Graviton 2 (c6g) mesurée sans SMT **[source : Multicore Scaling]** | Le test d'identité ARM contre x86-64 (T-ECS-6) est obligatoire en CI |
| **Consoles** (Xbox, PlayStation) | Jolt a un port sous accord de confidentialité et d'autres plates-formes fermées ; Box2D et Box3D sont en C portable **[source : dépôt de Jolt, dépôt de Box3D]** | Le code physique ne doit pas supposer le nombre de cœurs, ni les instructions vectorielles |
| **Mobile (Android, iOS)** | Jolt 5.7 : l'application d'exemple tourne sur iOS et Android ; cheveux sur GPU : gigue corrigée sur macOS et iOS **[source : notes de version]** | Peu de cœurs « gros », beaucoup d'économie d'énergie : budgets plus bas, sous-pas à 1, effets GPU en repli processeur **[inférence]** |
| **Web (WASM, WebGPU)** | Jolt a une version WASM sous forme de projet à part, et Jolt 5.1 la rend identique à Windows et Linux ; Rapier propose un paquet JavaScript qui promet l'identité entre machines et signale que `Math.sin` et `Math.cos` peuvent varier **[source : notes de version, documentation de Rapier]** | Notre moteur est un **export** vers Trillion3D (DEC-060) : la parité de comportement avec les mêmes valeurs milite pour Jolt, ce qui doit se mesurer |

**Table « capacité, chemin, repli » (DEC-142).**

| Capacité détectée au démarrage | Chemin écrit | Repli visible |
|---|---|---|
| Largeur vectorielle (SSE2, AVX2, AVX-512, NEON, SVE) | solveur et phase étroite en groupes de 4 ou 8 | autre largeur, puis scalaire ; la largeur choisie est lisible par commande |
| Nombre et topologie des cœurs (domaines de cache, cœurs performance et efficacité) | tâches regroupées par domaine de cache | un seul domaine ; rien n'est supposé |
| Atomiques et ordre mémoire faible (ARM) | structures du cache de contacts testées sous ARM | verrous courts sur un chemin lent, jamais sur le chemin chaud |
| Calcul GPU disponible et libre | tissu, cheveux, débris, fluides en shaders de calcul | même effet sur processeur à budget réduit |
| GPU rigide CUDA (PhysX) | exclu de la physique de jeu | bloqué, visible ; sans objet chez nous |
| Plusieurs GPU | pas pour la physique **[inférence]** | — |
| Identité entre architectures | option du projet | « même binaire, même machine » |
| Double précision | cellules locales en `f32` | mode double de la bibliothèque si le banc le préfère |
| WASM sans mémoire partagée | physique monofil | budgets bas, état affiché |

## 5. Ce qui fera de nous les meilleurs : la combinaison recommandée

**Contre l'app de référence.** La spec décrit un moteur physique à deux copies avec paquets datés, une
interpolation avec lissage d'erreur, un filtrage riche, un historique borné par la latence, des
requêtes en trois contextes **[source : `docs/specs/P5-physique/027-physique/001-etude-reference.md`, section 13]**. Ce sont les
points à égaler. Les défauts connus de la spec (section 11) sont ce qu'il faut dépasser. Ce que
j'ajoute ici, et qui n'y est pas : **un budget en millisecondes tenu par des réglages qui dégradent
doucement**, des **requêtes en lots sur un instantané** sans verrou, un **contrôleur de personnage
léger groupable**, et une **séparation nette entre physique de jeu (processeur, déterministe) et
physique d'effets (GPU, sans retour)**.

**La combinaison.**
1. *Moteur de corps rigides* : **Jolt 5.7**, favori de DEC-134 pour la parité avec le web
   (**mesuré contre Rapier 0.36 et Box3D 0.1, et PhysX 5.9**). Si un moteur écrit en Rust sûr gagne
   au-delà du bruit (DEC-103, DEC-130), il épargne la crate-frontière (DEC-083) : c'est un
   argument en plus, à chiffrer.
2. *Pas et solveur* : 120 Hz, un sous-pas, sous-pas par îlot, démarrage à chaud, détection continue
   par corps.
3. *Monde* : arbres statiques par cellule, construits en arrière-plan ; positions locales `f32` par
   cellule, `f64` pour le monde ; ajout par lots.
4. *Parallélisme* : tâches de l'ordonnanceur seulement ; domaines de cache ; plusieurs mondes ou
   cellules au-delà de 16 cœurs.
5. *Gameplay* : requêtes en lots sur instantané, contrôleur léger en Rust, véhicules à lancers de
   formes avec sous-pas, flottaison par échantillons.
6. *Réseau* : photo complète indépendante de toute structure cachée ; retour en arrière limité aux
   îlots touchés ; hash d'état par pas.
7. *Effets* : tissu, cheveux, débris, fluides sur GPU sans retour, repli processeur.
8. *Destruction* : préfracturée avec graphe de support, fracture à l'exécution limitée, débris à
   budget, événements plus graine pour le réseau.

**Ce qui reste un pari, à mesurer.** (a) Jolt contre Rapier et Box3D chez nous. (b) Le prix de
l'identité entre architectures (Jolt annonce environ 8 %). (c) Le plafond de cœurs et l'effet des
CCX (chiffres de 2022 à refaire). (d) Une fracture à l'exécution qui tienne le budget. (e) Les
ragdolls actifs appris. (f) L'AVBD, qui est séduisant mais breveté pour le rigide.

## 6. Ce que les designs déjà écrits doivent prévoir dès maintenant

Les designs de P1 (`docs/design/*.md`) sont en cours de relecture (état du dépôt : modifications non
engagées). Je propose les prévisions suivantes, sans toucher à rien :

| Design, section | À prévoir pour la physique |
|---|---|
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, état prédit et photo | un composant « corps physique » qui ne copie que les corps **actifs** ; un format de photo par bloc ou par ligne (T-ECS-5) qui supporte 100 % de lignes changées sans rien casser |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, tâches et affinité | des tâches externes (la physique en fournit), regroupement par domaine de cache, plusieurs « mondes » en parallèle |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, pas fixe | la physique prend **un pas par image à 120 Hz**, un budget en ms lisible, une mesure de retard ; un mode de pas variable borné pour l'éditeur (Q-1) |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, cellules du monde | les cellules portent l'origine locale de la physique et l'arbre statique ; la physique reçoit des positions relatives à la cellule |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | chaque réglage de 8 (sous-pas, budgets, niveaux de ragdoll, rayons par image, débris) est déclaré avec défaut ; les commandes de pause, de pas, d'enregistrement |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, modules | module « véhicule », module « destruction », module « tissu », module « fluides » : au choix du projet (DEC-101), et le module physique de base lui-même |

## 7. Où le reste se range dans le plan, chantier par chantier

| Chantier | Changement proposé |
|---|---|
| **P1** | état prédit des corps ; photo qui supporte la restauration complète ; tâches externes de l'ordonnanceur ; hash d'état comparé en CI (déjà T-ECS-6) |
| **P2** | détection des capacités de calcul GPU, avec les deux chemins par effet ; module de tâches de calcul partagé avec la physique d'effets |
| **P3** | affichage de débogage physique (formes, contacts, îlots) dans la vue 3D ; pause et pas à pas |
| **P4** | cuisson des formes (enveloppes convexes, maillages à arbre précalculé), des graphes de support de destruction, des carreaux de collision de terrain |
| **P5** | design : un banc élargi (Jolt, Rapier, Box3D, PhysX) ; budget en ms ; sous-pas par îlot ; requêtes en lots ; contrôleur léger ; véhicules ; sommeil à zéro coût ; photo complète |
| **P6** | arbres statiques par cellule, construits en arrière-plan ; décalage local de la physique |
| **P6** | ragdoll actif (moteurs, niveaux de détail), tissu, cheveux, débris sur GPU, fluides d'effet |
| **P6** | flottaison par hauteur d'eau, collision de terrain à carreaux |
| **P6** | perception par lots de rayons, contrôleur léger de foule, déterminisme de la foule |
| **P7** | interface de code de jeu pour la physique : événements, requêtes, commandes de corps |
| **P8** | panneau physique de l'éditeur ; enregistrement et rejeu |
| **P9, P9** | retour en arrière limité aux îlots touchés ; plusieurs mondes par processus de serveur ; réplication des événements de destruction |
| **P10** | bancs de comparaison, mesure à 120 Hz sur plusieurs plates-formes |

## 8. Les dix recommandations

1. **Ajouter Box3D 0.1 (MIT) et Rapier 0.36 (Apache-2.0) au banc de préparation de P5, avec Jolt 5.7
   et PhysX 5.9,** sur les scènes de DEC-134 ; chiffrer la voie en Rust sûr contre la
   crate-frontière (DEC-083).
2. **Ne pas utiliser les ponts Rust actuels de Jolt** (`joltc-sys` et `rolt`, Jolt 5.0, mai 2024) :
   la version 5.7 est sortie il y a quatre jours ; prévoir nos liens, dans la crate-frontière.
3. **Un pas par image à 120 Hz, un sous-pas par défaut, sous-pas réglables par îlot,** avec un
   budget de physique en ms que les réglages font dégrader doucement.
4. **Arbres statiques par cellule du monde, construits en arrière-plan, ajout par lots ;** positions
   locales en `f32` par cellule, positions du monde en `f64`.
5. **Sommeil par îlot, à coût nul à tous les étages** (solveur, copie vers l'ECS, arbre
   dynamique), avec un test.
6. **Photo complète sans état caché** pour le retour en arrière ; hash d'état par pas, comparé en CI
   x86-64 contre arm64 ; resimulation limitée aux îlots touchés.
7. **Physique de jeu sur processeur ; physique d'effets sur GPU sans retour, avec repli processeur
   visible** (tissu, cheveux, débris, fluides) ; jamais de GPU rigide pour le jeu.
8. **Requêtes en lots sur un instantané versionné,** sans verrou, avec un budget en rayons par
   image : une seule porte pour la perception des PNJ, le contrôleur, les roues, le tissu.
9. **Contrôleur de personnage léger écrit par nous en Rust** (lancer de capsule plus résolution de
   plans), groupable pour la foule ; **véhicules à lancers de formes** avec sous-pas et un modèle
   de pneu, en module.
10. **Destruction préfracturée avec graphe de support, plus fracture à l'exécution limitée, débris à
    budget, événements et graine pour le réseau ;** et **faire relire par le conseil de brevets**
    les quatre brevets de 3 avant le design (surtout le solveur primal de Roblox et les trois
    brevets NVIDIA sur les solveurs parallèles et le pipeline hybride).

## 9. Les bancs de préparation proposés

Un seul banc à la fois sur la machine ; chaque banc dit son matériel et ne conclut qu'avec ses
chiffres. Noms indicatifs.

| Banc | Mesure | Décide |
|---|---|---|
| `prep-physique-moteurs` | empilements, milliers de corps actifs, grand monde figé (100 000 à 2 millions de statiques), ragdolls, requêtes, détection continue, scaling de 1 à N cœurs, pour Jolt, Rapier, Box3D, PhysX | quel moteur ; coût de la perte de parité web |
| `prep-physique-solveur` | stabilité et coût : un ou plusieurs sous-pas ; piles, chaînes, grands rapports de masse, ragdolls, 60 et 120 Hz | sous-pas par défaut |
| `prep-physique-statique` | temps du pas avec 100 000, 1 M, 2 M de statiques, un arbre ou un arbre par cellule | arbres par cellule |
| `prep-physique-cellules` | précision : positions locales `f32` contre mode double, à 10, 100, 1 000 km | décalage local |
| `prep-physique-scaling` | 1 à N cœurs, domaines de cache, un monde contre plusieurs cellules ; sans supposer un nombre de cœurs | plafond et regroupement |
| `prep-physique-requetes` | rayons et formes par ms, 1 à N cœurs, instantané contre verrou | porte unique |
| `prep-physique-personnages` | capsules par ms (contrôleur à nous, Jolt, Rapier) | contrôleur léger |
| `prep-physique-determinisme` | hash par pas, x86-64 et arm64, avec et sans identité entre architectures | coût du niveau 2 |
| `prep-physique-retour` | coût d'une photo, d'une restauration, d'une resimulation de 6 pas ; 100 à 10 000 corps actifs | limite d'îlots |
| `prep-physique-sommeil` | coût d'un monde endormi de 1 M de corps, à chaque étage | D16 |
| `prep-physique-continu` | détection continue à 60 et 120 Hz | réglage par défaut |
| `prep-physique-vehicules` | stabilité à haute vitesse, temps par véhicule, sous-pas | module véhicule |
| `prep-physique-effets-gpu` | tissu, débris, fluides : GPU contre processeur ; avec et sans relecture | partage jeu et effets |
| `prep-physique-destruction` | morceaux par ms, mur de 1 000 morceaux | budget de débris |

## 10. Questions pour le mainteneur (la recommandation en premier)

1. **Ajouter Box3D 0.1 et la voie en Rust sûr au banc de P5 ?** (a) **Oui, Box3D, Rapier et
   Jolt, PhysX en repère** (recommandé : Box3D est une nouveauté de juillet 2026 qui peut changer le
   choix et épargner la frontière) ; (b) seulement Jolt, PhysX et Rapier, comme le brief ; (c)
   seulement Jolt.
2. **Le pas de physique par défaut ?** (a) **un pas par image à 120 Hz, un sous-pas, sous-pas par
   îlot** (recommandé) ; (b) deux sous-pas partout ; (c) pas variable.
3. **La physique de jeu sur carte graphique ?** (a) **non, processeur pour le jeu, GPU pour les
   effets seulement** (recommandé) ; (b) GPU rigide quand CUDA existe ; (c) tout sur GPU.
4. **Le niveau de déterminisme par défaut ?** (a) **même binaire, même machine, identité entre
   architectures en option** (recommandé, aligné sur DEC-172 ; coût annoncé par Jolt : environ
   8 %, à mesurer) ; (b) identité partout.
5. **Les brevets ?** (a) **le conseil de DEC-172 relit les quatre brevets de 3 avant le design de
   P5, et on n'emploie pas l'AVBD pour le rigide d'ici là** (recommandé) ; (b) on les ignore.
6. **La destruction ?** (a) **un module « destruction » : préfracturée plus fracture limitée à
   l'exécution** (recommandé) ; (b) préfracturée seulement ; (c) voxels à la Teardown (moteur à part,
   hors du plan).
7. **Le contrôleur de personnage ?** (a) **le nôtre, léger, en Rust, sur la couche de requêtes**
   (recommandé) ; (b) celui de Jolt (`CharacterVirtual`) enveloppé ; (c) les deux, le nôtre pour
   la foule.
8. **Les véhicules : un module qui existe dès P5 ou plus tard ?** (a) **module livré en P5 avec un
   banc, éteint par défaut** (recommandé, DEC-101 et DEC-142) ; (b) plus tard.
9. **La position de la physique dans un monde en `f64` ?** (a) **origine locale par cellule, `f32`
   dans la cellule** (recommandé) ; (b) mode double de la bibliothèque partout.
10. **Havok ?** (a) **comparaison seulement, jamais dans le moteur** (recommandé : fermé et payant,
    DEC-134) ; (b) l'ajouter au banc.

## 11. Ce qui n'est pas vérifié

- **Aucun chiffre de ce document n'est une mesure de notre moteur.** Tous viennent d'autrui, avec
  leur matériel quand il est connu ; le banc du plugin Rapier (2026-08-08) ne donne **aucun
  matériel** ni nombre de corps, et passe par Godot.
- **Le texte de « Jolt Physics Multicore Scaling »** date de 2022 (mis à jour en 2023) et compare
  PhysX 4.1, Jolt 1.1.0 et Bullet 3.21 : trois versions dépassées.
- **Les graphiques de Jolt** ont été lus sur des images : les valeurs lues sont celles du texte
  (4,9 fois à 8 fils ; 5,7 à 16 ; 27 % de perte de CCX), pas des valeurs de tableau.
- **Les brevets** : statut, échéance et résumé sont ceux de Google Patents, que le site dit n'être
  pas des conclusions juridiques ; les revendications 1 de trois de ces brevets sont lues
  depuis le 2026-12-18 (partie 6, 6.2) ; celle de US 11 256 835 ne l'est pas. L'absence de brevet pour le Soft Step, pour VBD,
  pour la destruction et pour les véhicules vient de recherches **négatives**, pas d'une
  vérification dans une base de brevets.
- **La licence de Box2D, de MuJoCo, de Bepu** : de mémoire. **La licence de Blast** : non confirmée.
  **La licence des ponts `joltc-sys` et `rolt`** : non lue (l'interface n'affichait aucune licence).
- **Les notes de version de Jolt** n'ont pas de dates dans le fichier ; les dates viennent de l'API
  de GitHub. La phrase « 5.7 retire `mDeterministicSimulation` » vient des notes ; je n'ai pas
  vérifié le comportement dans le code.
- **PhysX 5.9.1** : le numéro vient d'une étiquette de version (`110.3-omni-and-physx-5.9.1`) ; je
  n'ai pas lu ses notes. Je n'ai pas trouvé de banc public récent (2026) de PhysX 5 contre Jolt.
- **Box3D** : version 0.1, date exacte non lue ; la licence est lue sur le dépôt (MIT). Sa
  promesse de déterminisme entre plates-formes n'est étayée par aucune explication lue. Un port
  Rust tiers de Box3D, qui prétendrait battre Rapier 0.32 sur huit scènes sur neuf, n'a pas été
  vérifié.
- **Véhicules** : le détail du modèle de pneu de PhysX et de Jolt n'a pas été lu ; la formule de
  Pacejka est de mémoire.
- **Destruction** : le multijoueur de Teardown vient d'une source secondaire ; le matériel du banc
  de Müller (2013) n'est pas relu.
- **Rocket League** : le résumé de la présentation est de seconde main ; rien sur la prédiction des
  corps rigides n'a été lu.
- **Ragdolls appris, fluides en particules, tissu** : papiers cités par leurs résumés, aucun chiffre
  vérifié.
- **L'app de référence** : tout ce que je dis de son comportement vient de la spec du dépôt (`docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md`),
  pas d'une lecture neuve ; je n'ai rien lu de son code pour cette étude.
- **Je n'ai pas mesuré** : aucun banc, aucun build, aucun cargo.

## Sources principales

- Jolt Physics : dépôt GitHub, notes de version, documentation (jrouwe.github.io/JoltPhysics), page
  PerformanceTest, issue #1081, « Jolt Physics Multicore Scaling » (jrouwe.nl, 2022-01-22, mis à
  jour 2023-03-10) ; API publique de GitHub pour les dates des versions (consultée le 2026-11-18).
- Box2D : posts de box2d.org (2023-10 îlots ; 2024-02 Solver2D ; 2024-08 Box2D 3.0 ; 2025-04 3.1) ;
  Box3D : dépôt (MIT) et documentation du contrôleur ; article GameFromScratch du 2026-07-06.
- Rapier : dépôt, crates.io, documentation du déterminisme ; issue #910 ; blog godot.rapier.rs v0.35
  (2026-08-08).
- Avian : dépôt, crates.io. PhysX : CG Channel (2025-04-22), guide de migration 5.6, documentation
  « Vehicles ». Newton et MuJoCo : Linux Journal, PyPI, documentation MuJoCo.
- Publications : « Small Steps in Physics Simulation » (SCA 2019) ; Müller et autres (SCA 2020) ;
  « Vertex Block Descent » (SIGGRAPH 2024) ; « Augmented Vertex Block Descent » (SIGGRAPH 2025) ;
  « Real Time Dynamic Fracture with Volumetric Approximate Convex Decompositions » (SIGGRAPH 2013) ;
  GDC 2011 « Soft Constraints » (E. Catto).
- Brevets : US 10 776 532, US 11 256 835, US 10 614 541 (NVIDIA) ; US 12 412 328 (Roblox), tous via
  Google Patents.
- Havok : havok.com (tarifs). Teardown : 80.lv. Fiedler : gafferongames.com.
