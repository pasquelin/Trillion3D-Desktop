# Étude R&D : la physique d'un jeu à 120 images par seconde — partie 6/6
Index : [etude-physique.md](002-etudes-etude-physique.md)

## 6. Mise à jour du 2026-12-18 : ce qui a changé, brevets, ce qui bat l'app de référence

### 6.1 Ce qui a changé depuis l'étude du 2026-11-18

| Fait | Source et date | Effet sur nos choix |
|---|---|---|
| Rapier a un BVH unique pour la phase large et les requêtes ; ancien tri par balayage retiré | CHANGELOG de Rapier 0.27.0 (2025-07-24) et 0.28.0 (2025-08-08) ; parry PR 361 (2025-07-11) | La voie « arbre du moteur » est plus simple chez Rapier. Elle reste à mesurer contre notre index (5.1). |
| Rapier : îlots persistants, friction 3D simplifiée (25 % de vitesse en plus sur beaucoup de contacts), jusqu'à 2 fois plus vite en natif que la 0.23 (graphiques sans matériel ; la mesure de `glam` : MacBook Pro M4 Max) | blog Dimforge, 2026-01-09 (chiffres de l'auteur) | Le moteur en Rust sûr gagne du terrain. Argument de plus pour DEC-175 (banc d'abord). |
| Rapier passe de `nalgebra` à `glam` (0.32) | même blog | Nos maths viennent de `t3dd_math` seul : une conversion à la frontière **[inférence]**. |
| Démonstration GPU de Rapier : 93 000 corps et 120 000 liaisons, dans un navigateur | même blog (matériel non donné) | Sans effet sur la physique de jeu (DEC-174). Utile pour les effets. |
| Box2D 3.1 : identité entre plates-formes, capteurs refaits, matériaux de surface, rappels de combinaison, « pas de déterminisme de retour en arrière » | box2d.org, 2025-04-19 ; FAQ | Preuve que l'identité seule ne suffit pas au rejeu : l'état doit être dans la photo (5.2). |
| Bevy 0.17 sépare messages (tampon) et événements (observateurs) | notes de version, 2025-09-30 | Même découpage que notre anneau de files et nos réactions (5.2). |
| PhysX : les en-têtes de 2026 portent `SPDX-License-Identifier: Apache-2.0` ; les anciens textes disent BSD-3 | en-têtes du matériau, du combinateur de matériaux et du système de requêtes du dépôt NVIDIA-Omniverse/PhysX, lus le 2026-12-18 | Les deux licences sont dans la liste blanche (DEC-061). Le texte du fichier `LICENSE` reste à relire **[non vérifié]**. |
| Unity : matériau de surface 2D de bas niveau avec règle et priorité (Unity 6.3) | documentation Unity 6000.3 | Même idée que la priorité de Rapier : un seul mode ne suffit pas. |
| H-PLOC : construction de BVH sur GPU jusqu'à 4,4 fois plus rapide que PLOC++ | HPG 2024, ACM, 2024-07-17 | Utile pour la physique d'effets sur GPU ; jamais pour le jeu (DEC-174). |

**Ce que cette passe n'a pas couvert.** Les présentations GDC 2025 et 2026, SIGGRAPH 2025 et 2026 (hors AVBD, déjà dans 2.2), l'état de Havok, Bepu 2.5, les progrès de Box3D après la 0.1, les jeux sortis en 2025 et 2026 et leurs choix de physique. Aucune recherche n'a eu lieu sur ces points : **non prouvé**. Ils restent au budget de l'étude suivante.

### 6.2 Brevets : revendication 1 lue

Statut et dates comme dans la partie 4. Ce n'est pas un avis juridique.

| Brevet | Revendication 1 (résumée, texte de l'office américain) | Lien avec notre plan |
|---|---|---|
| US 10 776 532 B2, NVIDIA (déposé 2013-02-22, accordé 2020-09-15) | Support lisible par machine ; méthode pour des problèmes de complémentarité linéaire. Masses efficaces modifiées pour des contacts. Chaque corps est **coupé en sous-corps** de mêmes étendue, centre de masse et vitesses initiales, et **sa masse totale est divisée par le nombre de contacts** qui l'affectent. Vitesses relatives ; corrections d'impulsion ; impulsions appliquées avec les masses d'origine. **[source : USPTO, PDF 10776532]** | Le solveur à coloration de graphe de Box2D et Jolt ne coupe pas la masse par contact **[inférence]**. Une voie « Jacobi parallèle sur GPU » le ferait : à éviter sans lecture du conseil. |
| US 11 256 835 B2, NVIDIA (suite de la demande 13/774 906, famille de 10 614 257 B2) | Revendication 1 **non lue** ; la page de l'office n'en a rendu que la description. | **Non prouvé.** Même famille que le brevet ci-dessus (Tonge, Benevolenski, Voroshilov). |
| US 10 614 541 B2, NVIDIA (déposé 2017-06-29, accordé 2020-04-07) | Méthode de répartition de tâches sur un pipeline rigide multiprocesseur : un premier sous-ensemble comprend au moins **la phase étroite ou le solveur de contraintes** ; un second comprend au moins **génération d'îlots, filtrage de paires, déclencheurs ou contacts modifiables** ; exécution de l'application selon cette répartition ; image sortie. **[source : USPTO, PDF 10614541]** | Notre répartition (DEC-174) met **tout** le jeu sur le processeur. Le risque existe si un solveur d'effets sur GPU (phase étroite ou solveur) tourne dans le même pipeline que des îlots et des filtres sur le processeur **[inférence]**. Le texte imprimé de l'étape d'attribution semble inverser processeur et GPU : **[non vérifié]**, lire le texte officiel. |
| US 12 412 328 B2, Roblox (déposé 2023-07-31, accordé 2025-09-09) | Méthode pour afficher un corps rigide : modèle ; état (position, vitesse) ; contraintes ; **une jacobienne et une hessienne par contrainte** ; **solveur primal en deux étapes** : première étape = position et vitesse mises à jour, seconde = positions des contraintes ; affichage. **[source : USPTO, PDF 12412328]** | Pas d'AVBD pour le rigide (DEC-176). Le Soft Step de Box2D n'utilise ni hessienne ni minimisation d'énergie **[inférence]**. |
| US 20260017863 A1, Roblox | Suite de la précédente, publiée le 2026-01-15 (déposée 2025-08-11). Revendications **non lues**. | La famille s'étend : à suivre par le conseil. |
| US 12 073 511 B2 et US 11 769 297 B2, Roblox (« Simulation of rigid bodies ») | Résumés seulement ; revendications **non lues**. | **Non prouvé.** |

**Q-6, Q-8, Q-13.** Aucune recherche de brevet n'a visé l'index spatial, les événements de contact ni les matériaux. **Non prouvé** : l'absence de brevet n'est pas établie. À ajouter à la liste du conseil de DEC-176 avant le design de P5.

### 6.3 Les cinq techniques qui battent l'app de référence

| # | Technique | Preuve publiée | Ce que fait l'app de référence | Mesure qui le montre |
|---|---|---|---|---|
| 1 | **Index de requêtes en instantané versionné**, mis à jour par les seuls corps actifs, statique par cellule (5.1) | Verrous : 500 µs contre 10 µs par fil (Jolt, PS5, GDC 2022) ; fusion par blocs (PhysX) | Recopie la partie dynamique à chaque cycle, même au repos ; installe sous verrou en écriture (PHY-F7) | µs par pas à 0 corps actif ; ns par rayon à 1 et N cœurs |
| 2 | **Événements en tableaux triés + ensemble de paires dans la photo** (5.2) | Box2D v3 : rappels retirés, tableaux après le pas, tri déterministe (2024-08-27) ; état par différence (Unity Physics) | Tables allouées à chaque image ; course sur objet détruit ; ordre non garanti (PHY-F10, PHY-F12) | hash des événements identique à 1 à 64 fils et sur deux architectures ; 0 allocation |
| 3 | **Table de matériaux à poids, zones de surface cuites, sommeil en secondes** (5.3) | Roblox (poids), Box2D (matériau par segment), Rapier (priorité) | Masque à 8 couleurs ; 30 types de surface ; sommeil en pas avec deux jeux de défauts (PHY-F29) ; table recopiée à chaque image (PHY-F15) | temps de sommeil égal à 30 et 120 Hz ; points de zone lus par ms |
| 4 | **Îlots persistants, résolution qui monte en cœurs au-delà d'un îlot** (2.5 de la partie 2) | Box2D : 0,01 ms contre 0,69 ms en moyenne sur « pyramides » (2023-10, matériel non lu) ; Rapier : îlots persistants (2026-01-09) | Un îlot entier va dans un seul groupe de résolution (PHY-F31) | temps du pas d'un tas de 10⁵ corps en un seul îlot, 1 à N cœurs |
| 5 | **Rejeu par îlot sur une photo filtrée aux corps utiles** (DEC-330, EX-32) | Jolt filtre la sauvegarde mais ne rejoue pas un îlot seul ; Box2D n'a pas le rejeu (FAQ) | Rejoue les corps désynchronisés, sans identité entre architectures garantie (PHY-F12, PHY-F13) | coût d'une photo et d'une restauration à 100 et 10 000 corps actifs |

Les sources du point 4 viennent de la partie 2, section 2.5 ; le point 5 de `001-etude-reference.md`, flux J.

### 6.4 Où cela se range dans le plan

| Chantier | Ce qui change |
|---|---|
| P1 (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) | Ressource « ensemble de paires en contact » dans la photo ; flux d'événements de contact avec capacité et compteur de pertes ; table de matériaux comme ressource versionnée. Aucun index spatial dans le monde : il vit dans la physique (précision 27 point 17). |
| P4 | Cuisson des identifiants de matériau par triangle, par cellule de champ de hauteur et par zone de surface ; cuisson des arbres statiques par cellule. |
| P5 | La porte de requêtes à structure interchangeable ; les trois bancs ci-dessous ; le design des matériaux et du flux d'événements. |
| P6, P6 | Arbres statiques par cellule ; grille triée de perception pour la foule, au-dessus de la porte. |
| P7 | Lecture des événements par curseur, par code de jeu ; commandes de matériaux. |
| P8 | Panneau de matériaux et de zones ; « pourquoi ce frottement ? » ; vue des événements. |
| P9 | Photo avec l'ensemble de paires ; clés des événements de présentation. |

### 6.5 Bancs de préparation ajoutés

| Banc | Mesure | Décide |
|---|---|---|
| `prep-physique-requetes` (étendu) | trois colonnes : arbre du moteur, BVH à nous, grille ; rayons et balayages par ms ; 1 à N cœurs ; 0 %, 1 %, 100 % de corps actifs ; 10⁵ statiques ; suite triée identique sur deux architectures | structure derrière la porte (5.1) |
| `prep-physique-evenements` | 10⁴ débuts par pas ; hash de la suite à 1, 2, 8, 64 fils ; rejeu de 6 pas ; différence triée à 10⁵ paires ; 0 allocation | forme des événements (5.2) |
| `prep-physique-materiaux` | coût par contact de la moyenne pondérée, de la racine du produit et de la table creuse ; symétrie sur 10⁶ paires ; sommeil à 30 et 120 Hz ; zones lues en lot | règle de combinaison (5.3) |

### 6.6 Ce qui n'est pas vérifié

- **Aucun chiffre de cette partie n'est une mesure de notre moteur.** Chaque chiffre vient d'un tiers. Le matériel manque pour : le BVH de Rapier (« jusqu'à 4 fois »), les 93 000 corps GPU, le crate de foule, les îlots de Box2D.
- **« Aucune mesure ne compare un BVH à nous à celui de Jolt »** : c'est une absence dans ce que j'ai trouvé, pas une preuve d'absence.
- **Le code lu** de Jolt est la branche principale du 2026-12-18 ; je n'ai pas relu les notes de la 5.7 pour les événements et les matériaux.
- **Le tri des événements de Rapier entre fils** : non documenté dans ce que j'ai lu.
- **Le sommeil de PhysX** (énergie par masse) : de mémoire, non lu. **Le sommeil de Box2D** : non lu.
- **La revendication 1 de US 11 256 835 B2** : non lue. **Les revendications de Roblox 12 073 511 et 11 769 297** : non lues. **Les brevets sur index, événements et matériaux** : non cherchés.
- **Box3D** (événements, matériaux, déterminisme) : non relu dans cette passe ; seule la partie 2.1 le décrit.
- **Le fichier `LICENSE` de PhysX** : non lu ; seuls des en-têtes l'ont été. **La licence de Box2D, de Bepu, de MuJoCo** : toujours de mémoire (partie 2.1).
- **Budget** : 21 recherches et 2 lectures de page dans cette passe. Le budget de 90 n'est pas épuisé ; ce qui reste est listé ci-dessus.

### 6.7 Questions pour le mainteneur (la recommandation en premier)

1. **Q-6 : qui lit l'index des requêtes ?** (a) **La porte unique, avec un index à nous à deux niveaux (statique par cellule, dynamique par corps actifs), arbre du moteur en repli selon le banc** (recommandé : verrous coûteux, recopie au repos de l'app de référence, ordre canonique) ; (b) l'arbre du moteur seul, sous verrou partagé ; (c) une grille partout.
2. **Q-6 : une grille pour la foule ?** (a) **Oui, module de perception de P6, cases triées, au-dessus de la porte** (recommandé : voisins dans un rayon, mise à jour O(1)) ; (b) non, tout par l'arbre.
3. **Q-8 : forme des événements ?** (a) **Tableaux triés par paire, sans rappel, ensemble de paires dans la photo, lus par curseur dans l'anneau du monde** (recommandé : Box2D v3, Unity Physics, déterminisme) ; (b) rappels comme Jolt ; (c) observateurs immédiats comme Bevy.
4. **Q-8 : le contact persistant (« reste ») ?** (a) **Éteint par défaut, activé par forme** (recommandé : volume élevé ; Box2D l'éteint depuis 3.1) ; (b) toujours actif.
5. **Q-13 : combinaison du frottement et du rebond ?** (a) **Moyenne pondérée par matériau, avec modes explicites et exceptions par paire** (recommandé : symétrique, sans table N × N) ; (b) quatre modes comme l'app de référence ; (c) racine du produit comme Jolt et Box2D.
6. **Q-13 : frottement statique et dynamique séparés ?** (a) **Un seul coefficient** (recommandé : Jolt, Box2D et Rapier n'en ont qu'un) ; (b) deux, au prix d'un solveur qui les gère (PhysX seulement).
7. **Q-13 : zones de surface ?** (a) **Carte d'identifiants cuite par cellule ou par texel, lue par requête de point** (recommandé : sans la limite de couleurs du masque) ; (b) masque de texture comme l'app de référence.
8. **Q-13 : sommeil ?** (a) **En secondes et en m/s, un seul jeu de défauts, réglable par matériau et par corps** (recommandé : même durée à 30 et 120 Hz) ; (b) en pas.
9. **Brevets de la partie 6.2 : le conseil de DEC-176 relit aussi la revendication 1 de 10 614 541 (GPU et processeur) avant le design de P5 ?** (a) **Oui** (recommandé : notre répartition d'effets s'en approche) ; (b) non.

## Sources de la partie 5 et de la partie 6

- Jolt : présentation GDC 2022-03-27 (jrouwe.nl), documentation (`ContactListener`, `ContactSettings`), gestionnaire des contraintes de contact, phase large à arbre quaternaire et test « frottement par triangle » ; module Jolt de Godot 4.7 (création de l'espace physique).
- Rapier : CHANGELOG (0.27, 0.28) ; parry PR 361 ; blog Dimforge 2026-01-09 ; guides sur les colliders, les requêtes et les événements ; docs.rs `CoefficientCombineRule`, `EventHandler`.
- Box2D : notes 3.1 et billet 2025-04-19 ; guide de migration 3.0 ; FAQ ; billets 2024-08-27 (déterminisme) et 2025-03-21 (arbre dynamique) ; code de la phase large et de l'arbre dynamique ; documentation « Shape », « World », « Events ».
- PhysX : documentation 2026-05-18 (`Scene Queries`, `PxPruningStructureType`, `PxSceneQuerySystem`, `PxCombineMode`) ; en-têtes du dépôt NVIDIA-Omniverse/PhysX.
- Unity : notes de version des exemples Unity Physics (2021-02-24), documentation Unity Physics 1.3 et 1.4, UnityCsReference, documentation Unity 7000.0 et 6000.3 ; tutoriel Moetsi.
- Bevy : migration 0.16 vers 0.17, notes de version 2025-09-30, Bevy Book.
- App de référence : documentation 5.9 (`physical materials`) et forum de la communauté (2021, 2026-02-16).
- Roblox : create.roblox.com (`PhysicalProperties`, `Materials`).
- Grilles : learn.physics-simulation.org ; docs.rs `bevy-flock-ecs` ; étude de foule de l'Université de Bohême de l'Ouest (2014-02-05) ; H-PLOC (HPG 2024, ACM, 2024-07-17).
- Brevets : texte de l'office américain (PDF 10776532, 10614541, 12412328) ; Justia ; liste de la partie 4.
