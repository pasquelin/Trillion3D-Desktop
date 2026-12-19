# Spec — Cheveux et poils : ce que fait l'app de référence (brins, cartes, maillages, attache, simulation, niveaux de détail, cuisson)

| | |
|---|---|
| **Chantier** | P6 (sujet neuf, vu à la relecture de la spec 018 ; DEC-159 le rangeait au chantier des personnages) |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-19 (DEC-069, DEC-071, DEC-142, DEC-148, DEC-159, DEC-162, DEC-323 appliquées) |
| **Modules de l'app de référence parcourus** | le greffon des cheveux (cœur, éditeur, solveur, flux de données, déformeur), le rendu des cheveux du moteur de rendu, les greffons expérimentaux du générateur de cartes, des outils de modelage et de la personnalisation |
| **Spec associée** | `003-cheveux-et-poils-sommaire-et-validation.md` (ce dossier) |

Cette étude dit ce que voit et obtient la personne. Elle ne reprend ni code, ni nom de classe, ni nom
de variable. La trace des fichiers lus est dans `.ue-ref/lecture/cheveux-et-poils.md` (hors du dépôt).
« Unreal » nomme l'app de référence : le chiffre à battre, jamais un modèle (DEC-069, DEC-323).

## 1. Périmètre

Inclus :
- l'asset de chevelure : courbes importées, groupes, guides, attributs ;
- les trois formes d'affichage : brins, cartes (bandes texturées), maillages ;
- l'attache sur un maillage animé ou sur un cache de géométrie ;
- la simulation des guides et la diffusion du mouvement aux brins rendus ;
- les niveaux de détail, manuels et automatiques ;
- le rendu des brins : visibilité, ombre propre, ombre portée, lumière du ciel, composition ;
- la chevelure animée importée (cache de chevelure) et sa piste dans le séquenceur ;
- les outils de l'éditeur : génération de cartes, textures cuites, masque de follicules, guides ;
- la cuisson : données dérivées, flux par pages, chargement en fond.

Exclu (renvoyé ailleurs) :
- le lecteur du fichier Alembic : spec `018` §3.39.1 ;
- la peau qui déforme le maillage de base : spec `019` §3.31 ;
- les collisionneurs du monde et les champs de force : spec `027` §3.16, §3.17 ;
- l'arbre des lumières et l'échantillonnage de la lumière : spec `015` ;
- l'anticrénelage temporel : spec `032` ;
- les cinq niveaux de rendu : spec `369`.

## 2. Rôle du système

Le système affiche des chevelures, des barbes, des sourcils, des cils et de la fourrure. Il part de
courbes faites dans un outil de coiffure. Il les attache à un personnage animé. Il les fait bouger
avec le vent, la gravité et les collisions. Il réduit leur coût avec la distance. Il les éclaire comme
des fibres, pas comme des surfaces.

La personne attend trois choses. D'abord, une chevelure qui ressemble à l'outil de coiffure. Ensuite,
un mouvement crédible sans réglage savant. Enfin, un coût qu'elle peut borner sur une machine modeste.

## 3. Vocabulaire

| Mot | Sens dans cette étude |
|---|---|
| brin | un cheveu, une courbe de points avec une largeur |
| guide | un brin choisi pour la simulation ; les autres brins suivent les guides |
| groupe | une partie de la chevelure avec ses propres réglages (frange, nuque, barbe) |
| carte | une bande de triangles texturée qui imite une mèche |
| maillage de cheveux | un volume de triangles texturé, pour le très loin |
| attache | le lien entre la racine d'un brin et un triangle du maillage du personnage |
| cache de chevelure | des positions de brins par image, importées d'un outil de film |
| opacité profonde | une carte d'ombre à plusieurs couches qui dit combien de cheveux la lumière traverse |
| volume de densité | une grille 3D qui compte les cheveux ; elle sert à l'ombre et à l'occlusion |

## 4. Flux de bout en bout

