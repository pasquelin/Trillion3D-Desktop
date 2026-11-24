# Étude : les effets visuels d'un moteur de jeu (DEC-150)

> **Statut.** Étude de recherche et développement (DEC-140), écrite le 2026-11-18. Elle ne
> décide rien, ne contient ni design, ni spec, ni code. Elle ne verrouille rien : les
> recommandations sont à trancher par le mainteneur. Tout chiffre est celui d'une source
> nommée, avec son matériel quand la source le donne ; aucun n'est une mesure de notre moteur.
> Les brevets sont résumés d'après des textes publics et ne forment pas un avis juridique.

**Marques utilisées.** **source** : lu sur la page, la publication ou la présentation citée.
**inférence** : mon raisonnement pour notre moteur. **non vérifié** : vu dans un résumé, dans une
page qui n'a pas pu être lue, ou de mémoire.

**Limite de cette étude.** Environ 40 appels web ont abouti (28 recherches, 11 lectures de
pages) ; deux recherches ont été refusées par la limite de la session. J'ai donc arrêté les
recherches là et j'écris avec ce que j'ai. Les sujets laissés sans recherche (éclairs, distorsion
de chaleur, effets d'écran, niveaux de détail d'effets, effets en réseau) reposent sur mes
connaissances et sur les études voisines, et sont marqués **non vérifié** ou **inférence**.
Aucune requête n'a contenu le nom d'une personne ni du projet : seulement des termes techniques.

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

### 1.1 Décisions qui bornent le sujet

| Décision | Ce qu'elle impose aux effets |
|----------|------------------------------|
| DEC-148 | la machine du moment n'est jamais une référence ; aucun effet ne suppose la mémoire unifiée, un nombre de cœurs, un seul GPU |
| DEC-142 | aucun effet n'est absent parce qu'une machine ne le porte pas : tous les chemins sont écrits, le choix se fait au démarrage d'après les capacités lues, un chemin sans matériel est bloqué et visible |
| DEC-173 | un répartiteur CPU/GPU déplace le travail qui sait tourner des deux côtés ; une tâche de l'ordonnanceur peut déclarer une version GPU ; jamais de relecture d'un résultat GPU dans la même image |
| DEC-174 | physique de jeu sur processeur ; physique d'effets (tissu, cheveux, débris, fluides) sur GPU, sans retour vers le processeur, avec repli visible |
| DEC-139 | les particules ont un design (`particules.md`) dans P6b, sous une spec à écrire |
| DEC-162 | transparence sans ordre à voxels adaptatifs en chemin principal, WBOIT en repli, après le banc B7 ; FLIP écrit par nous (BSD-3) |
| DEC-162, DEC-167 | brevets des études lus par un conseil en propriété industrielle avant la sortie commerciale |
| DEC-136 | retour en arrière et réplication : le jeu garde un résultat identique pour tous ; les effets sont cosmétiques |
| DEC-101, DEC-061 | tout est un module au choix ; licences de la liste blanche seulement |

Règles déjà retenues qui touchent les effets (`docs/regles/03-techniques-de-pointe.md`) : T-RND-17
(transparence sans ordre, unifiée avec le brouillard local), T-RND-27 (décalques à grappes, un
seul empaquetage, plafond par cellule), T-PHY-9 (physique d'effets sur GPU, deux versions,
répartiteur), T-GPU et T-NON pour les familles voisines (couche GPU, déterminisme). **source**
(fichier de règles du dépôt).

### 1.2 Ce qui existe déjà et que cette étude ne refait pas

- `etude-matieres-eclairage.md` : l'OIT à extinction en voxels adaptatifs et son repli WBOIT
  (§ 2.11), les décalques à grappes (§ 2.12), le brouillard volumétrique local en froxels
  (§ 2.13). Je les prends comme acquis et j'ajoute ce que les effets en demandent.
- `etude-image-temporelle.md` : les particules sans vecteurs de mouvement posent problème à
  l'upscaler (ligne 323 de cette étude). Je précise ce qu'un effet doit écrire.
- `etude-physique.md` : destruction physique, fluides en particules (PBF, SPH, MPM) rangés en
  « effets GPU » (§ 2.8, § 2.13). Je ne refais pas la physique de destruction.
- `etude-monde-ouvert.md` : eau, océan, particules en repère monde dans un grand monde
  (origine flottante).
- `etude-usages-hors-jeu.md` : séquenceur et rendu image par image (P6e).
- `trillion3d-particules.md` : ce que fait Trillion3D, la cible de l'export web, avec ses
  limites : pools GPU, sprites, rubans, maillages, collision avec la profondeur, tri ; **pas**
  d'éclairage par les lumières de la scène, pas d'événements, pas de sous-émetteurs, pas de
  lumière émise (état lu le 2026-11-16 par cette étude de référence). **source** (étude du dépôt).

### 1.3 La question

Quelle combinaison d'effets, de formes de simulation et d'outils nous donne une image réaliste à
120 images par seconde sur toutes les plateformes, en dépassant ce que font les moteurs connus,
sans tomber dans un brevet actif, avec chaque chemin écrit même quand la machine du moment ne
peut pas le mesurer ? Et quels bancs écrire avant que `particules.md` ne se valide ?

---

## 2. Les brevets d'abord

Méthode : recherche par sujet technique dans des bases publiques, puis lecture de la page quand
elle s'ouvre. **Je n'ai lu aucune revendication en entier.** Quand je ne résume que la
description ou un résumé de page, je le dis. Pour toutes les lignes, la mention « non tranché »
signifie : à faire lire par le conseil (DEC-162, DEC-167). Les dates d'expiration données par
une base publique y sont notées « hypothèse de la base, pas une conclusion juridique ».

### 2.1 Brevets relevés

