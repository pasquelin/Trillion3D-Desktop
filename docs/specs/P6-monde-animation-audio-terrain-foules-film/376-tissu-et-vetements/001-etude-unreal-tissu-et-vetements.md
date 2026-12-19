# Spec — Tissu et vêtements : ce que fait l'app de référence (asset de tissu, tenue, peinture des masques, solveur, collisions, niveaux de détail, déformeur appris, cache)

| | |
|---|---|
| **Chantier** | P6 (sujet neuf, vu à la relecture de la spec 371 ; la spec 027 §3.17 ne fixe que le contrat du module `cloth`) |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-19 (DEC-069, DEC-071, DEC-142, DEC-148, DEC-323 appliquées) |
| **Modules de l'app de référence parcourus** | le greffon de tissu (ancien et nouveau asset), le greffon de tenue, l'éditeur à graphe de flux de données, les outils de peinture, le solveur de Chaos (contraintes, collisions), le cache de simulation, le générateur de données pour le déformeur appris, l'import USD |
| **Spec associée** | à écrire : `003-tissu-et-vetements-sommaire-et-validation.md` (ce dossier) |

Cette étude dit ce que voit et obtient la personne. Elle ne reprend ni code, ni nom de classe, ni nom
de variable. La trace des fichiers lus est dans `.ue-ref/lecture/tissu-et-vetements.md` (hors du dépôt).
« Unreal » nomme l'app de référence : le chiffre à battre, jamais un modèle (DEC-069, DEC-323).
Ce que je n'ai pas vu dans le source porte `[à vérifier]`. Je n'ai rien mesuré.

## 1. Périmètre

Inclus :
- l'ancien asset de tissu, posé sur une partie d'un maillage squeletté (« vêtement classique ») ;
- le nouvel asset de tissu : panneaux plats, coutures, graphe de flux de données ;
- l'asset de tenue : plusieurs vêtements, plusieurs tailles de corps ;
- la peinture des masques : distance maximale, arrière-butée, raideurs, couches ;
- le solveur : pas, itérations, sous-pas, contraintes, vent, gravité, amortissement, inertie ;
- les collisions : corps, soi-même, autres vêtements, monde ;
- les niveaux de détail et le passage entre eux ;
- le déformeur appris pour le tissu et son générateur de données ;
- le cache de simulation et le séquenceur ;
- le coût, le fil d'exécution, la mémoire, les valeurs par défaut.