### 4.1 Import et préparation (éditeur)

1. La personne importe un fichier Alembic ou un format d'échange de chevelure. Une fenêtre montre
   les groupes, le nombre de brins, de guides et de points.
2. Elle règle la conversion : rotation, échelle, et guides importés ou générés. Une densité dit la
   part de brins qui deviennent des guides quand le fichier n'en a pas.
3. Le moteur construit les données dérivées : grappes de brins pour l'élimination, ordre des brins
   pour le niveau de détail, poids d'interpolation entre guides et brins. Ce calcul est long sur une
   grande chevelure ; il passe par le cache de données dérivées.
4. La personne crée un asset d'attache pour chaque couple chevelure et maillage. La construction
   projette chaque racine sur le triangle le plus proche et prépare une déformation douce par points
   de contrôle. Sans asset d'attache, la projection se fait en jeu, avec un coût visible à
   l'apparition.
5. Elle ajoute, si elle veut, des cartes et des maillages par niveau de détail. Les cartes viennent
   d'un outil externe ou du générateur expérimental (§4.5).

### 4.2 En jeu, une image

1. Le moteur choisit le niveau de détail de chaque instance : manuel, par taille à l'écran, ou
   automatique par suppression progressive de brins.
2. La peau du personnage est déformée ; les racines suivent leurs triangles.
3. Si la simulation est active, les guides avancent par sous-pas (gravité, traînée de l'air, vent,
   flexion, étirement, collisions avec des formes simples attachées au squelette, viscosité par une
   grille de vitesse).
4. Les brins rendus suivent les guides par interpolation (un ou deux guides par brin).
5. Les grappes hors de la vue sont éliminées.
6. La visibilité des brins s'écrit : par défaut, rastérisation matérielle avec plusieurs échantillons
   par pixel (huit au plus, une moyenne de 0,75 réservée en mémoire). Un rastériseur en calcul existe,
   **expérimental et éteint par défaut**.
7. L'ombre propre se calcule par carte d'opacité profonde (2048 pixels par défaut) ou par un volume
   de densité. L'occlusion du ciel et la lumière diffuse viennent du volume de densité.
8. Les échantillons de cheveux sont éclairés, puis composés sur l'image avec leur profondeur, avant ou
   après les objets transparents selon un réglage.

### 4.3 Cartes et maillages

Une chevelure peut n'avoir que des cartes. Un niveau de détail choisit, par groupe, brins, cartes ou
maillages. Huit niveaux de cartes au plus. Les cartes portent six textures au plus (profondeur,
coverage, tangente, attributs, matière, données auxiliaires). Les cartes peuvent suivre la
simulation des guides ou une déformation douce.

### 4.4 Chevelure animée importée

La personne importe un cache de chevelure : positions, et en option largeurs et couleurs, par image,
pour les brins ou les guides. Le séquenceur joue ce cache sur une piste. Un gestionnaire de flux
précharge un nombre de secondes réglable.

### 4.5 Outils de l'éditeur

- **Générateur de cartes** (expérimental) : à partir des brins, il groupe les mèches, fait la
  géométrie et cuit les textures dans un atlas. Il tourne en Python avec une bibliothèque
  d'apprentissage. Ses réglages : nombre de cartes, de triangles, de textures, de mèches folles, taille
  d'atlas, graine.
- **Textures cuites des brins** : projection des brins sur un maillage (profondeur, tangente,
  couverture, attributs) pour un maillage lointain ou une barbe peinte.
- **Masque de follicules** : une texture des racines, pour la peau sous la chevelure.
- **Guides** : génération, lissage, rééchantillonnage, attache des racines par un graphe de flux de
  données.
- **Outils de modelage** (expérimental) : chevelure vers maillage, maillages de niveaux, édition de
  cartes.
- **Personnalisation** (expérimental) : une chevelure comme pièce d'un personnage personnalisable.

### 4.6 Chemins d'erreur et chemin « rien ne change »

