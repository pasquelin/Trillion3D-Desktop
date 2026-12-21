# etude-effets-visuels — 3. L'état de l'art, technique par technique … 3.18 Effets déterministes pour le séquenceur et le rendu image par image
Index : [etude-effets-visuels.md](002-etudes-etude-effets-visuels.md)

> Mise à jour du 2026-12-18 : AVBOIT chiffré (010 §22), compactage et tri (009 §16), fumée en grille (009 §18), fluides (009 §19), caches (009 §20), lumière des particules (010 §24), jeux récents (008 §15).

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
| L'app de référence (le système de particules de l'app de référence) | particules GPU et CPU ; collision GPU par profondeur de l'écran ; moteur de rendu de lumières de particules ; ruban, maillage | la collision GPU lit la profondeur de la scène, donc **limitée à la vue de la caméra** ; conseil de la communauté de réserver la collision par rayons matériels aux effets bruyants **source** (forum officiel, pages de réponses) |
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
produit de Frostbite et celui d'Unity le décrivent comme un **graphe** ; l'app de référence comme une pile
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
| Profondeur de l'écran | la particule teste sa position contre la profondeur de l'image | L'app de référence, Unity, Trillion3D **source** | ne voit que la vue : les toits hors champ n'arrêtent pas la pluie ; un fil de discussion Unity décrit un contournement par une **caméra de profondeur vue de dessus** **source** |
| Champ de distance de la scène | la particule lit une distance signée à la surface, d'un champ global ou d'un champ cuit par objet ; rebond le long du gradient | Godot (collisionneur à champ de distance) ; l'app de référence en possède un global (**non vérifié** ici) ; article de 2022 sur la collision de champs de distance sur GPU (Pacific Graphics 2022, titre « Intersection Distance Field Collision for GPU ») **source** | le champ doit être mis à jour pour ce qui bouge ; précision basse près des surfaces fines |
| Primitives (boîte, sphère, plan, hauteur) | collisionneurs explicites | Godot **source** | à placer à la main |
| Rayons matériels | un rayon par particule | L'app de référence (déconseillé par les utilisateurs sauf effets bruyants) **source** (forum) | cher ; non porté partout |
| Carte de hauteur vue de dessus | pour pluie et neige : une profondeur orthographique du dessus | blog d'un artiste d'effets (« splashes spawned from an ortho camera depth pass ») **source** | une seule couche : pas de pont ni de toit à deux niveaux |

**Pour nous (inférence).** Quatre sources de collision, branchées sur un **contrat unique** : la
particule appelle « distance et normale en ce point », et la machine choisit : profondeur de la
vue (toujours disponible), carte de hauteur du dessus (pluie), champ de distance mondial (si
P3 le construit), rayons (si le matériel les porte, DEC-142, bloqué sinon et visible). Aucune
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
2. **Mise en œuvre dans un moteur connu.** Elle est présente dans la documentation de l'app de référence :
   activée par variables de console, hors de l'interface ; l'option pour la translucidité hors
   la géométrie virtualisée de l'app de référence, **particules comprises, est éteinte par défaut** ; exige le modèle de shader 6 sur
   bureau ; pas de mobile ; éteinte avec le MSAA. Limites annoncées : la réfraction et la
   distorsion ne se mélangent pas correctement ; une matière qui lit la scène derrière elle ajoute
   le fond deux fois ; dans une même tranche de profondeur, l'ordre est perdu (moyenne pondérée) ;
   des volumes translucides larges autour de la caméra baissent la précision de profondeur ; des
   marches ou des raies faibles apparaissent aux bords de recouvrement à la taille d'une cellule.
   Réglages publiés : taille de cellule de 8 pixels par défaut, sortie anticipée, distance
   maximale. **source** (documentation de l'app de référence).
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
`docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md`.

### 3.5 Éclairage et ombres des particules

**Ce que c'est.** Un sprite éclairé par les lumières de la scène (direction du nuage, ombre d'un
bâtiment sur la fumée) et qui projette une ombre (fumée qui obscurcit le soleil).

**Publié.**

- l'app de référence : un moteur de rendu de **lumières de particules** (une particule = une lumière), avec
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