| Brevet | Titulaire | Sujet (d'après la page lue) | Dates | Lecture | Effet sur nous |
|--------|-----------|-----------------------------|-------|---------|-----------------|
| US 9,940,689 | NVIDIA | simulation GPU de fluide sur grille creuse : le CPU **prédit** les briques de la grille que le fluide occupera à l'image suivante et met à jour une table virtuelle qui associe la mémoire GPU à des ressources en tuiles, avant la simulation | déposé 2015-11-02 ; accordé 2018-04-10 ; expiration estimée 2036-03-18 (hypothèse de la base) | revendication 1 résumée par la page ; texte intégral non lu | **touche directement** une simulation de fumée sur grille creuse qui alloue ses tuiles par prédiction du processeur : non tranché |
| US 10,580,198 | NVIDIA | rendu d'un fluide sur grille creuse : repérer les briques occupées, les **trier en seaux selon la profondeur**, dessiner seau par seau, **écarter** les pixels qui ont atteint un seuil de transmittance | priorité 2015-11-16 ; accordé 2020-03-03 ; expiration estimée 2037-06-21 (hypothèse de la base) | revendication 1 résumée par la page | touche le rendu de volume creux par seaux de profondeur avec arrêt anticipé : non tranché |
| US 12,651,098 | NVIDIA | « Particle simulations with sparse volumes » ; revendique la priorité d'une provisoire « Fast Fluid Simulation with Sparse Volumes on the GPU » | non lu (la page n'a pas pu s'ouvrir) | titre et filiation seulement | fluides en particules FLIP sur volumes creux : non tranché |
| US 12,064,688 | Activision | décalques : test des projections de décalques contre des **unités spatiales de plus en plus fines** de la vue, chaque niveau fin ne testant que les décalques qui coupent le niveau grossier au-dessus ; intersections par le théorème de l'axe séparateur | priorité 2020-12-30 ; déposé 2021-12-23 ; expiration estimée 2042-07-23 (hypothèse de la base) | description (résumé) lue ; revendications **non lues** | notre grille de décalques doit éviter une subdivision hiérarchique en cascade ; une grille à un seul niveau, déjà prévue (T-RND-27), s'en éloigne (**inférence**) : non tranché |
| US 7,692,647 | Microsoft | rendu de pluie : particules de pluie synthétiques construites à partir d'échantillons d'images de vraie pluie, masque de pluie ombré | accordé 2010-04-06 | fragments de revendications seulement | notre pluie ne part pas d'échantillons d'images de pluie réelle ; faible risque (**inférence**) : non tranché |
| US 6,989,840 | NVIDIA | transparence sans ordre : mélanger des informations de couleur et d'opacité de couches de profondeur dans un ordre prédéterminé | publication 2006 | texte non lu ; ancien, probablement expiré (**non vérifié**) | à confirmer expiré |

### 2.2 Ce que la recherche n'a pas trouvé, et ce que cela ne prouve pas

Les recherches de brevets actifs sur les sujets suivants n'ont rien ramené (résultat de
recherche, non preuve d'absence) :

- particules GPU avec liste des mortes, liste des vivantes et dessin indirect : la technique est
  publique depuis au moins une présentation AMD/Microsoft de 2014 et un article de moteur de
  2017 (voir 3.1) ; c'est un **art antérieur**, et il rend peu probable un brevet valide sur
  l'idée d'ensemble (**inférence**) ;
- animation de planches d'images avec vecteurs de mouvement : outils d'artistes et documentation
  d'au moins trois moteurs ; aucun brevet vu ;
- collision de particules avec un champ de distance : documentée par un moteur ouvert et par un
  article de 2022 ; aucun brevet vu ;
- outil d'auteur d'effets par graphe de nœuds et modules : documenté par au moins quatre
  produits ; aucun brevet vu ;
- décalque projeté sur un maillage animé : tutoriels et fils de discussion ; aucun brevet vu ;
- collision de pluie ou de neige avec la profondeur de l'écran : aucun brevet vu hormis celui de
  Microsoft ci-dessus.

**Brevet manquant à lire avant tout** : la transparence à voxels adaptatifs (AVBOIT) a été
publiée par Activision au SIGGRAPH 2025 (voir 3.4). Je n'ai pas cherché si Activision ou
d'autres ont déposé sur la technique. DEC-162 en a fait notre chemin principal. **Le conseil
doit relire ce point avant P3c** : non tranché. Le brevet sur les décalques ci-dessus vient du
même titulaire, ce qui rend la question plus pressante (**inférence**).

### 2.3 Règle que je propose

Pour les effets : (1) aucune subdivision hiérarchique de la vue pour les décalques ; (2) aucune
simulation de fumée dont la mémoire creuse est allouée par **prédiction du processeur** (famille
US 9,940,689) ; (3) aucun rendu de volume par seaux de profondeur avec écart par seuil de
transmittance (famille US 10,580,198) tant que le conseil n'a pas lu ; (4) la pluie ne part pas
d'images de pluie réelle ; (5) la transparence à voxels adaptatifs passe par le conseil. Ces
choix sont des restrictions de conception, pas des interdictions pour le moteur : un chemin
écarté peut revenir si le conseil le libère.

---

## 3. L'état de l'art, technique par technique

### 3.1 Particules : simulation GPU, simulation CPU, émetteurs

**Ce que c'est.** Une particule est un petit objet (position, vitesse, durée de vie, couleur…)
dessiné par milliers ou millions. Un émetteur en fait naître, un module de simulation les
déplace, un module de rendu les dessine. L'enjeu est de tout garder sur le GPU, sans que le
processeur ne touche une particule.

**Le motif commun, publié.** Une liste des particules mortes (indices libres) et une ou deux
listes de vivantes. L'émetteur prend un indice en décrémentant le compteur de la liste des
mortes par une opération atomique ; la simulation range les survivantes dans l'autre liste de
vivantes, rend les mortes à la liste des mortes, et **écrit elle-même les arguments du dessin
indirect** : le processeur ne sait jamais combien de particules vivent. Tri optionnel par un tri
bitonique en calcul. **source** : article de moteur de 2017 (Wicked Engine, « GPU-based particle
simulation ») et présentation AMD/Microsoft de 2014 sur les particules en DirectCompute, citées
par les résultats de recherche. Bevy Hanabi, en Rust, garde aussi un compte de mortes et de
vivantes sur le GPU. **source** (résultats de recherche).

**Ce que font les moteurs connus.**

| Moteur | Ce que dit sa documentation publique | Limite relevée |
|--------|--------------------------------------|----------------|
| Unreal (Niagara) | particules GPU et CPU ; collision GPU par profondeur de l'écran ; moteur de rendu de lumières de particules ; ruban, maillage | la collision GPU lit la profondeur de la scène, donc **limitée à la vue de la caméra** ; conseil de la communauté de réserver la collision par rayons matériels aux effets bruyants **source** (forum officiel, pages de réponses) |
| Unity (VFX Graph) | simulation GPU par graphe ; exige les shaders de calcul ; pas d'OpenGL ES ; sur URP seulement une partie des plateformes ; collisions GPU par profondeur de scène et formes **source** (documentation Unity) | dépend du calcul : aucun chemin processeur |
| Frostbite (Emitter Graph) | graphe d'émetteurs GPU, GDC 2018 ; génération de shaders, gestion mémoire, tri, rendu ; premier emploi dans un jeu de guerre de 2017 **source** (page EA, résumé) | diapositives non lues **non vérifié** |
| Godot 4 | particules GPU ; attracteurs (boîte, sphère, champ de vecteurs) ; collisionneurs (boîte, sphère, champ de distance, carte de hauteur) ; sous-émetteur ; traînées par peau de maillage ; le collisionneur à champ de distance est creux à l'intérieur **source** (documentation Godot) | un nœud qui a un sous-émetteur cesse d'émettre lui-même ; collision GPU seulement |
| Trillion3D | pools GPU, un dessin instancié par pool ; collision avec la profondeur de l'image ; pas d'éclairage, pas de sous-émetteurs **source** (étude du dépôt) | à dépasser |

**Particules sur CPU.** Elles servent quand le jeu doit lire la particule (par exemple une
étincelle qui blesse) ou sur un appareil sans calcul. Godot sépare les deux types et dit que la
collision n'existe que sur GPU. **source**. Unity ne propose pas de repli processeur
(même source). Un moteur qui veut « toutes les plateformes » (DEC-142) doit avoir le repli.
**inférence**.

**Ce que nos règles ajoutent.** DEC-173 : la simulation de particules est la tâche type qui a deux
versions. DEC-174 : « effets » ⇒ GPU sans retour. Il faut une règle pour les particules qui
touchent le jeu (étincelle qui allume un baril) : elles sont simulées **deux fois**, une version
de jeu sur CPU, minuscule et déterministe, une version visuelle sur GPU, qui n'a aucune autorité
(**inférence**, cohérent avec DEC-136, DEC-174).

**Pièges.** Le dessin indirect demande, sur tout le matériel, que le compteur reste côté GPU ;
sur un GPU séparé, une lecture du compteur par le CPU est un aller-retour (DEC-148, DEC-173 :
jamais dans la même image). Les atomiques sur les listes sont chauds quand des millions de
particules naissent à la même image : un banc de naissance en rafale est nécessaire.

### 3.2 Émetteurs, événements, sous-émetteurs, couplage au jeu

Un émetteur est décrit par des modules (forme de naissance, forces, courbes de vie). Le
produit de Frostbite et celui d'Unity le décrivent comme un **graphe** ; Unreal comme une pile
de modules ; Flax comme une liste linéaire de modules dans un nœud d'émetteur **source**
(résultats de recherche). Godot propose un sous-émetteur : un deuxième système qui naît d'une
mort ou d'une collision. **source**. Les événements (une particule meurt ⇒ en naît d'autres, ou
une particule touche le sol ⇒ éclaboussure) sont l'élément qui manque à l'étude de
Trillion3D. **source**.

**Pour nous.** Les événements exigent que la sortie d'une simulation devienne l'entrée d'une
autre dans la **même image** ; en GPU, c'est une liste d'événements écrite par une passe et lue
par la suivante, sans relecture CPU. **inférence**. C'est le bon endroit où fixer
l'ordre : naissance, simulation, événements, dessin.

### 3.3 Collisions : profondeur, champ de distance, rayons

| Méthode | Ce que c'est | Qui | Limite |
|---------|--------------|-----|--------|
| Profondeur de l'écran | la particule teste sa position contre la profondeur de l'image | Unreal, Unity, Trillion3D **source** | ne voit que la vue : les toits hors champ n'arrêtent pas la pluie ; un fil de discussion Unity décrit un contournement par une **caméra de profondeur vue de dessus** **source** |
| Champ de distance de la scène | la particule lit une distance signée à la surface, d'un champ global ou d'un champ cuit par objet ; rebond le long du gradient | Godot (collisionneur à champ de distance) ; Unreal en possède un global (**non vérifié** ici) ; article de 2022 sur la collision de champs de distance sur GPU (Pacific Graphics 2022, titre « Intersection Distance Field Collision for GPU ») **source** | le champ doit être mis à jour pour ce qui bouge ; précision basse près des surfaces fines |
| Primitives (boîte, sphère, plan, hauteur) | collisionneurs explicites | Godot **source** | à placer à la main |
| Rayons matériels | un rayon par particule | Unreal (déconseillé par les utilisateurs sauf effets bruyants) **source** (forum) | cher ; non porté partout |
| Carte de hauteur vue de dessus | pour pluie et neige : une profondeur orthographique du dessus | blog d'un artiste d'effets (« splashes spawned from an ortho camera depth pass ») **source** | une seule couche : pas de pont ni de toit à deux niveaux |

**Pour nous (inférence).** Quatre sources de collision, branchées sur un **contrat unique** : la
particule appelle « distance et normale en ce point », et la machine choisit : profondeur de la
vue (toujours disponible), carte de hauteur du dessus (pluie), champ de distance mondial (si
P3c le construit), rayons (si le matériel les porte, DEC-142, bloqué sinon et visible). Aucune
n'est absente. La collision n'a qu'un effet **visuel** : elle ne renvoie jamais d'information au
jeu (DEC-174).

### 3.4 Tri, transparence, rendu des particules