- Une attache faite pour un autre maillage, ou pour un autre niveau de détail du maillage, échoue ;
  la chevelure s'affiche sans attache ou ne s'affiche pas, avec un message au journal.
- Un brin avec des points invalides ou une courbe coupée lève un drapeau dans l'asset.
- Les cartes et les maillages doivent être activés au démarrage du moteur ; les activer plus tard ne
  fait rien.
- Personnage immobile, caméra immobile : l'interpolation, l'élimination, la visibilité et
  l'éclairage des cheveux se refont à chaque image.

## 5. Entrées, sorties, interfaces

| Entrée | Forme | Remarque |
|---|---|---|
| courbes | points, largeur, type de base (linéaire, Bézier, B-spline, Catmull-Rom…) | les bases non linéaires sont échantillonnées à l'import |
| attributs par courbe | coordonnée de racine, graine, longueur, identifiant de mèche (trois niveaux), identifiant de brin, poids de guides précalculés | |
| attributs par point | couleur, rugosité, occlusion, largeur | |
| guides | importés, générés, ou tirés d'os d'un maillage | |
| maillage cible | maillage à peau ou cache de géométrie, plus un niveau de détail donné | |
| asset physique | formes simples pour les collisions | |

| Sortie | Forme |
|---|---|
| images | brins composés sur l'image, profondeur et vitesse écrites selon un seuil de couverture |
| ombres | ombre des cheveux sur eux-mêmes et sur le reste ; occlusion du ciel |
| rayons | géométrie des brins dans l'arbre des rayons, en option, primitive de sphères balayées sur le matériel qui la porte |
| traceur de chemins | les brins entrent dans le rendu de référence |

Réglages exposés à la personne, par groupe : largeur, échelle à la racine et à la pointe, densité
d'ombre, échelle du rayon pour les rayons, rastérisation « stable » contre le crénelage, lumière de
la scène diffusée dans les poils courts, voxelisation, niveaux de détail (décimation de brins et de
points, seuil d'angle, taille à l'écran, épaisseur compensée), simulation (sous-pas, itérations,
gravité, traînée, vent, raideurs de flexion et d'étirement en gigapascals, frottements, viscosité,
taille de grille, rayon de collision, points par guide de 2 à 32, densité, lissage, épaisseur,
simulation locale à un os, distance de téléportation).

## 6. Modèle d'exécution

- Le fil de jeu prépare les instances. Le fil de rendu choisit le niveau de détail, lance
  l'interpolation, l'élimination et la visibilité. La simulation passe par le système de particules
  sur la carte, un composant par chevelure, ou un solveur partagé plus récent avec une borne de points
  et des distances de niveau.
- La simulation peut démarrer avec un retard de quatre images au plus.
- Les données des brins se chargent en fond ; un flux par pages de 2048 courbes existe mais est
  **éteint par défaut** et ne change qu'au redémarrage.

## 7. Mémoire

- Un point de brin rendu coûte 8 octets dans le format courant (position en demi-flottants relative
  à un décalage, coordonnée le long du brin, rayon, type) ; un format compressé de positions existe.
- Les tangentes, les attributs, les poids d'interpolation et les grappes s'ajoutent.
- La visibilité réserve une part des échantillons de l'écran ; l'opacité profonde réserve un atlas ;
  le volume de densité réserve des pages.
- Source secondaire, rapportée par l'étude de l'animation (`019`, mise à jour du 2026-12-18) :
  environ 800 Mo de mémoire de la carte pour 50 humains sur une carte de 8 Go, toutes données
  résidentes.

## 8. Invariants

- Un brin rendu suit au plus deux guides.
- Une instance est entièrement en brins, en cartes ou en maillages pour un groupe et un niveau.
- L'attache ne vaut que pour le maillage et le niveau de détail pour lesquels elle a été construite.
- La simulation n'écrit rien dans la physique du jeu.

## 9. Cas limites et pièges