**Ce que fait l'app de référence (comparaison).** les fluides du système de particules de l'app de référence (grille 3D de gaz) : décrit par Puget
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
l'océan est dans P6. Un réseau de neurones pour l'éclairage de fumée : **à ne pas faire en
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
  à dérivées explicites ; l'app de référence fournit un nœud de dérivée de décalque ; le rendu par tampon de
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
Unity : sorties « strip » ; Trillion3D : ruban à travers les particules vivantes ; l'app de référence : ruban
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
- Quand `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` convertit les plus petits morceaux en « effet visuel sans collision »,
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
- Collision de la pluie avec la vue seulement dans l'app de référence ; contournement par caméra du dessus
  dans Unity. **source** (3.3).
- Humidité : « mouillé = vernis d'eau » dans notre règle T-RND-26 (`docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md`).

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
  dans la grille de lumières ; on en plafonne le nombre ; on les fusionne au loin. L'app de référence propose
  un moteur de rendu de lumières de particules (3.5). **inférence** : pas de lumière individuelle
  au-delà d'un plafond réglable ; au-delà, fusion en une lumière de grappe. Le tirage de lumières
  stochastique de P3 (DEC-149, T-RND-4) absorbe les milliers de petites lumières ; c'est la voie
  à tester par un banc (`prep-lumieres-effets`).

### 3.13 Distorsion et chaleur

**Non vérifié** (aucune recherche aboutie). Pratique de mémoire : un sprite écrit dans un tampon
de **vecteurs de décalage** ; une passe lit la couleur de la scène décalée. Pièges : la
distorsion ne se mélange pas avec la transparence sans ordre (la documentation de l'app de référence le dit de
sa propre version, 3.4) ; la distorsion lit la scène : la copie doit être faite **avant** les
effets qui se distordent entre eux ; l'upscaler temporel mélange mal une distorsion. **inférence**.
Recommandation : la distorsion est une passe à part, après l'opaque et avant la translucidité
sans ordre, avec un masque pour l'upscaler ; la réfraction « verre héros » est traitée comme dans
`etude-matieres-eclairage.md` § 2.11.

### 3.14 Effets d'écran

**Non vérifié** (pas de recherche dédiée ; couverts par `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md` pour le flou,
la profondeur de champ, la tonalité). Reste ici : vignette de dégâts, gouttes sur l'objectif,
givre, flash d'aveuglement, onde de choc. Principe : ce sont des passes sur l'image finale, avec
une entrée par commande et un coût borné ; elles se placent **avant** l'affichage et sont des
modules séparés (DEC-101), toutes pilotables (règle 3) et réglables (règle 4). **inférence**.

### 3.15 Outils d'auteur d'effets : graphes et modules

**Publié.** Frostbite Emitter Graph (GDC 2018) ; Unity Visual Effect Graph (nœuds, GPU) ; le système de particules de l'app de référence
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

Les deux se dessinent dans l'éditeur (P3, P8) et se pilotent par commande. **Aucune logique de
jeu dans un graphe d'effet** : un effet réagit à des événements, il n'a pas de blueprint (AGENTS.md :
tout en Rust). Rechargement à chaud : la compilation se fait en arrière-plan, le pool attend ses
programmes (Trillion3D le fait déjà, **source**).

### 3.16 Budgets et niveaux de détail d'effets

**Publié.** Les conseils de la communauté de l'app de référence donnent des ordres de grandeur anecdotiques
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
- Les effets n'ont **aucune autorité** : ils ne blessent pas, ne bloquent pas ; ce qui blesse (une zone de feu) est un volume de jeu sur CPU, déclaré à part, qui commande l'effet. Un serveur dédié (P9) n'exécute aucun effet visuel : le module d'effets est absent de son build (DEC-101).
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
- Rendu image par image (P6, DEC-181) : pas de temps imposé par l'image du film, **même résultat**
  quelle que soit la vitesse du rendu ; l'option `deterministic` (DEC-154) fixe largeur de lot,
  pas de FMA choisi par la machine, un seul chemin transcendant. **Sur GPU, l'identité bit à bit
  entre matériels n'est pas garantie** (les atomiques et l'ordre des fils ne sont pas stables) :
  le banc compare avec tolérance (FLIP, DEC-162), et l'effet « film » préfère le chemin
  déterministe sans atomiques ordonnés (tri stable par indice de naissance).
- Le tirage d'un nombre aléatoire dans un shader se fait par **hachage** (graine, indice de
  naissance), comme Trillion3D (`docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/006-trillion3d-particules-vue-d-ensemble.md` § 1.1, **source**), et non par un
  générateur à état partagé.

---