**Le problème.** Des milliers de sprites translucides se recouvrent ; l'ordre de dessin change
le résultat ; le recouvrement coûte cher en pixels (surdessin).

**Ce qui est publié.**

1. **Transparence sans ordre à voxels adaptatifs (AVBOIT).** Michal Drobot (Activision),
   SIGGRAPH 2025, « Advances in Real-Time Rendering in Games », 12 août 2025 : technique
   développée parce que les méthodes connues ne répondaient pas aux besoins de la série de jeux
   de l'éditeur ; le résumé promet performances sur plusieurs plateformes, forces et limites,
   comparaison avec les méthodes classiques. **source** (page du cours, page de recherche
   Activision). Les diapositives (136 pages) n'ont pas pu être lues : aucun chiffre de
   performance n'est donc rapporté ici. **non vérifié** pour le détail.
2. **Mise en œuvre dans un moteur connu.** Elle est présente dans la documentation d'Unreal :
   activée par variables de console, hors de l'interface ; l'option pour la translucidité hors
   Nanite, **particules comprises, est éteinte par défaut** ; exige le modèle de shader 6 sur
   bureau ; pas de mobile ; éteinte avec le MSAA. Limites annoncées : la réfraction et la
   distorsion ne se mélangent pas correctement ; une matière qui lit la scène derrière elle ajoute
   le fond deux fois ; dans une même tranche de profondeur, l'ordre est perdu (moyenne pondérée) ;
   des volumes translucides larges autour de la caméra baissent la précision de profondeur ; des
   marches ou des raies faibles apparaissent aux bords de recouvrement à la taille d'une cellule.
   Réglages publiés : taille de cellule de 8 pixels par défaut, sortie anticipée, distance
   maximale. **source** (documentation Unreal).
3. **Rastérisation en calcul par tuiles.** Une discussion de développeurs et un article cité
   décrivent la rastérisation des sprites dans un shader de calcul, par tuiles de 32×32 pixels,
   avec liste de particules par tuile, mélange du devant vers l'arrière. Résultats **anecdotiques
   et variables** : avec 100 000 petites particules peu recouvertes, la rastérisation matérielle
   passe sous 10 ms et la tuile fait 15 à 20 ms ; avec un fort recouvrement, la tuile passe sous
   30 ms contre environ 70 ms pour la rastérisation ; avec 1 000 000 de particules, la mémoire de
   tuile manque. **source** (fil de discussion GameDev.net, matériel non précisé : chiffres à ne
   pas reprendre comme mesure). Principe : la tuile gagne quand le recouvrement est grand.
4. **Fusion de particules et demi-résolution.** Conseils publiés par un fabricant de GPU mobiles
   et par un blog : beaucoup de particules translucides ⇒ surdessin massif ; remplacer deux
   particules par une plus grande qui fait le mélange dans le shader. **source**. Je n'ai rien
   trouvé de publié sur le rendu des particules en demi-résolution avec remise à l'échelle
   (**non vérifié**, mais pratique courante de mémoire).
5. **Mesh shaders pour particules.** Des travaux sur des sphères, pas de chiffres pour des
   sprites. **source** (résultats de recherche). Sur la machine du moment le lancement indirect
   des mesh shaders manque (DEC-142 : chemin écrit, bloqué).

**Pour nous (inférence).** Les particules rejoignent la grille de lumières unique et le volume
de froxels (T-RND-17, T-RND-27). Trois chemins de rendu, choisis par la charge :

- **A, sprites rastérisés** en lots instanciés, sortie dans la transparence sans ordre : le
  chemin de départ ;
- **B, calcul par tuiles** pour les nappes denses (fumée, brouillard de particules) où le
  recouvrement domine : à départager par banc ;
- **C, demi-résolution + remise à l'échelle sensible aux bords** pour les nappes très larges à
  basse fréquence, avec la profondeur de pleine résolution.

Le choix se fait par effet, pas par moteur : un effet déclare son recouvrement attendu ; le
budget d'effets (3.16) décide.

**Ce que l'upscaler exige (source : étude de l'image dans le temps).** Un effet translucide doit
écrire un **masque de réactivité** et, quand il bouge, un **vecteur de mouvement**
(les particules n'en ont pas par défaut). Le sprite conserve la vitesse de la particule ; un
volume prend le vecteur du champ de vitesse. **inférence** appuyée sur la ligne 323 de
`etude-image-temporelle.md`.

### 3.5 Éclairage et ombres des particules

**Ce que c'est.** Un sprite éclairé par les lumières de la scène (direction du nuage, ombre d'un
bâtiment sur la fumée) et qui projette une ombre (fumée qui obscurcit le soleil).

**Publié.**

- Unreal : un moteur de rendu de **lumières de particules** (une particule = une lumière), avec
  une liaison de diffusion volumétrique : sans intensité de diffusion volumétrique supérieure à
  zéro, la lumière d'une particule n'éclaire pas le brouillard. **source** (documentation et
  fil de forum). Les particules translucides lointaines ne sont plus éclairées quand elles
  sortent de la dernière cascade du volume de lumière de translucidité. Les ombres de particules
  translucides cassent avec les ombres virtuelles et le lancer de rayons (rapports d'utilisateurs).
  **source** (forums officiels). **Ces rapports montrent des défauts à dépasser.**
- Frostbite (SIGGRAPH 2015) : les particules sont **voxélisées dans les froxels** de volume ;
  elles servent d'approximation rapide aux effets locaux (poussière derrière une voiture,
  explosion) ; une diffusion de lumière par froxel. **source** (page EA ; `etude-matieres-eclairage.md` § 2.13).
- Trillion3D : aucun éclairage des particules. **source** (étude du dépôt).

**Pour nous (inférence).** Éclairer une particule par la **grille de lumières partagée** (T-RND-4),
avec le même plafond par cellule que les décalques. Ombre reçue : lecture de la carte d'ombres
virtuelles de la lumière directrice, un échantillon par particule, pas par pixel pour les grands
sprites (la fumée est lisse). Ombre portée : écriture de la densité de la particule dans le volume
de froxels, **un seul volume** pour brouillard, OIT et effets (déjà recommandé en § 2.13 de l'étude
des matières). Lumière émise par un effet (feu qui éclaire) : voir 3.12.

### 3.6 Fumée, feu, explosions : volumes, flipbooks, textures de mouvement

**Trois familles, du moins cher au plus cher.**

1. **Flipbook (planche d'images animée) + textures de mouvement.** Une suite d'images de fumée
   cuites, jouées en séquence ; pour éviter la saccade, on mélange deux images voisines en
   décalant les coordonnées par un champ de vecteurs de mouvement cuit. Publié : le mélange est
   simple, ce sont les vecteurs qui font la douceur ; une résolution moitié suffit le plus
   souvent ; outils d'artistes pour les générer ; un fil attribue à une équipe de jeu une
   génération par densité. **source** (fils Polycount, forum d'artistes d'effets, shader Godot).
   Éclairage : les planches stockent souvent des cartes de direction de lumière (six directions)
   pour rééclairer le sprite ; un article d'avril 2026 en produit par un réseau de neurones à
   partir d'un champ de densité simulé (voir 3.7). **source** (arXiv 2604.03748 ; voir
   ses réserves en 3.7).
2. **Simulation de gaz sur grille sur GPU (fluide d'Euler).** Publié de longue date : le chapitre
   de GPU Gems 3 sur les fluides 3D en temps réel (NVIDIA) ; une présentation de GDC 2007 sur la
   fumée volumétrique en jeu (Hellgate: London cité) ; **source**. NVIDIA FlameWorks (GTC 2014) :
   grille de **512×256×256** voxels à plus de 30 images par seconde sur une GeForce 780 Ti, grille
   « adaptable pour les jeux ». **source** (page NVIDIA, GTC 2014). Aujourd'hui NVIDIA Flow : simulation
   de voxels creux en temps réel avec modèle de combustion pour le feu et la fumée, en HLSL ;
   la version 2 est dans le dépôt PhysX 5, licence **BSD-3** (confirmée par plusieurs articles,
   à relire dans le fichier de licence du dépôt) ; l'ancien dépôt autonome est une version 1.0.x
   sous une licence « autre ». **source** (articles de presse, documentation NVIDIA). Ces codes
   sont en HLSL et en C++ : on **lit** pour comprendre, on **écrit** le nôtre en WGSL/Slang et en
   Rust (DEC-061 ; pas de C++). Piège de brevet : voir 2.1, famille US 9,940,689 et 10,580,198.
3. **Simulation précalculée de volumes, rejouée.** Un article du laboratoire de Ljubljana décrit
   des explosions volumétriques par données pré-simulées enrichies de bruit procédural et de
   post-traitements, en WebGPU : hybride entre simulation hors ligne et planche d'images.
   **source** (résumé trouvé ; texte non lu).

**Ce que fait Unreal (comparaison).** Niagara Fluids (grille 3D de gaz) : décrit par Puget
Systems comme encore en bêta dans leur banc ; le banc de Puget lance un test à 148 000 particules
par seconde et 5 secondes de vie, soit environ 740 000 vivantes en régime établi, sur du
matériel de station. **source** (page Puget ; matériel non relevé : **ne pas reprendre le chiffre**).

**Ce que je recommande (inférence).**

- **Palier bas** : flipbooks à textures de mouvement et cartes d'éclairage multidirectionnelles,
  cuits à l'import, avec le mélange par vecteurs de mouvement à l'exécution.
- **Palier moyen** : sprites éclairés avec densité écrite dans les froxels.
- **Palier haut** : fumée et feu **simulés sur grille 3D** autour du joueur (rayon réglable), en
  deux versions (GPU, processeur à grille réduite), avec une **mémoire creuse allouée par une
  méthode qui n'est pas celle de US 9,940,689** : allocation côté GPU (les tuiles actives
  décidées par une passe de calcul de la grille précédente, sans prédiction du processeur). Ce
  choix nous éloigne de la revendication résumée ; il doit encore être relu (non tranché).