| # | Cas | Ce qui arrive |
|---|---|---|
| CL-1 | changement de niveau de détail pendant un mouvement rapide | la position précédente se recopie pour éviter un saut de vitesse ; le flou de mouvement peut sauter |
| CL-2 | brins plus fins qu'un pixel | crénelage ; la rastérisation « stable » épaissit les mèches |
| CL-3 | vitesse forte | les brins s'épaississent pour réduire le scintillement de l'anticrénelage temporel |
| CL-4 | téléportation | la simulation se remet à zéro au-delà d'une distance |
| CL-5 | personnage hors de la vue | l'ombre portée peut rester, jusqu'à une distance |
| CL-6 | chevelure entre deux objets transparents | un seul ordre possible : avant ou après tous les transparents |
| CL-7 | lumière rasante sur un volume épais | l'opacité profonde déborde ; une échelle de boîte et un biais se règlent à la main |
| CL-8 | poils d'animaux | aucune voie propre : brins ou cartes, comme les cheveux |
| CL-9 | nombreuses lumières | une carte d'opacité profonde par lumière et par chevelure |
| CL-10 | changement du maillage cible | il faut refaire l'asset d'attache |

## 10. Coûts observés

Aucune mesure faite chez nous sur ce système. Chiffres publiés par d'autres, pour situer :

| Fait | Source |
|---|---|
| un moteur concurrent (Frostbite, 2019) : 10 000 brins longs, 4,7 ms de physique et 4,5 ms de rendu sur une console de 2013 en 900p | étude des ombres `025` §2.8 |
| un jeu de 2024 sur moteur id (MachineGames, 2025) : tous les cheveux en brins, environ 2 ms au pire sur console | étude des matières `015` §2.7 |
| Unreal : 800 Mo de mémoire de carte pour 50 humains | §7 |

## 11. Défauts identifiés

| # | Défaut | Mécanisme et coût | D# |
|---|---|---|---|
| CHV-F1 | Rien ne s'arrête quand rien ne bouge | interpolation, élimination, visibilité, ombre et éclairage refaits à chaque image | D16 |
| CHV-F2 | Rastérisation matérielle de segments minces par défaut | les segments plus petits qu'un pixel occupent mal le matériel ; le rastériseur en calcul reste expérimental | hors liste (débit) |
| CHV-F3 | Mémoire de visibilité par échantillons multiples | jusqu'à huit échantillons par pixel ; réserve calée sur une moyenne | D4 |
| CHV-F4 | Une carte d'opacité profonde par lumière et par chevelure | coût et mémoire croissent avec le nombre de lumières | hors liste (échelle) |
| CHV-F5 | Flux par pages éteint par défaut, figé au démarrage | toutes les données restent résidentes ; 800 Mo pour 50 humains | D13 |
| CHV-F6 | Cartes et maillages à activer au démarrage | un changement exige un redémarrage | D10 |
| CHV-F7 | Simulation par le système de particules, un système par chevelure | coût fixe par instance ; retard de démarrage ; le solveur partagé est neuf et à part | D2, D7 |
| CHV-F8 | Attache par asset séparé, liée à un maillage et à un niveau | un changement de maillage casse l'attache ; sans asset, projection coûteuse en jeu | D10 |
| CHV-F9 | Générateur de cartes en Python avec bibliothèque d'apprentissage, expérimental | dépendance lourde hors du moteur ; résultat non reproductible sans graine | D10 ; hors liste (outil hors Rust) |
| CHV-F10 | Plus de 200 variables de console pour un seul système | beaucoup de valeurs en dur derrière ; densités « arbitraires » dans les aides | hors liste (réglages) |
| CHV-F11 | Ordre fixe avec les transparents | avant ou après tous ; aucun tri par objet | hors liste (image) |
| CHV-F12 | Fourrure traitée comme des cheveux | aucun chemin pour des millions de poils courts sur un animal | hors liste (fonction) |
| CHV-F13 | Niveau de détail continu expérimental et éteint | les sauts entre niveaux restent visibles par défaut | hors liste (image) |
| CHV-F14 | Rayons sur brins par sphères balayées d'un seul fabricant | ailleurs, géométrie en boîtes, plus lente | hors liste (portée) |
| CHV-F15 | Simulation sans retour vers le réseau, mais sans graine | deux machines voient des mèches différentes | D12 (cosmétique, sans gravité) |