Exclu (renvoyé ailleurs) :
- le contrat du module `cloth` (effets sur la carte graphique, collisionneurs d'effets, aucun retour) : spec `027` §3.17 ;
- les champs de force et le cache de simulation du moteur : spec `027` §3.16 ;
- la peau qui déforme le maillage et la table des sommets déformés : spec `019` §3.31 ;
- les cheveux et les poils : spec `371` ;
- le registre des assets et la cuisson : spec `018` ;
- l'éclairage et les ombres du vêtement : spec `015` ;
- les cinq niveaux de rendu : spec `369` ;
- le séquenceur : spec `367` ;
- les foules : spec `373`.

## 2. Rôle du système

Le système habille un personnage animé. Le vêtement suit le corps là où il est serré. Il tombe, flotte et
glisse là où il est libre. Il ne traverse pas le corps. Il réagit au vent et aux mouvements du personnage.

La personne attend quatre choses. D'abord, un vêtement qui ressemble à celui que le styliste a dessiné.
Ensuite, un mouvement crédible sans réglage savant. Puis un coût qu'elle peut borner. Enfin, des outils
pour corriger sans quitter l'éditeur.

## 3. Vocabulaire

| Mot | Sens dans cette étude |
|---|---|
| maillage de simulation | le maillage grossier que le solveur fait bouger |
| maillage de rendu | le maillage fin que la personne voit |
| panneau | une pièce de tissu plate en deux dimensions, avant l'assemblage |
| couture | un lien entre des bords de panneaux, qui les recolle en trois dimensions |
| masque | une valeur peinte par sommet, qui dit où et combien un réglage joue |
| distance maximale | la distance qu'un point peut quitter sa position animée ; zéro veut dire « suit le corps » |
| arrière-butée | une surface fixe, juste sous le tissu, qui l'empêche d'entrer dans le corps |
| attache longue portée | une corde invisible entre un point libre et le point fixe le plus proche ; elle limite l'étirement |
| tenue | un ensemble de vêtements portés ensemble, avec une version par taille de corps |
| couche | un numéro qui range les vêtements du plus proche de la peau au plus extérieur |
| déformeur appris | un petit réseau qui rejoue en temps réel ce qu'une simulation lente a calculé |

## 4. Flux de bout en bout

### 4.1 Ancien asset de tissu (maillage squeletté)

1. La personne choisit une partie du maillage squeletté et la convertit en vêtement. L'éditeur copie
   cette partie comme maillage de simulation, puis relie chaque sommet de rendu aux triangles proches.
2. Elle peint trois masques sur le maillage : distance maximale, arrière-butée (distance), rayon
   d'arrière-butée. Les outils sont un pinceau, un dégradé, un lissage et un remplissage. Une plage de
   valeurs se règle pour la couleur de la peinture.
3. Elle règle la configuration du vêtement : masse, raideurs, collision, vent, gravité, itérations.
   Une configuration partagée règle ce qui vaut pour tous les vêtements du maillage.
4. Chaque niveau de détail du maillage squeletté porte son propre vêtement. Le vêtement ne peut pas
   changer de niveau sans une transition calculée à l'avance (§6.6).
5. Elle ajoute un asset physique pour dire quelles formes du corps repoussent le tissu.

### 4.2 Nouvel asset de tissu (panneaux et graphe)

1. La personne construit le vêtement par un graphe de flux de données. Des nœuds importent un
   maillage (squeletté, statique, fichier USD, fichier d'un outil de patrons) ou le font à la main.
2. Les panneaux ont une forme plate (2D) et une forme drapée (3D). Des nœuds ajoutent des coutures,
   retournent les normales, retouchent les UV, recalculent les normales, changent la taille, fusionnent.
3. Des nœuds de sélection et de masque posent des groupes de sommets ou de faces et des cartes de poids.
   Ils se convertissent entre eux.
4. Des nœuds de configuration posent chaque réglage de la simulation (§5.3). Un nœud « simulation par
   défaut » pose un jeu cohérent. Un nœud de remplacement change un réglage pour une zone.
5. Un nœud terminal construit l'asset. Il garde le maillage de simulation (plat et drapé), le maillage
   de rendu, les masques et un graphe d'origine, pour rouvrir et corriger.
6. L'éditeur montre trois vues : le patron plat, le vêtement drapé sur le corps, le rendu. Un outil de
   peinture de poids, un outil de sélection et un outil de transfert des poids de peau complètent.
   Une barre de lecture joue une animation pour essayer la simulation dans l'éditeur.
7. L'éditeur convertit un ancien vêtement en nouvel asset. La conversion garde les masques.

### 4.3 Déformeur du maillage de rendu par le maillage de simulation

Le maillage de rendu suit le maillage de simulation. Par défaut, chaque sommet de rendu se calcule à
partir des triangles de simulation proches. Un nœud permet d'affecter des zones précises. Une carte de
poids de fusion mélange, par sommet de rendu, le résultat simulé et le résultat de peau seule. Une
transition douce évite une marche visible entre la partie simulée et la partie fixe.

### 4.4 Tenue (plusieurs vêtements, plusieurs tailles)

1. La personne assemble une tenue à partir de plusieurs assets de tissu. Chacun est une « pièce ».
2. Elle donne les corps de référence, un par taille (par exemple trois tailles). La tenue se redimensionne
   d'une taille à l'autre par une interpolation à base de points de contrôle répartis sur le corps
   (1500 par défaut ; plus de points améliorent le résultat et alourdissent l'asset).
3. Elle fusionne des tenues, ou en filtre une taille. Un nœud terminal produit l'asset de tenue.
4. L'asset de tenue se convertit en maillage squeletté pour les cas sans simulation.
5. Le redimensionnement se fait à la construction, pas en jeu. En jeu, la tenue choisit une taille
   nommée parmi celles qui existent.

### 4.5 En jeu, une image

1. Le composant de tissu reçoit la pose du squelette. Il peut prendre la pose d'un composant parent
   (par défaut oui), ou copier la simulation d'un autre composant « chef » (même maillage obligatoire).
2. La simulation démarre après l'animation, sur une tâche à haute priorité. Le jeu attend le résultat en
   fin d'image, ou plus tôt si le composant le demande.
3. Le solveur découpe le pas en sous-pas, puis fait des itérations de contraintes par sous-pas.
4. Les positions simulées reviennent au composant. Le maillage de rendu se déforme. Le rendu lit les
   positions de l'image précédente ou de l'image courante selon l'ordre des tâches `[à vérifier]`.
5. Une valeur de mélange du composant choisit « tout simulé » (1) ou « tout peau » (0).

### 4.6 Cache et séquenceur

- Un enregistreur sauve, à chaque image, la position et la vitesse de chaque particule, plus la
  transformation de référence. La lecture réécrit ces valeurs avant le solveur.
- Le séquenceur anime le mélange, l'activation, la suspension, la téléportation et la remise à zéro.
- Un nœud du graphe importe une image d'un cache comme forme drapée d'un vêtement.
- Le rendu de film remplace le nombre de sous-pas par un multiple, le temps du rendu (§6.8).

### 4.7 Déformeur appris

1. La personne choisit un maillage, un asset de tissu et une animation.
2. Le générateur simule le vêtement image par image sur l'animation entière. Il écrit un cache de
   géométrie. Il simule en parallèle sur plusieurs fils, si on le demande.
3. Un modèle d'apprentissage du cadre de déformation apprend la différence entre la peau seule et le
   résultat simulé. Le modèle « voisins les plus proches » garde une base de composantes principales
   (128 par défaut) et un jeu de poses de référence.
4. En jeu, le déformeur applique la correction sur la carte graphique. Il remplace la simulation pour
   le niveau de détail le plus lointain `[à vérifier]`.
5. Le modèle « voisins les plus proches » est déclaré obsolète dans sa description. Un autre modèle le
   remplace `[à vérifier : le remplaçant n'est pas dans l'arbre lu]`. Le générateur est expérimental.

## 5. Entrées, sorties, interfaces

### 5.1 Entrées

| Entrée | Forme | Remarque |
|---|---|---|
| maillage de simulation | sommets, triangles ; en 2D et en 3D pour le nouvel asset | triangles seulement |
| maillage de rendu | sommets, UV, poids de peau | un par niveau de détail |
| masques | une valeur flottante par sommet | distance maximale, arrière-butée, raideurs, épaisseur, couche entière |
| sélections | groupes nommés de sommets, de faces, de coutures | |
| coutures | liste de paires de bords | pour fermer les panneaux |
| corps de collision | asset physique : sphères, capsules, boîtes, convexes | un composant externe peut en ajouter |
| vent | une vitesse de vent par composant | lue du monde, une seule valeur par composant `[à vérifier]` |
| animation | pose du squelette | transformations de la racine pour l'inertie |
| fichiers | USD, outils de patrons, maillage squeletté, maillage statique | |

### 5.2 Sorties

| Sortie | Forme |
|---|---|
| positions simulées | une position et une normale par sommet de simulation, par image |
| maillage de rendu déformé | positions, normales, tangentes, remélange avec la peau |
| limites | boîte englobante calculée sur la simulation |
| cache | un fichier par composant, position et vitesse par particule |

### 5.3 Réglages exposés à la personne

Ancien asset (par vêtement) et nouveau (un nœud par famille) ont presque les mêmes réglages :

- solveur : itérations, itérations maximales, sous-pas, sous-pas dynamiques par durée, sous-pas de
  collision contre soi ;
- masse : par particule, totale, ou par densité ; masse minimale par particule ;
- étirement : raideur par arête, raideur d'aire ; en mode anisotrope, raideur dans trois directions
  (chaîne, trame, biais) ;
- flexion : raideur, flambage (rapport et raideur), angle de repos, rapport de planéité ; contraintes
  par charnière, par ressort ou par élément ;
- attache longue portée : raideur, échelle, distance géodésique ou euclidienne ;
- distance maximale, arrière-butée (distance et rayon), pilote d'animation (raideur, amortissement) ;
- collision : épaisseur, frottement, formes simples (en plan), formes complexes, maillage de peau du
  corps, détection continue ;
- collision contre soi : épaisseur, raideur, frottement, anneau de voisins ignorés, couches, faces
  exclues, résolution d'intersection (minimisation de contour, analyse globale) ;
- vent : traînée, portance, densité du fluide, turbulence, côté extérieur et côté intérieur séparés ;
  eau (densité du tissu et de l'eau) ; pression ;
- gravité : échelle ou remplacement ;
- amortissement global et local ; échelle de vitesse linéaire et angulaire, bornes de vitesse et
  d'accélération, force fictive ;
- ressorts entre sommets ou entre un sommet et une face ; cibles de morphe de simulation ;
- plusieurs résolutions : un niveau grossier pilote un niveau fin.

Composant, par instance : mélange, activation, suspension, téléportation, remise à zéro, collision avec le
monde, échelle de géométrie, seuils de téléportation (distance, rotation), attente du résultat en cours
de tick, simulation dans l'éditeur, composant chef, échelle de distance maximale.

### 5.4 Valeurs par défaut lues dans le source

Unités : centimètres, secondes, pas de simulation à 60 images par seconde. Calculs en simple précision.
La source de chaque valeur est « code » : aucun fichier de configuration du moteur ne les pose
(`[à vérifier]` pour les fichiers d'un projet).

| Réglage | Défaut | Remarque |
|---|---|---|
| itérations par pas de 1/60 s | 1 | proportionnelles au pas (§6.2) |
| itérations maximales | 10 (ancien), 6 (nouveau nœud) | deux défauts pour une même idée |
| sous-pas | 1 | |
| pas maximal de la physique | 1/30 s | réglage du projet |
| lissage du pas | décroissance 0,1 (ancien), 0,03 (nouveau) | |
| téléportation par une image longue | pas de l'image > 1,5 fois le pas maximal | donc plus de 0,05 s |
| seuil de distance de téléportation | 300 cm | |
| seuil de rotation de téléportation | 0 degré (éteint) | |
| gravité | 980,665 cm/s² vers le bas | |
| masse | densité 0,35 ; masse par particule 0,00015 ; masse totale 0,5 ; masse minimale 0,0001 | unités `[à vérifier]` |
| raideur d'arête, de flexion, d'aire (PBD) | 1 | sans unité, de 0 à 1 |
| raideur d'étirement, de flexion (XPBD) | 100 | par direction |
| flambage (XPBD) | rapport 0,5 ; raideur 50 | |
| attache longue portée | raideur 1, échelle 1, distance géodésique oui | |
| distance maximale, arrière-butée | plage de masque 0 à 100 | zéro = fixe |
| épaisseur de collision | 1 cm | |
| frottement | 0,8 | |
| collision contre soi | éteinte (ancien) ; épaisseur 2 (ancien), 0,5 (nouveau) ; raideur 0,5 ; anneau ignoré 5 | |
| intersections contre soi | éteintes (ancien) ; actives dans un nœud du nouveau | |
| traînée et portance | 0,035 (bas de plage) ; 1 (haut de plage) | |
| densité du fluide | 1,225 | |
| turbulence | rapport 1 | |
| amortissement global | 0,01 | |
| échelle de vitesse linéaire et angulaire | 0,75 | |
| vitesse linéaire maximale | 1000 cm/s | bornes éteintes par défaut |
| accélération linéaire maximale | 60 000 | |
| vitesse angulaire maximale | 200 ; accélération 12 000 | |
| rapport d'arête extrême (remise à zéro) | 5 | |
| points du redimensionnement de tenue | 1500 | |
| lot minimal parallèle | 1000 particules | |
| générateur pour l'apprentissage | pas 1/30 s, 200 pas, 1 fil | |
| composantes principales du déformeur | 128 | |
| collision du composant avec le monde | éteinte (nouveau) `[à vérifier : ancien]` | |
| mélange du composant | 1 | |
| plugin | ancien tissu : actif ; nouvel asset : éteint ; tenue : bêta et éteinte | |

## 6. Modèle d'exécution

### 6.1 Un solveur par composant

Chaque composant a son solveur. Chaque vêtement du composant est un groupe de particules de ce solveur.
Plusieurs vêtements du même composant partagent donc le solveur, le pas et la gravité.

### 6.2 Pas, sous-pas, itérations

Le pas de l'image est plafonné par le pas maximal de la physique et lissé par une décroissance. Il se
découpe en sous-pas, fixes ou dynamiques selon une durée. Le nombre d'itérations vaut le nombre réglé,
multiplié par la fréquence 60 Hz et par le pas du sous-pas, arrondi et borné entre un et le maximum.
Une image plus courte fait moins d'itérations ; une image plus longue en fait plus. Une raideur sans
unité (PBD) dépend donc de la cadence. Le mode XPBD donne une raideur physique, indépendante du pas.
Le défaut du nœud d'étirement reste PBD.

### 6.3 Algorithme

La simulation est à base de positions : chaque contrainte déplace des points l'une après l'autre
(Gauss-Seidel). Les contraintes sont : arêtes, flexion, aire, volume, longue portée, distance maximale,
arrière-butée, pilote d'animation, ressorts, collisions. Le solveur ne résout pas un système linéaire par
défaut ; des chemins existent pour les systèmes de forces `[à vérifier]`.

### 6.4 Fil d'exécution

- Les vêtements d'un composant se mettent à jour en parallèle entre eux quand le total dépasse 1000
  particules. Dans un vêtement, les contraintes restent en séquence.
- Le composant lance la tâche de simulation après l'animation. Le jeu attend la fin à un point fixe de
  l'image. Un réglage force l'attente plus tôt.
- L'initialisation du composant peut se faire sur une tâche à part. Elle est éteinte par défaut ; quand
  elle est active, le jeu l'attend par défaut.
- Une instruction vectorielle d'un seul fabricant accélère la transformation des positions.

### 6.5 Inertie et téléportation

Le solveur travaille dans l'espace du composant. Il envoie au tissu une part du mouvement de la racine
(0,75 par défaut), pas tout. Le reste est une force fictive (centrifuge). Une borne de vitesse et
d'accélération se règle. Une téléportation, une remise à zéro ou une image trop longue remet les
positions à la pose animée. Une vérification détecte les valeurs non finies et remet à zéro.

### 6.6 Niveaux de détail

- Chaque niveau du maillage squeletté a son maillage de simulation, ses masques et sa configuration.
- Le niveau du vêtement suit le niveau de rendu du maillage. Le solveur ne change pas de niveau seul.
- Au passage, le vêtement saute à la pose du nouveau niveau, calculée par un lien de peau entre les deux
  maillages, gardé en cache. Si la simulation est suspendue, le vêtement se remet à zéro au lieu de
  faire cette transition.
- Une option du nouvel asset fait piloter un niveau fin par un niveau grossier simulé, avec une raideur
  de rappel.
- Le composant du nouvel asset a une valeur de niveau minimal. Sous ce niveau, aucune simulation.

### 6.7 Plusieurs vêtements

- Les vêtements d'un composant ne se pénètrent pas grâce aux couches : un numéro par face. Une face à
  la couche supérieure reste du côté extérieur d'une face de couche inférieure. Une face sans couche
  (valeur -1) se heurte normalement.
- Une tenue se simule dans un seul solveur. Les couches se règlent dans le graphe de chaque pièce.
- Un composant esclave copie la simulation d'un chef. Il faut le même maillage.

### 6.8 Rendu de film

Le rendu de film multiplie les sous-pas par le nombre d'échantillons temporels, pour que la
simulation suive les images floues. Il parcourt tous les acteurs du monde à chaque image pour le faire.

## 7. Mémoire

- Les particules du solveur sont en simple précision. Chaque particule garde position, vitesse, position
  précédente, masse inverse et plusieurs listes de contraintes `[à vérifier : taille exacte]`.
- Le lien du maillage de rendu au maillage de simulation coûte, par sommet de rendu et par niveau,
  trois vecteurs de quatre valeurs, quatre indices courts et un poids : environ 60 octets
  `[à vérifier : taille exacte avec remplissage]`.
- Le cache enregistre sept valeurs flottantes par particule et par image, plus les transformations.
- La tenue garde, par taille, les points de redimensionnement (1500 par défaut) et ses données de
  corps.
- Les données de rendu du nouvel asset passent par le cache de données dérivées ; la clef mêle les
  limites de peau et les niveaux de détail.
- Aucun budget de particules par scène ne s'impose ; `[à vérifier : aucune borne vue]`.

## 8. Invariants

- Un vêtement a un maillage de simulation et un maillage de rendu.
- Un point de distance maximale nulle suit toujours l'animation.
- Un composant chef et ses suiveurs ont le même maillage.
- Une tenue garde une pièce par taille avec le même vêtement dans chaque taille.
- Une tenue de plusieurs tailles est un seul asset ; deux garde-robes différentes sont deux assets.
- La simulation ne renvoie rien à la physique du jeu : le tissu ne pousse pas le corps.

## 9. Cas limites et pièges

| # | Cas | Ce qui arrive |
|---|---|---|
| CL-1 | image très longue (chargement, pause) | pas plafonné, puis téléportation si l'image dure plus de 0,05 s |
| CL-2 | personnage qui se téléporte de plus de 300 cm | téléportation ; le seuil de rotation est éteint par défaut |
| CL-3 | tissu sans distance maximale | tout le vêtement tombe ; l'arrière-butée seul n'empêche pas la dérive |
| CL-4 | arête étirée au-delà de cinq fois | remise à zéro du vêtement |
| CL-5 | valeur non finie dans la simulation | remise à zéro si la vérification est active |
| CL-6 | collision avec le monde et beaucoup de formes | une limite de formes simples (16 capsules, 32 plans par convexe) est écrite dans l'aide du composant `[à vérifier : toujours vraie]` |
| CL-7 | changement de niveau pendant la simulation | saut de pose contrôlé par le lien de peau |
| CL-8 | cadence variable | raideur PBD variable (§6.2) |
| CL-9 | vêtement sans corps de collision | traverse le corps ; l'arrière-butée peut le rattraper |
| CL-10 | changement de maillage du corps | les liens de rendu et les masques ne suivent pas ; la tenue se redimensionne seulement parmi les tailles construites |
| CL-11 | échelle de géométrie différente de 1 | la collision et le maillage changent ; les distances (maximale) non |
| CL-12 | pression et eau | la pression exige un maillage fermé `[à vérifier]` |

## 10. Coûts observés

Aucune mesure faite chez nous sur ce système. Constats de lecture :

- Un solveur, une tâche de simulation et une attente par composant : le coût croît avec le nombre de
  personnages habillés, pas seulement avec leurs particules.
- Le parallélisme est entre vêtements (lot de 1000 particules au moins), jamais dans un vêtement.
- Les itérations suivent le pas : une image lente fait plus de travail (jusqu'à 10 itérations).
- La résolution des intersections contre soi, la minimisation de contour après le pas et la détection
  continue sont décrites « chères » dans l'aide du réglage.
- La transformation des positions simulées utilise une instruction vectorielle propre à un fabricant.
- Aucun chiffre publié ne figure dans l'arbre lu. Le banc `bench/tissu-face-a-unreal` le mesurera.

## 11. Défauts identifiés

| # | Défaut | Mécanisme et coût | D# |
|---|---|---|---|
| TIS-F1 | Trois systèmes de tissu en parallèle | ancien vêtement, nouvel asset, tenue ; deux évolutions de solveur ; un module de l'ancien fabricant ; des champs obsolètes dans chaque configuration ; une conversion à la main | D10 ; hors liste (dette) |
| TIS-F2 | Solveur sur le processeur central, un par composant | chaque personnage lance sa tâche, son attente et sa copie des positions ; aucune simulation sur la carte graphique | D2, D7 |
| TIS-F3 | Contraintes en séquence dans un vêtement | seul le parallélisme entre vêtements existe ; un vêtement dense reste sur un seul cœur | D2 |
| TIS-F4 | Raideur liée à la cadence | PBD par défaut ; itérations proportionnelles au pas ; deux machines donnent deux drapés | D15 ; hors liste (déterminisme) |
| TIS-F5 | Le tissu travaille quand rien ne change | je n'ai pas vu de mise en veille d'un vêtement immobile ou hors de la vue (hors suspension manuelle) `[à vérifier]` | D16 |
| TIS-F6 | Valeurs par défaut dispersées et contradictoires | itérations maximales 10 contre 6 ; épaisseur de collision contre soi 2 contre 0,5 ; lissage 0,1 contre 0,03 ; autant de valeurs en dur | hors liste (réglages) |
| TIS-F7 | Collision du monde limitée et éteinte | formes limitées en nombre ; éteinte par défaut ; pas de vêtement contre vêtement d'un autre personnage | hors liste (fonction) |
| TIS-F8 | Un seul vent par composant | une vitesse pour tout le vêtement ; pas de rafale sur un pan seulement `[à vérifier]` | hors liste (fonction) |
| TIS-F9 | Passage de niveau par saut calculé à l'avance | pose du nouveau niveau par un lien de peau ; saut visible possible ; coût mémoire du lien | hors liste (image) |
| TIS-F10 | Lien de rendu par sommet et par niveau | environ 60 octets par sommet de rendu ; refait pour tout changement de maillage | D10 ; hors liste (mémoire) |
| TIS-F11 | Génération du déformeur appris lente et hors ligne | une simulation entière avant l'apprentissage ; un fil par défaut ; générateur expérimental ; modèle obsolète | D10 |
| TIS-F12 | Rendu de film qui parcourt tout le monde à chaque image | recherche des composants de tissu dans tous les acteurs pour changer les sous-pas | hors liste (coût) |
| TIS-F13 | Simulation non reproductible entre machines et entre exécutions | simple précision, ordre des tâches, pas lissé ; aucune graine ; deux joueurs voient deux plis | D12 (cosmétique) |
| TIS-F14 | Peinture à deux voies | trois propriétés dans l'ancien outil ; outil à poids et graphe dans le nouveau ; deux interfaces pour la même idée | D10 ; hors liste (outils) |
| TIS-F15 | Aucune voie pour une foule | un solveur par personnage ; la foule fusionne le vêtement sur le corps et perd la simulation `[à vérifier]` | D2 ; hors liste (échelle) |
| TIS-F16 | Redimensionnement par tailles figées | des points de contrôle par taille, cuits ; pas de taille continue | hors liste (fonction) |

## 12. Comportements discutables à ne pas reproduire

- Un vêtement dont le niveau de détail dépend de la découpe du maillage squeletté.
- Une raideur sans unité qui change avec la cadence.
- Le défaut en PBD quand l'XPBD donne des unités physiques.
- Une même valeur par défaut en deux nombres selon l'ancien ou le nouveau système.
- Un module du solveur qui reste dans l'arbre « pour compatibilité ».
- Une téléportation décidée par une durée d'image : un pic de charge défait le drapé.
- Un composant par vêtement et un solveur par composant : le coût suit le nombre de personnages.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- Le patron plat, la couture et le drapé en trois dimensions : le tissu se pense comme un styliste.
- Une anisotropie réelle : chaîne, trame et biais ont chacun leur raideur.
- Une carte de poids de fusion qui mélange simulation et peau, avec une transition douce.
- Un remplacement de réglage pour une zone seulement.
- Des couches qui ordonnent les vêtements, sans croiser les pièces.
- Une tenue qui se redimensionne d'une taille à l'autre à la construction.
- Une peinture de masques avec lissage, dégradé et remplissage, et une vue du résultat.
- Une borne de vitesse et d'accélération, et une force fictive réglable.
- Un cache de particules joué avant le solveur, et des paramètres animables dans le séquenceur.
- Un moyen de changer n'importe quel réglage en jeu, par nom et par niveau.
- Une remise à zéro automatique sur valeur non finie ou arête extrême.
- Une trentaine de vues de diagnostic : arrière-butée, distance maximale, vent, contraintes,
  épaisseurs, collisions, remise à zéro.
- Une conversion de l'ancien vêtement vers le nouvel asset.
- Un lien de rendu à simulation par triangles qui permet un maillage de rendu bien plus fin que celui
  de simulation.

## 14. Exigences et questions pour la spec

### Exigences

| # | Exigence |
|---|---|
| EX-1 | Proposition : un seul asset de tissu, avec patron plat, coutures et graphe, et un seul chemin d'import de l'ancien format |
| EX-2 | Proposition : un vêtement simulé sur la carte graphique, sans copie vers le processeur, pour toute la scène en un passage (lien : `027` §3.17, `019` §3.31) |
| EX-3 | Proposition : raideurs physiques (unités), indépendantes de la cadence ; pas fixe et sous-pas bornés |
| EX-4 | Proposition : une simulation reproductible à entrées et machine égales ; la graine se règle |
| EX-5 | Proposition : un vêtement immobile et hors de la vue ne coûte rien (D16) |
| EX-6 | Proposition : un seul jeu de valeurs par défaut, écrit une fois, et réglable par projet et par vêtement |
| EX-7 | Proposition : les masques se peignent dans l'éditeur et se cuisent ; les liens de rendu se recalculent à la cuisson (lien : `018`) |
| EX-8 | Proposition : niveaux de détail continus sans saut de pose ; le niveau se choisit par taille à l'écran |
| EX-9 | Proposition : collisions du corps par formes simples, avec un maillage de peau en option ; collision du monde réglable |
| EX-10 | Proposition : vêtements en couches avec un ordre explicite et une collision de couches bornée |
| EX-11 | Proposition : vent lu dans un champ de la scène, avec turbulence ; pas un vecteur unique (lien : `027` §3.16) |
| EX-12 | Proposition : tenue à tailles multiples et redimensionnement fait à la cuisson ; à peser : taille continue |
| EX-13 | Proposition : cache de tissu joué par le séquenceur, lu avant le solveur (lien : `367`) |
| EX-14 | À peser : un déformeur appris pour les niveaux lointains, avec un générateur en Rust ; le déformeur seul n'a de sens que si la simulation lointaine est trop chère |
| EX-15 | Proposition : tout réglage et toute action sont pilotables et réglables par nom, avec une réponse structurée |
| EX-16 | Proposition : un chemin de foule pour le tissu : simulation simplifiée ou cuite, jamais un solveur par personnage (lien : `373`) |
| EX-17 | Proposition : une vue de diagnostic par famille de contrainte, aussi riche que celle d'Unreal |
| EX-18 | À peser : la simulation de tissu peut servir aux rideaux, aux drapeaux et à la végétation fine |

### Questions pour la spec

| # | Question |
|---|---|
| Q-1 | Quel solveur sur la carte graphique : positions (PBD, XPBD), ou éléments finis avec un système linéaire ? |
| Q-2 | Les couches se règlent-elles par numéro de face (comme chez Unreal) ou par une distance à la peau ? |
| Q-3 | Un personnage, un solveur ; ou un solveur pour toute la scène en un passage ? |
| Q-4 | Quelle borne de particules par scène, et que devient le dépassement ? |
| Q-5 | Collision du vêtement contre le monde : en option, ou par un champ de distance de la scène ? |
| Q-6 | Faut-il conserver le déformeur appris, et à quel niveau de détail coupe-t-on la simulation ? |
| Q-7 | La tenue se redimensionne-t-elle à la cuisson sur des tailles nommées, ou continûment sur des mesures ? |
| Q-8 | Que lit un vêtement du vent : un champ 3D, ou un vecteur par composant ? |
| Q-9 | Le cache de tissu enregistre-t-il les particules (comme Unreal) ou le maillage de rendu ? |
| Q-10 | Le graphe de flux de données est-il la seule voie de construction, ou une voie directe existe-t-elle ? |

## 15. Limites de cette étude

- Je n'ai pas lu en détail le solveur de chaque contrainte : seulement ses réglages, ses défauts et ses
  commentaires.
- Je n'ai pas lu les shaders qui lisent les positions simulées, ni le rendu des vêtements.
- Je n'ai pas lu l'ordre exact des tâches de l'image : retard d'une image `[à vérifier]`.
- Je n'ai pas lu le plugin « Mutable » de vêtements personnalisables au-delà de sa liste de fichiers.
- Je n'ai pas lu le pipeline de foule des humains numériques ; je note seulement qu'il existe une
  sortie « vêtement instancié ».
- Aucune mesure d'Unreal sur notre machine.

## 16. Actions et états pilotables

Unreal expose :

| Action ou état | Canal dans l'app de référence |
|---|---|
| remettre tous les vêtements à zéro | commande de console |
| remettre un composant à zéro, le téléporter | fonction du composant (script visuel) |
| activer, suspendre la simulation | fonction du composant ; animable dans le séquenceur |
| mélange simulé et peau | propriété du composant ; animable |
| échelle de distance maximale | fonction du composant ; animable |
| remplacer la gravité | fonction de l'interacteur du composant |
| itérations, itérations maximales, sous-pas | fonction de l'interacteur |
| règle quelconque par nom et par niveau | fonction de l'interacteur (flottant, entier, vecteur, texte, valeur pondérée) |
| enregistrer, jouer un cache | outil du cache de simulation ; piste du séquenceur |
| vues de diagnostic (une trentaine) | variables de console |
| générer les données du déformeur | outil de l'éditeur |
| peinture, sélection, transfert de poids | outils de l'éditeur |
| convertir un ancien vêtement | outil de l'éditeur |

Tout passe par la console, par le script visuel ou par l'interface de l'éditeur. Aucune réponse
structurée n'existe pour un agent extérieur.