- Les explosions héros : **simulation précalculée** (cuite à la cuisine d'assets, P4) rejouée avec
  bruit et lumière émise.
- Le banc à écrire : `prep-fumee-grille` (3.6 et section 8).

### 3.7 Simulation de fluides en temps réel (liquides, grande échelle)

- **MLS-MPM** (méthode des points matériels) + **rendu de fluide en espace écran** (profondeur,
  épaisseur, filtre bilatéral). Projets ouverts en WebGPU : « Splash », « WebGPU-Ocean »,
  « WaterBall » : l'auteur annonce **100 000 particules en temps réel sur un GPU intégré**
  (déclaration d'auteur, matériel non détaillé) ; la simulation emploie **deux pas par image** ;
  le rendu suit les diapositives GDC 2010 sur le rendu de fluide en espace écran. **source**
  (articles Codrops et 80.lv, README du projet). Les licences de ces dépôts ne sont pas
  vérifiées (**non vérifié**) ; un module luma.gl 2D existe et ne fournit ni rendu ni obstacles.
  **source**.
- **FLIP sur volumes creux, GPU** (article de Computer Graphics Forum, NVIDIA, hiérarchie de
  grilles GVDB). **source** (résumé trouvé). C'est la famille du brevet US 12,651,098 (2.1).
- **Neuronal** : « Real-time Neural Six-way Lightmaps », arXiv 2604.03748 (avril 2026) : un
  simulateur GPU de fumée produit une densité, un lancer de rayons construit une carte guide, un
  réseau prédit des cartes de lumière à six directions. Le résumé annonce « moins de 4 ms »
  par image mais la version de l'arXiv donne **10 ms** (7 simulation, 3 rendu) : les deux nombres
  se contredisent dans mes résultats, **ne retenir aucun**. **source** (arXiv, résumés).
  « Hybrid Neural-MPM » (2025), « Neural Flow Maps » (2023, ×10 sur SPH, grille 128×64×64) :
  résumés seulement. **non vérifié**.
- DEC-174 : les fluides vont sur GPU sans retour ; la flottaison de jeu reste côté CPU
  (`etude-physique.md` § 2.13).

**Pour nous (inférence).** Fluides en particules (MLS-MPM) comme **module d'effet** (gouttes,
éclaboussures, liquide dans un récipient) : écrit en Rust avec shaders WGSL/Slang, deux versions
(GPU, processeur à budget réduit), pas de retour vers le jeu. Pas de grand océan par particules :
l'océan est dans P6c. Un réseau de neurones pour l'éclairage de fumée : **à ne pas faire en
chemin principal** (dépendance d'un entraînement, tenseurs, recul de qualité inconnu), à garder en
option de recherche.

### 3.8 Décalques : projetés, différés, en avant, sur maillages animés

**État de l'art.**

- **Décalques à grappes** : rangés dans les mêmes grappes que les lumières, projetés dans la passe
  d'ombrage ; sur GTX 970, 1080p, environ 11 décalques couvrant presque tout l'écran : 1,50 → 2,00 ms
  en différé. **source** (blog de MJP, repris dans `etude-matieres-eclairage.md` § 2.12).
  Moteur Wicked : « Forward+ decal rendering ». Bevy : décalques groupés dans son rendu en avant
  groupé, présentés comme le type de plus haute qualité. **source** (pages citées).
- **Dérivées fausses aux bords** : les décalques d'espace écran échantillonnent la texture avec des
  dérivées d'écran fausses aux arêtes de géométrie ; l'article de Wronski (2015) l'explique ;
  Unity n'a **pas de correction propre** et propose une atténuation par calcul manuel du niveau de
  détail ; Wicked Engine calcule les dérivées du décalque lui-même et utilise un échantillonnage
  à dérivées explicites ; Unreal fournit un nœud de dérivée de décalque ; le rendu par tampon de
  visibilité règle le problème par les coordonnées barycentriques des voisins. **source**.
- **Décalques sur maillages animés** : trois pratiques publiées : (a) projeter sur un **proxy** et
  cuire par triangle, jugé cher ; (b) **éclabousser un rendu-cible en pose de référence** (positions
  avant peau), moyen d'un fil de mise en œuvre : le décalque suit la peau mais coûte des passes par
  impact ; (c) un décalque attaché à un os glisse sur la peau. **source** (articles de blog, fils
  de discussion). La solution (b) devient un rendu-cible par personnage dans l'espace UV.
- **Décalques cuits dans une texture virtuelle** : pour terrain et surfaces statiques, les
  « tampons » entrent dans la texture ; un fil indique que c'est possible à l'exécution. **source**
  (tutoriel et forum ; Far Cry 4 cité par `etude-monde-ouvert.md`).
- **Brevet** : Activision US 12,064,688 sur la subdivision hiérarchique de la vue (2.1).

**Pour nous (inférence).**

1. Statique et terrain : **cuits dans la texture virtuelle** (P4) pour les permanents.
2. Dynamique sur géométrie statique : **décalques à grappes dans la passe de matière du tampon de
   visibilité**, **à un seul niveau de grille**, plafond par cellule signalé (T-RND-27). Les
   gradients viennent de la projection du décalque (exacts), non de l'écran.
3. Dynamique sur maillage animé : **rendu-cible en espace UV du personnage** avec positions avant
   peau, résolution réglable, avec un petit nombre d'impacts par personnage et une réutilisation
   automatique du rendu-cible le plus ancien ; plafond visible.
4. Décalques en **avant** (translucide, effet) : la même liste de la cellule ; les décalques
   n'affectent pas la transparence sans ordre mais s'y inscrivent comme une couche (à valider).

### 3.9 Traces, rubans, traînées

Un ruban est une bande dont les sommets suivent les positions passées d'un point ou d'une série
de particules. Godot : traînées par peau de maillage avec maillages de ruban et de tube ;
Unity : sorties « strip » ; Trillion3D : ruban à travers les particules vivantes ; Unreal : ruban
et maillage. **source** (documentation et étude du dépôt ; Unity strips non confirmé dans mes
résultats : **non vérifié**). Pièges connus (de mémoire, **non vérifié**) : torsion de la bande,
coudes aigus, étirement de texture, rendu translucide qui se recouvre lui-même.

**Pour nous (inférence).** Ruban en calcul : chaque particule garde son prédécesseur ; la bande se
construit sur le GPU avec une orientation par transport parallèle, texture à abscisse constante,
fondu selon l'âge et la vitesse. Trace de véhicule, de pas et de lame : même moteur, source
d'entrée différente. Traces persistantes sur le sol (pneus, neige foulée) : écriture dans une
carte de déformation locale (comme la neige d'un jeu de 2022 où les objets repoussent la neige
selon l'intersection ; **source** : GDC 2023, présenté dans un article 80.lv, détail non lu).

### 3.10 Destruction visuelle (cosmétique)

La physique de destruction est dans `etude-physique.md` (§ 2.7 ; DEC-174, DEC-175). Ici, le côté
visuel : **débris cosmétiques**, **fractures prédécoupées**, poussière et fumée, éclats sur GPU.

- Les petits débris sont des **particules maillées** simulées sur GPU sans retour (T-PHY-9), avec
  collision par la profondeur, le champ de distance ou la carte de hauteur (3.3). Ils n'ont pas
  d'autorité : ils ne bloquent pas le joueur. **inférence** (DEC-174, DEC-136).
- Quand `etude-physique.md` convertit les plus petits morceaux en « effet visuel sans collision »,
  c'est ici qu'ils atterrissent : le contrat est une **liste d'éclats** (forme, vitesse, matière)
  que la physique écrit une fois, et que l'effet consomme. **source** (`etude-physique.md` ligne 483).
- Les fractures cosmétiques de surface (fissures qui s'étendent) : décalques de fissure animés ;
  même mécanisme que 3.8.
- Poussière : fumée en sprites éclairés + un petit module de volume (3.6) selon le palier.

### 3.11 Météo : pluie, neige, éclaboussures, humidité

**Publié.**

- Tatarchuk (SIGGRAPH Advances 2006) : pluie par **couches de textures** qui donnent l'illusion
  d'innombrables gouttes ; éclaboussures ; ondulations de flaques par une **simulation GPU de
  hauteur d'eau**. **source** (diapositives 2006 : ancien mais toujours la base).
- Blog d'effets : éclaboussures nées d'une **profondeur orthographique** vue du dessus, flaques
  par couleur de sommet et mélange de hauteur ; opacité des éclaboussures selon l'humidité du sol.
  **source** (blog, pas une publication).
- Neige d'un jeu de 2022 : les objets repoussent la neige selon leur intersection ; pas de
  différence entre un personnage et un objet générique. **source** (80.lv, présentation GDC 2023).
- Collision de la pluie avec la vue seulement dans Unreal ; contournement par caméra du dessus
  dans Unity. **source** (3.3).
- Humidité : « mouillé = vernis d'eau » dans notre règle T-RND-26 (`etude-matieres-eclairage.md`).

**Pour nous (inférence).** La météo en **trois étages** :

1. **Pluie lointaine** : texture à défilement dans un volume autour de la caméra (couches), sans
   particule ;
2. **Pluie proche** : particules GPU, nées dans une boîte qui suit la caméra, collision par carte
   de hauteur du dessus (3.3) ; étirement selon la vitesse ;
3. **Éclaboussures et ondulations** : nées à l'impact (événement de 3.2), ondulations de flaques par
   simulation de hauteur dans une carte autour de la caméra, humidité par le vernis d'eau.
Neige : même structure, plus une carte d'accumulation et de foulage (3.9). Le vent est le champ
unique du monde (`etude-monde-ouvert.md`). Mise à jour de la carte de hauteur du dessus : **rien
n'est recalculé tant que rien ne change** (D16) ; elle ne se met à jour qu'à l'arrivée d'une
cellule de monde ou d'un objet mobile important.

### 3.12 Éclairs et lumières d'effets

**Non vérifié** : aucune recherche n'a abouti sur ce sujet (limite atteinte). Ce qui suit est
raisonnement.

- **Éclair** : un tracé ramifié généré par algorithme (marche aléatoire ramifiée) et dessiné comme
  ruban lumineux, avec bloom ; la lumière du ciel et celle des nuages lui répondent. **inférence**.
  La forme doit être **déterministe** d'après une graine (3.18), pour que le séquenceur et le
  rendu image par image rejouent le même éclair.
- **Lumières d'effets** (feu, explosion, étincelle qui éclaire) : une particule émet une lumière
  dans la grille de lumières ; on en plafonne le nombre ; on les fusionne au loin. Unreal propose
  un moteur de rendu de lumières de particules (3.5). **inférence** : pas de lumière individuelle
  au-delà d'un plafond réglable ; au-delà, fusion en une lumière de grappe. Le tirage de lumières
  stochastique de P3c (DEC-149, T-RND-4) absorbe les milliers de petites lumières ; c'est la voie
  à tester par un banc (`prep-lumieres-effets`).

### 3.13 Distorsion et chaleur

**Non vérifié** (aucune recherche aboutie). Pratique de mémoire : un sprite écrit dans un tampon
de **vecteurs de décalage** ; une passe lit la couleur de la scène décalée. Pièges : la
distorsion ne se mélange pas avec la transparence sans ordre (la documentation d'Unreal le dit de
sa propre version, 3.4) ; la distorsion lit la scène : la copie doit être faite **avant** les
effets qui se distordent entre eux ; l'upscaler temporel mélange mal une distorsion. **inférence**.
Recommandation : la distorsion est une passe à part, après l'opaque et avant la translucidité
sans ordre, avec un masque pour l'upscaler ; la réfraction « verre héros » est traitée comme dans
`etude-matieres-eclairage.md` § 2.11.

### 3.14 Effets d'écran

**Non vérifié** (pas de recherche dédiée ; couverts par `etude-image-temporelle.md` pour le flou,
la profondeur de champ, la tonalité). Reste ici : vignette de dégâts, gouttes sur l'objectif,
givre, flash d'aveuglement, onde de choc. Principe : ce sont des passes sur l'image finale, avec
une entrée par commande et un coût borné ; elles se placent **avant** l'affichage et sont des
modules séparés (DEC-101), toutes pilotables (règle 3) et réglables (règle 4). **inférence**.

### 3.15 Outils d'auteur d'effets : graphes et modules

**Publié.** Frostbite Emitter Graph (GDC 2018) ; Unity Visual Effect Graph (nœuds, GPU) ; Niagara
(pile de modules) ; Flax (liste linéaire de modules dans un nœud) ; Snap Lens Studio (éditeur de
VFX à nœuds avec plus de 50 sous-graphes prêts) ; Godot (matière de processus à paramètres, pas de
graphe). **source** (pages citées). Trillion3D : éditeur à planche d'images **non** exposée, formes
limitées. **source**.

**Pour nous (inférence).** Deux niveaux, comme la règle des graphes de matière (un graphe décrit
une apparence, pas une logique ; AGENTS.md) :

1. **Modules** (liste ordonnée, typée) : naissance, force, collision, couleur sur vie, rendu ;
   chaque module est une fonction pure Rust/WGSL avec des réglages déclarés ; l'ordre est
   vérifié (par exemple : pas de collision avant la vitesse).
2. **Graphe de nœuds** pour les valeurs (courbes, bruits, expressions) à l'intérieur d'un module,
   compilé en shader au chargement, **jamais pendant une image** (règle « rien ne bloque une
   frame »).

Les deux se dessinent dans l'éditeur (P3b, P8) et se pilotent par commande. **Aucune logique de
jeu dans un graphe d'effet** : un effet réagit à des événements, il n'a pas de blueprint (AGENTS.md :
tout en Rust). Rechargement à chaud : la compilation se fait en arrière-plan, le pool attend ses
programmes (Trillion3D le fait déjà, **source**).

### 3.16 Budgets et niveaux de détail d'effets

**Publié.** Les conseils de la communauté Unreal donnent des ordres de grandeur anecdotiques
(« quelques milliers au plus dans la plupart des cas », « pas plus de 2 millions de particules
GPU » rapportés par des utilisateurs) : **à ne pas reprendre**. **source** (forum). Trillion3D a
déjà : culling par distance et par vue, part de débit par niveau de qualité. **source** (étude du
dépôt).

**Pour nous (inférence).**

- Un **budget d'effets par image** en temps GPU (ms), pas en nombre de particules : le GPU
  mesure chaque effet par horodatage (DEC-173) ; l'effet le plus coûteux et le moins visible est
  réduit en premier.
- Un **niveau de détail d'effet** à quatre degrés : plein ; demi-débit ; demi-résolution de rendu ;
  remplacement par un flipbook. La bascule se règle par distance, taille à l'écran et budget, avec
  hystérésis pour ne pas « sauter ».
- **Pas de coût sans visibilité** : un émetteur invisible ou hors portée ne simule pas (ou
  simule à pas réduit s'il doit rester juste), « rien n'est recalculé quand rien ne change ».
- **Plafond par effet signalé** : au plafond, l'effet le dit (compteur, trace), il ne ment pas.
- Le répartiteur de DEC-173 donne au GPU les effets de fond (poussière d'ambiance) quand il a du
  temps libre ; ils cèdent la place à l'image d'abord.

### 3.17 Effets en réseau : cosmétiques, jamais autorité

**Non vérifié** par recherche ; règle de conception issue de DEC-136, DEC-137, DEC-174.

- Un effet n'est **jamais** répliqué particule par particule. On réplique **l'événement** (« explosion de type X à t, en p, graine s ») ; chaque client rejoue localement. Le coût réseau est celui d'un message court.
- La graine est tirée du tick du serveur ; deux clients voient le **même type** d'effet, pas la même particule (ce n'est pas exigé), sauf si le jeu veut la même forme (éclair) : alors même graine, même résultat (3.18).
- Les effets n'ont **aucune autorité** : ils ne blessent pas, ne bloquent pas ; ce qui blesse (une zone de feu) est un volume de jeu sur CPU, déclaré à part, qui commande l'effet. Un serveur dédié (P9b) n'exécute aucun effet visuel : le module d'effets est absent de son build (DEC-101).
- Le retour en arrière (DEC-136) rejoue les événements de gameplay ; les effets déjà joués ne se réexécutent pas, ils se coupent proprement (fondu).

### 3.18 Effets déterministes pour le séquenceur et le rendu image par image

**Publié.**

- Un journal de développement (GameDev.net) décrit comment rendre les effets de particules
  déterministes pour les tester par captures en intégration continue : cause = tirages d'une source
  aléatoire globale et pas de simulation à temps variable. Règles : (1) un générateur par
  instance d'effet, **graine** à la naissance ; (2) pas de temps **fixe** avec accumulateur ;
  (3) graine d'un enfant = graine du parent + **indice stable** de l'enfant (jamais l'état
  courant du parent, sinon ajouter un frère change tout) ; (4) durées et débits en secondes, pas
  en nombre d'images ; (5) comparaison d'images avec tolérance par pixel et plafond de pixels
  différents, car calcul flottant et filtrage varient d'un GPU à l'autre. **source** (billet de
  blog : méthode, pas publication).
- Documentation d'un simulateur de robotique (NVIDIA Isaac) : résultats identiques sur un même
  matériel et un même logiciel, **pas entre matériels** à cause des arrondis ; ordre d'exécution
  modifié ⇒ derniers bits modifiés, divergence sur des milliers d'images. **source**
  (documentation). Le sujet est la physique, mais l'enseignement vaut pour la simulation GPU.

**Pour nous (inférence).**

- Un effet est une fonction `f(graine, temps, paramètres)` : sa position à t se calcule **sans
  historique** quand c'est possible (particule dont la position est une formule fermée de son âge
  et de sa graine). Ce sont les effets « sans état », exacts à toute image, reculables et
  saut-aval. Pour les effets avec état (fumée sur grille), le séquenceur pose des **repères**
  (instantanés de la grille) et rejoue depuis le repère le plus proche. Le saut à une image
  quelconque ne réexécute pas toute l'histoire.
- Rendu image par image (P6e, DEC-181) : pas de temps imposé par l'image du film, **même résultat**
  quelle que soit la vitesse du rendu ; l'option `deterministic` (DEC-154) fixe largeur de lot,
  pas de FMA choisi par la machine, un seul chemin transcendant. **Sur GPU, l'identité bit à bit
  entre matériels n'est pas garantie** (les atomiques et l'ordre des fils ne sont pas stables) :
  le banc compare avec tolérance (FLIP, DEC-162), et l'effet « film » préfère le chemin
  déterministe sans atomiques ordonnés (tri stable par indice de naissance).
- Le tirage d'un nombre aléatoire dans un shader se fait par **hachage** (graine, indice de
  naissance), comme Trillion3D (`trillion3d-particules.md` § 1.1, **source**), et non par un
  générateur à état partagé.

---

## 4. Code ouvert et licences

Règle : seules les licences de `deny.toml` sont admises (DEC-061) ; aucune dépendance C++ ; tout en
Rust, shaders en WGSL ou en Slang. Pour chaque ligne : ce qu'on peut faire.

| Projet | Version et licence relevées | Admis ? | Usage conseillé |
|--------|----------------------------|:-------:|-----------------|
| Bevy Hanabi (particules GPU pour Bevy) | licence MIT ou Apache-2.0 ; dernière version trouvée 0.17 pour Bevy 0.17 ; l'ancienne 0.6 n'avait pas de version web faute de calcul **source** (page du dépôt, résultats de recherche) | licence oui | **lecture seule** : il est lié à l'ECS de Bevy, donc inutilisable tel quel (**inférence**) ; sert d'étalon d'architecture |
| NVIDIA Flow 2 (fumée, feu, grille creuse) | BSD-3 dans le dépôt PhysX 5 ; shaders en HLSL ; ancien dépôt « autre » **source** (articles de presse ; fichier de licence à relire) | licence oui | **lecture seule** pour comprendre ; ne pas copier ; **brevets NVIDIA hors licence de droit d'auteur** : une licence BSD-3 ne règle pas un brevet (**inférence**, à confirmer par le conseil) |
| OpenVDB (volumes creux) | relicencié Apache-2.0 en 12.0 ; anciens en-têtes NanoVDB en MPL-2.0 **source** (Phoronix, dépôt) | Apache oui, MPL non | **C++** : non utilisable. Seul le **format de fichier** nous intéresse (import de volumes cuits) ; un lecteur en Rust sûr reste à trouver ou à écrire (**non vérifié**) |
| Splash / WebGPU-Ocean (MLS-MPM + rendu espace écran) | licence non vérifiée **non vérifié** | à lire | référence d'algorithme, pas de reprise |
| luma.gl MLS-MPM 2D | experimental, WebGPU seulement ; ni rendu ni obstacles **source** | à lire | étalon seulement |
| Godot (particules, collisionneurs) | MIT (de mémoire, **non vérifié** ici) | oui si confirmé | lecture de la documentation pour le vocabulaire des fonctions |
| FLIP de NVIDIA (article) | article CGF ; implémentation GVDB | non | idée seulement ; nous écrivons le nôtre (DEC-162 : FLIP en Rust, BSD-3, pour l'outil de comparaison d'images, pas ce FLIP-là) |

Remarque de confusion à lever : le **FLIP** de DEC-162 est l'outil de **comparaison d'images**
(erreur perceptive) ; le **FLIP** de ce rapport est la méthode de **fluide** (« fluid implicit
particle »). Même sigle, deux sens ; dans les designs, écrire « FLIP-image » et « FLIP-fluide ».

---

## 5. Ce qui fera de nous les meilleurs

### 5.1 Les défauts à dépasser (relevés dans les sources)

| Concurrent | Défaut relevé | Notre réponse |
|------------|---------------|---------------|
| Unreal | collision GPU limitée à la vue | contrat de collision à quatre sources (3.3), carte du dessus, champ de distance |
| Unreal | translucidité sans ordre éteinte par défaut pour les particules ; limitée au modèle de shader 6 bureau, pas de mobile | transparence sans ordre par défaut dans notre chemin principal, WBOIT en repli (DEC-162), donc valable partout |
| Unreal | ombres de particules translucides cassées avec les ombres virtuelles | ombre portée par le volume de froxels (3.5) |
| Unreal | lumière de particule sans diffusion si l'intensité est nulle | lumières d'effets déclarées dans la grille de lumières, brouillard compris |
| Unreal | particules translucides lointaines non éclairées hors du volume | éclairage par la grille de lumières partagée |
| Unity | VFX Graph : calcul obligatoire, pas de repli processeur | repli processeur écrit (DEC-142) |
| Trillion3D | pas d'éclairage, pas d'événements, pas de sous-émetteurs | tous prévus |
| Tous | réfraction et distorsion mal mélangées à l'OIT | passe de distorsion à part (3.13) |
| Tous | rien de publié sur la reproductibilité à l'image près d'une simulation GPU | effets sans état et repères (3.18) |

### 5.2 La combinaison recommandée

1. **Un seul moteur de particules sur GPU** (listes mortes/vivantes, dessin indirect, événements
   en liste), **avec sa version processeur** (même description, grille réduite), géré par le
   répartiteur (DEC-173).
2. **Un seul volume de froxels** pour brouillard, translucidité sans ordre et densité des effets.
3. **Un contrat de collision unique** à quatre sources.
4. **Décalques en trois étages** : cuits, à grappes, en espace UV pour les animés.
5. **Fumée en trois paliers** : flipbooks à mouvement et cartes de lumière, sprites éclairés,
   grille 3D creuse.
6. **Météo en trois étages** : couches, particules proches, impacts et flaques.
7. **Budget d'effets en millisecondes**, par horodatage GPU, avec niveaux de détail à hystérésis.
8. **Effets déterministes** : graine, pas fixe, sans historique quand c'est possible, repères sinon.
9. **Réseau : événements, jamais particules.**
10. **Outil d'auteur à modules + graphe de valeurs**, compilation hors image.

### 5.3 Ce qui reste un pari (à mesurer)

- La transparence à voxels adaptatifs sur des nappes de fumée denses : mesurée par B7 (P3c).
- Le calcul par tuiles contre la rastérisation : le seuil de recouvrement n'est pas connu.
- La grille creuse allouée côté GPU sans prédiction du processeur : coût de l'indirection et
  risque de brevet.
- Les lumières d'effets par tirage stochastique : qualité et bruit.
- Les décalques en espace UV sur personnages : mémoire par personnage.
- Le déterminisme entre GPU : possible seulement avec tolérance.

---

## 6. Ce que les designs écrits et à venir doivent prévoir

Les designs écrits au moment de cette étude sont ceux de P1 (`core.md`, `ecs.md`, `frame.md`,
`ordonnanceur.md`, `commandes.md`, `reglages.md`, `scene.md`, `workspace.md`). Les autres n'existent
pas encore ; ce qui suit se range par chantier.

### 6.1 P1 (déjà en cours) : ce qu'il faut réserver

| Design | Ce qu'il doit prévoir pour les effets | Section |
|--------|---------------------------------------|---------|
| `ordonnanceur.md` | une tâche peut déclarer une version GPU (DEC-173) ; **les effets sont la tâche type** : la déclaration doit permettre deux versions de même résultat à tolérance près, et un budget de temps dédié | tâches, budget de la boucle |
| `frame.md` | un **pas de temps fixe de simulation d'effets**, séparé du pas de jeu et du pas de rendu, avec accumulateur ; l'horloge d'effet (pause, échelle, saut, préchauffage) est un service de la boucle | horloge, découpage en pas |
| `ecs.md` | un composant « effet » : type, graine, âge, paramètres ; **pas de particule dans l'ECS** (elles vivent dans des tampons GPU) ; événement « naissance d'effet » daté | composants, événements |
| `scene.md` | un effet est une entité avec une graine sauvegardée ; la sauvegarde ne contient **jamais** l'état des particules ; un effet à état (grille) se sauve par repère optionnel | sérialisation |
| `reglages.md` | tout est réglable : plafonds, niveaux de détail, taille de grille, résolution de rendu ; un réglage par plateforme possible | schéma |
| `commandes.md` | lancer/arrêter/régler un effet, lister les effets, lire le coût : commandes enregistrées (règle 3) | catalogue |
| `core.md` | générateur à graine par hachage dans `t3dd_math` ou le socle, **à un seul endroit** (DEC-154 : un seul chemin transcendant) | maths |
| `workspace.md` | crates : un module « effets » au choix (DEC-101), séparé en simulation, rendu, outils | découpage |

### 6.2 P2 : couche GPU

- Dessin **indirect** et **lancement indirect de calcul** portés partout ; écriture des arguments
  par le GPU. Metal, Vulkan, D3D12 : les trois chemins écrits (DEC-148).
- File de calcul de fond à basse priorité (DEC-173) : les effets de fond y passent.
- Horodatages GPU par effet (étiquettes).
- Atomiques sur tampons, 32 bits partout, 64 bits en option (DEC-142).
- Tri GPU stable (tri par radix) en bibliothèque de la couche : avec indices de naissance pour le
  déterminisme.

### 6.3 P3 : rendu

- Grille de lumières **unique** et lisible par les effets (T-RND-4), volume de froxels unique.
- Passe de distorsion et passe de translucidité sans ordre où les effets écrivent (T-RND-17).
- Interface avec l'upscaler : masque de réactivité et vecteur de mouvement des effets
  (`etude-image-temporelle.md`).
- Décalques à grappes dans la passe de matière du tampon de visibilité, **un seul niveau de grille**.

### 6.4 P3c : image complète

- Transparence à voxels adaptatifs (B7) avec **lecture des brevets avant** (2.2).
- Ombres portées des effets par le volume de froxels.
- Carte de profondeur du dessus (pluie), champ de distance mondial s'il existe.

### 6.5 P5 : physique

- Le **contrat de la liste d'éclats** : la physique de destruction écrit une liste (forme, vitesse,
  matière) consommée par l'effet ; aucune autorité en retour (DEC-174).
- Le champ de vitesses du vent et des explosions écrit par le jeu, lu par les effets.
- Débris à très petite taille : jamais des corps rigides (DEC-174).

### 6.6 P6b : animation, audio, interface, particules

- La **spec `particules.md`** à écrire au début du chantier (DEC-139) doit partir de cette étude :
  moteur de particules, événements, collision à quatre sources, rubans, lumières, budget.
- Décalques sur personnages en espace UV (partage avec l'animation).
- Son des effets : un événement d'effet peut déclencher un son (liaison par événement, jamais par
  boucle de scrutation).
- Outil d'auteur : modules et graphe de valeurs, avec l'éditeur de P3b/P8.

### 6.7 P6e : séquenceur et film

- Effets déterministes par graine, repères d'état, rendu image par image identique à tolérance
  près ; pistes d'effets (déclencher, arrêter, régler) comme pistes de séquenceur.
- Échantillonnage temporel (flou de mouvement) : les effets doivent pouvoir être évalués à
  plusieurs instants dans l'image (sous-échantillons) : réserve pour les effets sans état.

### 6.8 P10 : rendu avancé

- Lancer de rayons sur les effets (rayons matériels comme source de collision) ; éclairage
  global des volumes ; simulation de fumée haute résolution pour les plans de cinéma.
- Brevets de la lumière (DEC-149) avant toute autre technique.

### 6.9 P3b, P8, P9b, P11 (pour mémoire)

- Éditeur : aperçu d'effets, scène d'essai, enregistrement de graine.
- Réseau : événements d'effets (3.17) dans le protocole.
- Serveurs dédiés : aucun code d'effet (DEC-101).
- Configurateurs : effets déterministes pour les captures.

---

## 7. Où le reste se range dans le plan

| Sujet | Chantier | Remarque |
|-------|:--------:|----------|
| socle de temps, graine, pas fixe d'effet | P1 | services du socle |
| dessin et calcul indirect, horodatages, tri GPU | P2 | |
| volume de froxels, grille de lumières, décalques à grappes | P3 | |
| transparence sans ordre, ombres des effets, collision par champ de distance | P3c | brevets avant |
| décalques cuits dans la texture virtuelle | P4 | cuisine d'assets |
| liste d'éclats, vents et explosions | P5 | |
| pluie, neige, océan et rivières | P6c | partage le vent et les cartes de hauteur |
| moteur de particules, rubans, lumières d'effets, outils | P6b | spec `particules.md` |
| pistes d'effets, déterminisme film | P6e | |
| lancer de rayons, volumes de cinéma | P10 | |
| événements d'effets réseau | P9 | |
| aperçu d'effets, éditeur | P3b, P8 | |

---

## 8. Les bancs de préparation à écrire avant de choisir

Chaque banc se lance sur la machine du moment (un seul à la fois), publie matériel, commande et
commit, et ne vaut que pour cette plateforme (DEC-148). Les chemins que la machine ne porte pas
sont écrits, validés à la compilation et marqués « conçus sans être mesurés » (DEC-142).

| Banc | Question | Mesure |
|------|----------|--------|
| `prep-particules-gpu` | listes mortes/vivantes avec atomiques contre alternatives (tri par préfixe) ; naissances en rafale ; dessin indirect | ms de calcul, ms de dessin, de 10⁴ à 10⁷ particules, un émetteur et 1 000 émetteurs |
| `prep-particules-rendu` | rastérisation matérielle contre calcul par tuiles contre demi-résolution | ms selon le recouvrement (1×, 8×, 32×), surdessin, qualité (erreur FLIP-image) |
| `prep-particules-transparence` | transparence à voxels adaptatifs contre WBOIT contre tri | ms et erreur FLIP-image sur une fumée dense ; partage avec B7 |
| `prep-collision-effets` | profondeur de vue, carte du dessus, champ de distance, rayons | ms, taux de particules perdues, erreur de position |
| `prep-fumee-grille` | simulation de gaz sur grille 3D, creuse allouée côté GPU, tailles 64³ à 256³ | ms par pas, mémoire, stabilité, rapport de coût à un flipbook |
| `prep-flipbook-mouvement` | flipbooks avec vecteurs de mouvement, cartes de lumière à six directions | qualité (FLIP-image), mémoire, coût du mélange |
| `prep-fluide-mpm` | MLS-MPM + rendu espace écran | particules par ms, pas par image, taille de grille, repli processeur |
| `prep-decalques` | grappes à un niveau, plafond par cellule, 10 à 1 000 ; décalques UV sur personnage | ms, plafond, mémoire (reprise de B9) |
| `prep-lumieres-effets` | milliers de petites lumières de particules dans la grille, tirage stochastique, fusion | ms, bruit, nombre de lumières |
| `prep-meteo` | pluie par couches contre particules, collision de carte du dessus, flaques | ms, mémoire, qualité |
| `prep-effets-determinisme` | effets sans état contre repères ; identité entre deux exécutions et entre GPU | écart pixel (FLIP-image), temps de saut |
| `prep-budget-effets` | budget en ms, niveaux de détail à hystérésis | stabilité du temps d'image, nombre de bascules |
| `prep-effets-cpu-gpu` | même effet sur GPU et sur processeur, avec et sans répartiteur (DEC-173) | ms des deux côtés, coût de transfert (mémoire unifiée ou séparée) |

Ces bancs ne se lancent pas sur Vulkan ni sur D3D12 ici ; les rapports le disent.

---

## 9. Par plateforme

DEC-148 : une colonne par plateforme, aucune n'est le cas général. Les cases « mesuré » n'existent
pas encore pour les effets ; tout est « conçu sans être mesuré » sauf mention.

| Sujet | Metal (macOS, iOS) | Vulkan (Linux, Android) | D3D12 (Windows, Xbox) | PlayStation | Plan de repli |
|-------|--------------------|--------------------------|------------------------|-------------|----------------|
| Particules GPU, dessin indirect | porté ; chemin de la machine du moment | porté | porté | par l'interface du constructeur, sous licence | processeur à budget réduit |
| Mesh shaders pour les nappes | lancement indirect absent sur la machine du moment (DEC-142) ; chemin plus capable écrit | selon l'extension | selon le niveau de shader | selon le kit | sprites rastérisés |
| Atomiques 64 bits | partiels sur la machine du moment (DEC-146) | selon le pilote | selon le niveau | selon le kit | deux écritures 32 bits |
| Calcul de fond à basse priorité | priorité de file à lire | priorités de file disponibles | priorités de file | selon le kit | tranches bornées dans la file de calcul (DEC-173) |
| Simulation de grille creuse | tuiles matérielles (texture éparse) à vérifier | texture éparse selon l'extension | ressources en tuiles | selon le kit | grille dense réduite |
| Transparence sans ordre à voxels | le modèle de shader exigé par Unreal pour sa version est « 6 bureau » **source** ; chez nous, WBOIT en repli (DEC-162) | idem | idem | idem | WBOIT |
| Lancer de rayons matériel (collision, ombres) | selon le matériel | selon l'extension | selon le niveau | selon le kit | champ de distance |
| Appareils mobiles (iOS, Android) | mémoire unifiée **ne doit pas** être supposée (DEC-148) ; budget d'énergie ; demi-résolution par défaut (**inférence**) | idem | n/a | n/a | niveau de détail bas |
| Navigateur (export web) | WebGPU : le moteur de Trillion3D a retiré WebGL2 le 2026-10-07 **source** ; pas de calcul de fond ; plafonds bas | idem | idem | n/a | on ne bride qu'à l'export |

Le principe : une table des chemins par effet (capacité demandée, chemin pris, repli, état) dans
chaque design, comme l'exige DEC-142. **Je ne donne aucun chiffre par plateforme** : aucune source
trouvée n'en donne qui soit comparable.

---

## 10. Ce qui n'est pas vérifié

- **Aucune revendication de brevet lue en entier.** Seules les revendications 1 de deux brevets
  NVIDIA ont été résumées par la page d'une base publique ; le brevet Activision n'a été lu que dans
  sa description ; le brevet Microsoft par fragments.
- **L'absence de brevet** sur les particules GPU, les planches d'images, la collision par champ de
  distance, les graphes d'effets et les décalques sur maillages animés est un résultat de recherche,
  pas une preuve.
- **AVBOIT** : diapositives non lues (PDF illisible dans mon outil) ; aucun chiffre de performance ;
  statut de brevet non cherché.
- **Frostbite Emitter Graph** : diapositives non lues ; je n'ai que le résumé.
- **Article de Wickedengine (2017)** : lu seulement par le résumé des résultats de recherche (la
  page elle-même n'a pas pu s'ouvrir).
- **Wronski (2015)** : son remède précis n'a pas été lu ; je n'ai que l'énoncé du problème.
- **Chiffres rapportés** : le banc de calcul par tuiles (fil de discussion) est anecdotique ; les
  chiffres de Puget, de forum, d'Unreal et du mobile sont des ordres de grandeur d'utilisateurs ;
  celui de WebGPU-Ocean est une déclaration d'auteur ; le « moins de 4 ms » contre « 10 ms » de
  l'article neuronal se contredisent. **Aucun n'est repris comme mesure.**
- **Licences** : Splash, WebGPU-Ocean, Godot (MIT de mémoire), lecteur Rust de VDB ; fichier de
  licence de Flow 2 à relire.
- **Éclairs, distorsion de chaleur, effets d'écran, réseau, niveaux de détail d'effets** : aucune
  recherche n'a abouti sur ces sujets (limite de la session). Ce sont des inférences.
- **Houdini, Embergen, dispositifs de simulation hors ligne, VDB en jeu** : non cherchés.
- **Unity strips, Horizon Zero Dawn, Naughty Dog (flipbooks par densité)** : non confirmés.
- **Dates** : la plupart des sources de moteurs sont des pages de documentation sans date lisible ;
  les travaux de 2006, 2007, 2010, 2014, 2015 sont **anciens mais restent la base** ; la
  publication la plus récente est l'AVBOIT du SIGGRAPH 2025 (12 août 2025) et un article arXiv
  d'avril 2026.

---

## 11. Dix recommandations

1. **Un seul moteur de particules GPU, avec listes mortes/vivantes, dessin indirect et événements en liste, et sa version processeur à grille réduite**, sous le répartiteur de DEC-173. Chantier : P6b (spec), P2 (indirect). Banc : `prep-particules-gpu`.
2. **Un contrat de collision à quatre sources** (profondeur de vue, carte du dessus, champ de distance, rayons), purement visuel, jamais de retour vers le jeu. Chantier : P3c, P6b. Banc : `prep-collision-effets`.
3. **Un seul volume de froxels pour brouillard, translucidité sans ordre et ombres portées des effets ; un seul empaquetage de lumières lisible par les effets.** P3, P3c. Banc : reprise de B7 et B9.
4. **Transparence sans ordre en chemin principal, WBOIT en repli ; lecture des brevets d'Activision sur la technique avant P3c.** P3c. Banc : `prep-particules-transparence`.
5. **Décalques en trois étages** (cuits dans la texture virtuelle ; à grappes à **un seul niveau de grille** ; espace UV sur personnages), pour rester loin du brevet de subdivision hiérarchique. P3, P4, P6b. Banc : `prep-decalques`.
6. **Fumée et feu en trois paliers** (flipbooks à mouvement et cartes de lumière ; sprites éclairés ; grille 3D creuse allouée côté GPU), explosions héros précalculées à la cuisine. P4, P6b, P10. Bancs : `prep-flipbook-mouvement`, `prep-fumee-grille`.
7. **Fluides d'effet par MLS-MPM et rendu en espace écran, en module éteint par défaut, deux versions, sans retour**. P6b. Banc : `prep-fluide-mpm`.
8. **Météo en trois étages** (couches, particules proches avec carte du dessus, impacts et flaques), mise à jour seulement quand une cellule ou un objet mobile change. P6b, P6c. Banc : `prep-meteo`.
9. **Budget d'effets en millisecondes mesurées par horodatage GPU, avec quatre niveaux de détail à hystérésis et plafonds signalés.** P2, P6b. Banc : `prep-budget-effets`.
10. **Effets déterministes : graine par hachage, pas fixe, position sans historique quand c'est possible, repères d'état sinon ; événements (jamais particules) sur le réseau.** P1 (services), P6e, P9. Banc : `prep-effets-determinisme`.

### Questions pour le mainteneur (recommandation en premier)

1. **Brevets des effets : confier au conseil la liste de 2.1 (cinq brevets) et l'AVBOIT avant P3c ?**
   *Recommandé : oui, avec la règle de 2.3 comme restriction de conception en attendant.* Autre
   option : ne rien restreindre avant l'avis.
2. **Fumée en grille 3D : l'écrire (palier haut) dès P6b ou la reporter à P10 ?**
   *Recommandé : l'écrire en P6b avec sa version processeur à grille réduite, bloquée là où le matériel manque (DEC-142), allocation côté GPU.* Autre : P10 seulement.
3. **Éclairage des particules : par la grille de lumières partagée (mêmes plafonds que les décalques), ou par un chemin à part ?**
   *Recommandé : grille partagée.* Autre : chemin à part plus simple mais qui double le coût.
4. **Décalques sur personnages en espace UV : accepter la mémoire par personnage avec plafond visible ?**
   *Recommandé : oui, plafond réglable, rendu-cible réutilisé.* Autre : décalques attachés aux os (glissent).
5. **Outil d'auteur : modules plus graphe de valeurs (recommandé), ou graphe seul à la manière de Frostbite/Unity ?**
   *Recommandé : modules + graphe de valeurs.* Autre : graphe seul.
6. **Fluides MLS-MPM en module éteint par défaut ?**
   *Recommandé : oui.* Autre : le laisser hors du premier jeu de modules et le sortir en P10.
7. **Éclairage neuronal de la fumée : le garder comme piste de recherche hors chemin principal ?**
   *Recommandé : oui.* Autre : l'ouvrir en chantier.
8. **Déterminisme du film : accepter que l'identité entre deux GPU soit à tolérance (FLIP-image), pas à l'octet ?**
   *Recommandé : oui, avec chemin sans atomiques ordonnés pour le film.* Autre : exiger l'identité à l'octet (pas réaliste sur GPU).
9. **Niveaux de détail d'effets : quatre degrés par défaut (plein, demi-débit, demi-résolution, flipbook) ?**
   *Recommandé : oui, réglables.* Autre : trois degrés.
10. **Lever la confusion « FLIP » : nommer « FLIP-image » (comparaison) et « FLIP-fluide » dans tous les documents ?**
    *Recommandé : oui.* Autre : laisser le contexte trancher.

---

*Sources principales (consultées pendant cette étude)* : documentation d'Unreal sur la transparence
à voxels adaptatifs ; page et diapositives du cours « Advances in Real-Time Rendering in Games »
2025 (Activision, Drobot) ; page de recherche Activision ; page EA sur le graphe d'émetteurs
Frostbite (GDC 2018) ; page de la présentation EA sur le rendu volumétrique unifié (2015) ; article
de moteur sur la simulation de particules GPU (2017) ; documentation Godot sur les particules, les
attracteurs et les collisionneurs ; documentation Unity sur le VFX Graph ; dépôt Bevy Hanabi ;
articles et dépôts sur NVIDIA Flow ; page NVIDIA FlameWorks (GTC 2014) ; GPU Gems 3, chapitre 30 ;
arXiv 2604.03748 ; articles Codrops et 80.lv sur les fluides MLS-MPM ; billet « Fixing screen-space
deferred decals » (2015) ; diapositives de Tatarchuk sur la pluie (2006) ; billet sur des effets
déterministes pour les tests d'images ; documentation de reproductibilité du simulateur Isaac ;
pages de brevets de Google Patents, Justia et USPTO pour les brevets du chapitre 2.