## 12. Comportements discutables à ne pas reproduire

- Un asset d'attache pour chaque couple chevelure et maillage.
- Des raideurs en gigapascals face à une personne qui veut « plus souple ».
- Des densités d'ombre « arbitraires » à corriger à la main.
- Un mode « forcer les cartes » qui n'affiche rien si les cartes manquent.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- Une seule chevelure porte brins, cartes et maillages, par groupe et par niveau.
- L'import garde les attributs de l'outil de coiffure et les groupes.
- Une interpolation guide vers brin simple et bornée.
- Un rendu de référence (traceur de chemins) qui voit les brins.
- Un cache de chevelure animée joué par le séquenceur.
- Des outils : cartes générées, textures cuites, masque de follicules, guides générés.
- L'élimination par grappes et une suppression progressive de brins pour le loin.

## 14. Exigences et questions pour la spec

### Exigences

| # | Exigence |
|---|---|
| EX-1 | Une chevelure = brins, cartes et maillages, par groupe et par niveau de détail, dans un seul asset |
| EX-2 | Brins rastérisés en calcul par défaut, bornés, sur toute carte qui le porte ; repli dit ailleurs |
| EX-3 | Niveau de détail continu par défaut, sans saut visible |
| EX-4 | Rien ne se recalcule quand rien ne bouge (D16) |
| EX-5 | Ombre propre indépendante du nombre de lumières |
| EX-6 | Attache recalculée à la cuisson, sans asset à part ; changement de maillage = recuisson |
| EX-7 | Simulation sur la carte en un seul passage pour toutes les chevelures, bornée en points |
| EX-8 | Flux par pages actif par défaut ; mémoire bornée par la spec `017` |
| EX-9 | Cartes générées en Rust, reproductibles, à la cuisson |
| EX-10 | Fourrure : un chemin propre pour des poils courts très nombreux |
| EX-11 | Chevelure animée importée, jouée par le séquenceur |
| EX-12 | Tout réglable, tout pilotable ; aucune valeur en dur |
| EX-13 | Rayons sur brins là où le matériel le porte ; chemin écrit pour chaque plateforme |
| EX-14 | Rendu de référence hors temps réel des brins, pour C-11 |

### Questions pour la spec

| # | Question |
|---|---|
| Q-1 | Quelle visibilité par défaut : un échantillon et un filtre, ou trois couches ? |
| Q-2 | Ombre propre : visibilité cuite, volume de densité, ou les deux ? |
| Q-3 | Simulation : quel solveur, et à quel niveau de détail la couper ? |
| Q-4 | Fourrure : coques et ailerons, ou brins courts générés ? |
| Q-5 | Cartes : générées à la cuisson par défaut, ou seulement sur demande ? |
| Q-6 | Brevets : quelle voie évite la rastérisation par tuiles et grappes de profondeur ? |

## 15. Limites de cette étude

- Les shaders de rendu des cheveux n'ont pas été lus en détail ; seuls leurs réglages et défauts.
- Le générateur de cartes n'a été lu que par ses réglages et ses dépendances.
- Aucune mesure d'Unreal sur notre machine : le banc `bench/cheveux-face-a-unreal` la fera.

## 16. Actions et états pilotables

Unreal expose : afficher ou cacher brins, cartes et maillages ; forcer les cartes ; forcer un niveau
de détail ou le niveau automatique ; remettre à zéro la simulation ; vider la liste des chevelures
chargées ; vues de diagnostic (grappes, niveaux, échantillons, mèches, attache). Tout passe par des
variables de console, sans réponse structurée.
