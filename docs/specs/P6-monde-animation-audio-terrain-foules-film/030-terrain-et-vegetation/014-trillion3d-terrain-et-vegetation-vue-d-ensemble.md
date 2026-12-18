# Terrain et végétation de Trillion3D — partie 1/3
Index : [trillion3d-terrain-et-vegetation.md](013-trillion3d-terrain-et-vegetation.md)

## 1. Vue d'ensemble

### 1.1 Ce que Trillion3D sait faire

| Capacité | Où | Quand |
|---|---|---|
| Terrain en champ de hauteurs, en composants dessinés chacun au niveau de détail que sa taille à l'écran demande, soudés entre eux | moteur, module `terrain` | exécution, construit par tranches de temps |
| Jusqu'à 16 couches de matière peintes (un poids par échantillon), mélangées dans un graphe de matériau | moteur | exécution |
| Écriture en place par région : hauteurs, décalages horizontaux, trous, poids | moteur | exécution |
| Collision : un champ de hauteurs Jolt par composant, matière physique par quad | moteur et module WebAssembly de physique | exécution ; une cuisson existe aussi à la compilation pour un terrain statique régulier |
| Chargement des composants par distance à des sources de streaming | moteur | exécution |
| Herbe sur un terrain, là où une couche est peinte, par variétés | moteur, partie `grass` | exécution, sur le processeur |
| Copies d'un modèle compilé (`object.instances`) : nombre aléatoire, fondu, mise à l'échelle par la densité | moteur, module `foliage` | exécution, coupe par copie sur le GPU |
| Végétation lointaine voxélisée en briques de 4³ ; constructeur HLOD `instanced` | compilateur | compilation (étude géométrie et LOD) |
| Mode Paysage : sculpture, peinture, splines, import et export de cartes de hauteurs (le mode, son nom et ses réglages viennent de l'app de référence : 8.2) | éditeur | document |
| Mode Feuillage : peinture d'instances, volumes procéduraux, herbe par couche (le mode et ses outils viennent de l'app de référence : 8.2) | éditeur | document |
| Couches de dispersion (« scatter ») : règles, masque, graine | éditeur, héritage d'ADS | recalculées à l'exécution |

AI Desktop Studio (ADS) est l'ancien éditeur de bureau du même mainteneur ; l'éditeur web a repris son modèle de
relief et de dispersion tel quel (`src/model/world.ts`).

### 1.2 Deux chaînes qui se touchent peu

| | Moteur | Éditeur |
|---|---|---|
| Terrain | un objet `terrain` : composants, niveaux, collision, couches | un document de relief (carte EXR de base, retouches par blocs de 64 échantillons, masques) transmis au terrain du moteur par région |
| Végétation posée | `object.instances` : une ligne de lot par copie, aucun nœud | instances rangées en cellules de 32 m dans le document, dessinées comme des placements de modèle chargés un à un, plafonnés à 5 000 |
| Herbe | `terrain.grass` : pièces par composant et par variété | herbe propre (`grassField.ts`), cellule par cellule ; elle ne passe pas par `terrain.grass` |
| Dispersion par règles | absente | couches d'ADS, recalculées d'après le relief |

Le fossé est avoué par l'éditeur : le commentaire de son dessinateur de feuillage dit que le tampon d'instances du moteur n'est « pas utilisé ici encore » (`runtime/foliageSurface.ts`), alors que le moteur le fournit
depuis le 2026-11-09 (`92febbcf63`). Les audits de l'éditeur sont en retard sur le code ; le code lu fait foi.

## 2. Terrain

### 2.1 Représentation et résolution

Un terrain est une grille de `composantsX · grain + 1` par `composantsZ · grain + 1` hauteurs, en flottants 32
bits et en mètres, rangées ligne par ligne. Un composant est un carré de `grain` quads de côté ; deux voisins
partagent leurs échantillons de bord. Le terrain porte aussi, par échantillon, un octet de poids par couche ; par
quad, un drapeau de trou ; par composant, un drapeau de présence et un compteur de révisions (que l'herbe lit pour
savoir si elle doit repousser) ; et, facultatifs, deux flottants de décalage horizontal par échantillon.

Le niveau `L` d'un composant garde un échantillon sur `2^L` par axe, sans jamais rééchantillonner : à 256 quads, 9
niveaux, le dernier n'a que les quatre coins. Les sommets d'un niveau sont rangés anneau d'abord (les `4n` du bord
dans le sens trigonométrique depuis le coin le plus proche de l'origine), puis les intérieurs ligne par ligne ; tous
les quads du terrain sont coupés par la même diagonale. Un quad de niveau est omis quand tous les quads du niveau 0
dessous sont des trous. Chaque sommet porte la coordonnée de son texel de poids, au centre du texel. Chaque niveau
gardé est une géométrie dynamique du monde, de boîte maximale égale à celle du composant agrandie d'un quart et d'un
mètre, portée par un maillage-gardien caché pour que sa ressource reste découpée ; le maillage visible porte la
géométrie du niveau choisi. Sont gardés : le niveau plus fin que celui dessiné (découpé avant qu'un œil plus proche
le demande) jusqu'au plus grossier, et celui que le maillage peut encore dessiner.

Mesure de référence du moteur : 8 × 8 composants de 256 quads, 4 km² à 1 m. Un composant de 256 quads au niveau 0 a
66 049 sommets. Calcul de l'étude, non mesuré : 2 049² hauteurs de 4 octets font environ 16,8 Mo.

**Conversion de l'éditeur** (`runtime/terrainGrid.ts`). Le moteur exige exactement `composants · grain + 1` de côté
et un seul grain pour x et z, ce que le relief d'ADS n'a pas. L'éditeur prend le grain propre du relief s'il est
permis et divise les deux côtés ; sinon le premier grain permis dans l'ordre 64, 128, 32, 256, 16 qui les divise ;
sinon, en dernier recours, il complète par des trous, les échantillons hors bord répétant le bord. L'espacement est le
plus court des deux pas, l'autre axe étiré par l'échelle du nœud. Un petit grain réduirait le remplissage mais
multiplierait composants, dessins, niveaux et corps de collision. Le champ `grain` d'un relief est de 64 par défaut,
avec un commentaire « 64 ou 128 » alors que les grains permis vont de 16 à 256 : écart à signaler.

### 2.2 Couches de matière et mélange

Jusqu'à 16 couches, quatre par texture RGBA. Chaque composant porte une instance du matériau du terrain avec une
texture de `grain + 1` texels de côté par groupe de quatre couches (264 Ko à 256 quads), remplie depuis les poids et
réécrite sur les seuls texels d'une écriture (les lignes de texels traversées sont seules envoyées). Un matériau dont
le graphe ne nomme aucun paramètre de poids est porté tel quel. Une lecture de texture par groupe de quatre couches et
par pixel, plus les entrées de chaque couche.

Trois modes de mélange par couche : par poids (somme pondérée), par hauteur (le poids devient borne(interpolation(−1, 1,
poids) + hauteur, 0,0001 ; 1), puis toutes les couches pondérées sont renormalisées par leur somme), par alpha (posée
par-dessus les autres selon son poids). Le mode par poids ne normalise pas : le peintre écrit des poids de somme 1. La
couche **dominante** d'un quad est celle qui pèse le plus sur ses quatre échantillons, à condition d'atteindre son poids
minimal ; elle nomme la matière physique du quad. Un quad sans couche dominante prend la matière de son composant, puis
celle du terrain.

**Côté éditeur**, le sol est limité à **quatre matières** (canaux R, G, B, A d'une image de poids PNG partagée), parce
que le modèle d'ADS n'en a que quatre : l'éditeur n'utilise qu'un quart des couches du moteur. Le look est un graphe
unique qui lit la position du monde (les albédos sont étirés une fois sur le terrain), avec une teinte d'édition
multipliée ; sa place et sa teinte sont des paramètres du graphe, donc un terrain déplacé ou redimensionné ne relit rien.
Le mélange par hauteur n'a pas de hauteur par couche dans le document : il n'agit que comme renormalisation.

### 2.3 Sculpture et peinture

Tout est dans l'éditeur ; le moteur n'expose que les écritures par région. Le document garde un relief de base (EXR flottant 32 bits) et des **couches de retouches** : deltas empaquetés par bloc de 64 échantillons
(base64 de flottants), alpha signé (1 = deltas tels quels, négatif soustrait), verrou, masque facultatif (peint, par hauteur ou par pente) ; un coup ne réécrit que les blocs touchés. Outils : élever et creuser (Maj),
effacer, lisser, aplanir (cinq modes), rampe, érosion, érosion par l'eau, bruit, miroir, région (masque commun), copier-coller avec gizmo, splines ; pinceaux cercle, alpha, motif, composant, quatre profils
d'adoucissement (linéaire par défaut, celui d'ADS), argile, pression du stylet. Réglages en 5.4.

Peindre le sol écrit les poids de la couche active ; Maj efface ; lisser, aplanir et bruit agissent aussi sur les poids.
Chaque trait peint **une seule image partagée par terrain**, enregistrée dans le document à la fin du trait : l'annulation
et le trait d'un agent pendant celui d'un utilisateur restent justes (`1a8283ea`). Un terrain verrouillé refuse chaque coup.
Les poids suivent le mélange du moteur ; le jeu, le feuillage et l'érosion les lisent tels que dessinés, sur le terrain le
plus haut.

### 2.4 Niveau de détail et jointures

**Choix** (`lod.ts`). On prend le niveau le plus grossier dont l'erreur (plus grande distance d'un échantillon à la surface
que le niveau dessine, décalages et contour de trou compris) reste sous `pixelError` (1 pixel par défaut) au point le plus
proche du composant : c'est la règle de la coupe de clusters, un niveau ne change que là où le changement est sous le
pixel. L'erreur est mesurée par quad, jamais décroissante d'un niveau au suivant, et remesurée sur les seuls quads qu'une
écriture touche. Un niveau plus grossier que celui porté n'est pris qu'au-delà de 10 % de distance en plus. Le niveau est
choisi pour chaque vue, au zoom dont elle dessine ; un seul maillage sert toutes les vues, au niveau le plus fin qu'une
quelconque demande. Un œil immobile sans écriture coûte une comparaison.

**Changement.** Le maillage visible prend la géométrie du nouveau niveau, mais le monde continue de dessiner l'ancien tant
que toutes les pages du nouveau ne sont pas résidentes ; entre-temps le composant peut dessiner l'un ou l'autre niveau et
aucun autre changement ne démarre. Un composant sans niveau reçoit d'abord le plus grossier (quatre échantillons) pour être
dessiné et solide aussitôt.

**Jointures.** Chaque côté partagé par deux composants est dessiné au **niveau d'arête**, le plus grossier que l'un des
deux peut dessiner maintenant, les deux niveaux de chaque côté pendant un changement. Chaque niveau **effondre** les points
intérieurs de son côté sur la grille du niveau d'arête, avec les normales de cette grille : les deux côtés se rejoignent
au bit près, sans fissure quels que soient les niveaux, changement compris ; les triangles qu'un effondrement vide ne
dessinent rien. Le coin d'un composant prend la normale du niveau 0 dans tous les niveaux, car jusqu'à quatre composants de
niveaux quelconques le dessinent. Les côtés sont réécrits sur place, anneau d'abord : quelques centaines de sommets envoyés.

### 2.5 Construction et streaming

Les maillages sont construits **sur le fil principal, par tranches** : la part de l'image accordée au fil principal (2 ms)
va aux terrains, la première pièce est toujours admise, avant la première image tout est construit. Ordre : les composants
qui ne dessinent rien, puis ceux dont le niveau manque, puis les niveaux gardés d'avance, chaque fois le plus proche d'une
source d'abord. La charge d'un composant (collision, boîte, erreurs, textures de poids) précède ses niveaux, une ligne
d'échantillons par pièce. Un composant est dessiné et solide une fois sa charge faite, par son niveau le plus grossier. Un
saut de caméra ne bloque jamais une image : l'image converge vers les niveaux demandés.

Un composant présent est tenu tant que sa boîte, vue du dessus, est dans la portée de chargement de l'œil d'une vue ou d'une
source, et lâché à 10 % de portée en plus (pour qu'une source en bordure ne le charge pas et ne le lâche pas à chaque pas).
Un composant absent est lâché aussitôt. Les sources sont celles du monde découpé : l'œil de chaque vue tant que la caméra
en est une, et les formes des sources que la page ajoute. Le monde découpé en cellules est décrit dans l'étude géométrie et
LOD ; le terrain n'en emprunte que le mécanisme de sources. L'éditeur lance un jeu une fois chaque composant construit, 20 s
au plus : le moteur ne promet pas « tout est construit, collision comprise ».

### 2.6 Écriture et collision

Une écriture de hauteurs réécrit, dans chaque niveau gardé qui les lit (une normale lit jusqu'à un pas de son niveau plus
loin), les sommets concernés puis les côtés effondrés ; le monde envoie ce qui a bougé et ne découpe rien. Les trous
reconstruisent les triangles : une nouvelle liste que le monde découpe, l'ancienne dessinée entre-temps.

Chaque composant chargé est solide : un maillage statique caché, au coin du composant, dont le corps est un champ de
hauteurs de la bibliothèque Jolt sur `grain + 1` échantillons de côté, quantifié sur 16 bits (le maximum de Jolt) sur la
plage des hauteurs avec 64 m de marge. Un **trou** est un quad sans matière : les corps tombent à travers, les rayons, les
roues et le personnage le traversent, mais les lancers de formes et les chevauchements le rencontrent encore. Les
décalages horizontaux restent hors de la collision. Une écriture dans la plage reste en place ; hors plage, le champ est
refait sur ses hauteurs. Avant l'écriture, les corps dynamiques et le personnage au-dessus du sol changé sont rassemblés
avec ce que l'écriture élève sous eux ; après, ils sont remontés de cette valeur ou réveillés ; aucun autre corps ne l'est.
La friction et la restitution se combinent par sous-forme ; une roue rencontre la friction du quad touché.

La compilation sait aussi cuire un champ de hauteurs pour un terrain statique : le cuiseur reconnaît une grille régulière en
x et z, un sommet par point, et publie le plus grand écart de hauteur entre les deux diagonales de chaque cellule
(`physics_cook/height.rs`). Ce chemin sert les scènes compilées, pas l'objet `terrain`.

## 3. Végétation

### 3.1 Quatre sources

| Source | Placement | Stockage | Dessin |
|---|---|---|---|
| Feuillage peint | pinceau, remplissage, instance seule | cellules de 32 m du document | placements de modèle, 5 000 au plus |
| Feuillage procédural | simulation d'écosystème dans un volume | mêmes cellules, étiquetées du volume | idem |
| Herbe de couche | repousse autour de l'œil d'après le poids de la couche | aucun | herbe de l'éditeur ou `terrain.grass` |
| Dispersion d'ADS | règles, masque, graine, relief | aucun, recalculée | cellules du feuillage |

### 3.2 Peinture et règles

Un **type de feuillage** est un modèle compilé et les règles de son pinceau. Une instance range 11 flottants (44 octets) : x y z,
rotation x y z, échelle x y z, décalage z, étiquette de volume (0 = peinte). Un trait ne décode que les cellules touchées et
ne réécrit qu'elles ; les autres gardent leur identité, donc l'annulation, le rendu et l'enregistrement voient ce qui a changé
par référence. La peinture ajoute par coup πr² × densité × densité de peinture / 100 m² points tirés au hasard, moins ce
qui est déjà là, filtrés par les règles du type ; l'effacement garde densité × densité d'effacement. « Réappliquer » repasse
les règles sur les instances sous le pinceau (onze drapeaux), « Une instance » pose au curseur (pinceau de 0,2 m), « Remplir »
couvre un terrain entier ou chaque face d'un cube ou d'un plan que la pente permet, à densité × surface. Les tirages sont les
mêmes pour le pinceau, le volume et l'herbe : une graine donne la même forêt. Une instance est « invalide » quand elle flotte à
plus de 5 cm du sol. Les champs de type sont en 5.5.

**Dispersion d'ADS** (propre au mainteneur). Une couche porte des modèles pondérés, une graine, des règles, un masque (peint,
par hauteur ou par pente), une zone, un suivi du relief (`none`, `brush`, `layer`), une catégorie `props` (collision possible) ou
`grass` (jamais de collision). Chaque point d'une grille accepte avec la probabilité densité × espacement² (bornée à 1) ; ses
nombres viennent d'un hachage de l'adresse de cellule : un voisin reconstruit ne décale pas les points des autres. Les règles
sont en 5.6.

### 3.3 Placement procédural

Un **volume procédural** est une boîte au sol remplie par une simulation : des graines tombent ; à chaque étape chaque plante vieillit, grandit selon sa courbe d'échelle et lance de nouvelles graines ;
là où deux plantes se recouvrent (rayons de collision, ou ombre), la plus faible disparaît (priorité, puis la plus jeune, puis la plus petite) ; les types qui aiment l'ombre poussent dans une seconde passe.
Le volume entier est **une seule tuile** : pas de couture, la graine décide de tout. « Resimuler » remplace ce que le volume avait posé et laisse le peint. Des **volumes bloquants** interdisent la pousse ou la
réduisent selon une courbe de densité vers le bord. Réglages en 5.5.

### 3.4 Herbe

**Herbe du moteur** (`terrain.grass(world, terrain, options)`). Chaque variété nomme un modèle compilé ; champs en 5.7. Chaque variété pousse sur chaque composant, coupée en sous-sections au-delà de 65 536 copies ;
le point de chaque cellule (`⌈√(aire · densité / 100)⌉` de côté) est jitteré par deux nombres d'un flux dont la graine mêle le nom de l'herbe, la place du composant, celle de la sous-section et le rang de la variété ;
il est gardé là où le poids de la couche, interpolé bilinéairement, est dans la plage et pas sous le nombre suivant ; jamais sur un trou ; posé sur le triangle de son quad tel que dessiné, mis à l'échelle, tourné, sa
verticale couchée selon la normale du triangle.

**Pièces et bandes de garde.** L'herbe d'un composant est une pièce par variété. Une pièce pousse quand l'œil d'une vue est à moins de 1,3 fois la distance de coupe de fin de sa variété et que son composant est
dessiné ; elle est lâchée à plus de 1,4 fois. La plus proche pousse d'abord, une colonne de sa grille par étape du budget du terrain. Une écriture de hauteurs, de poids ou de trous repousse les pièces du composant, **les
copies d'avant restant dessinées jusqu'à ce que les neuves le soient : jamais une image sans herbe**. Une image où le terrain travaille regarde 64 pièces dressées et lâche celles au-delà de leur bande ; œil immobile ou
mobile, rien n'est alloué. Chaque pièce est les copies d'**un** modèle sous un nœud enfant du terrain, coupées et fondues copie par copie sur le GPU, hors de toute sélection et de toute requête, jamais enregistrées.

**Herbe de l'éditeur** (`grassField.ts`, la seule utilisée ; `ecarts-moteur.md` la dit « ouverte »). Même idée par cellules de 32 m autour de l'œil : un point de grille jitterée est gardé là où le poids de la couche
bat un tirage de 0 à 1 ; quatre cellules par image, les plus proches d'abord ; l'œil doit bouger de 8 m avant qu'on repèse ; sans coupe, portée de 200 m ; un type de densité supérieure à 1 pousse plus dense.

### 3.5 Copies, fondu, coupe, ombres

`object.instances(source, { capacity })` donne une copie par rang de lot, sans nœud, sans lumière du fichier, sans corps : chaque maillage du modèle dessine une ligne de plus par copie dans le lot que ses autres
placements partagent (mêmes pages, images, tampons). Un modèle découpé en cellules est refusé. Chaque copie porte un **nombre aléatoire** (lu par le graphe de matériau), un **fondu** de début et de fin de coupe (1 en
deçà du début, 0 à la fin) et, si le réglage est actif, une **mise à l'échelle par la densité** : la copie `i` n'est dessinée que si son nombre n'est pas au-dessus de `foliageDensityScale`. Le point de mesure du fondu
et de la coupe est le **centre de la boîte de toute la copie**, commun à tous ses maillages. Une copie garde le fondu avec lequel ses pages d'ombre en cache ont été dessinées. Coût : cinq flottants par copie ;
`setMatrices` de `k` copies coûte `k · (S + 1)` produits de matrices et `k · S` lignes envoyées (`S` les maillages du modèle) ; une image sans écriture ne coûte rien au processeur.

Un monde sans copie exécute les programmes d'avant les copies (1 424 sur 1 428 identiques octet pour octet) ; les variantes (décodage à huit tampons, coupe au quinzième emplacement, candidats des ombres du soleil au
neuvième) sont compilées hors image une fois qu'une copie qui se fond est dessinée ; un appareil sans neuvième tampon de stockage garde les candidats d'avant. La mobilité d'un objet décide de la couche du cache
d'ombres où ses pages arrivent (étude lumière et reflets).

### 3.6 Végétation et monde découpé

Deux sortes de cellules cohabitent et ne se parlent pas. Les cellules de l'éditeur (32 m) ne sont qu'un rangement du document et
un moyen de ne réécrire que ce qu'un trait a touché. Les cellules de la partition du moteur chargent les modèles compilés en
monde découpé autour de sources de streaming ; un tel modèle ne peut pas être source de copies. La végétation lointaine peut
entrer dans un HLOD (briques voxélisées de 4³, constructeur `instanced` où l'objet est son maillage source posé ; chaînes d'arbres
gardées toujours chargées sur la dernière couche). Conséquence : le moteur dessine beaucoup de copies d'un modèle simple, et
découpe un monde en cellules, mais rien ne relie les deux (Q-3).

### 3.7 Coupe et plafond dans l'éditeur

Quand l'œil bouge de 4 m, le dessinateur repèse chaque cellule de 32 m : part dessinée 1 avant le début de coupe, 0 après la fin, linéaire entre (fin à 0 = jamais coupé), multipliée par la densité du monde pour un
type qui s'y met à l'échelle. Les cellules, triées par distance, consomment un budget de **5 000 placements vivants** ; la dernière est éclaircie à ce qui reste. L'éclaircissement est régulier : le modèle `i` d'une cellule
dessine l'instance `(i × 7 919) mod n`. Deux cellules au plus se construisent à la fois ; une cellule non dessinée rend ses placements. Le groupe `foliage` écrit 0, 0,4 et 0,8 aux niveaux `smooth`, `balanced`, `fine`,
rien à `max` et `cinematic` (étude niveaux de rendu, 2.8).

### 3.8 Vent

Trillion3D n'a **pas de système de vent pour la végétation**. Trois mécanismes génériques existent : un décalage de position écrit dans
le graphe de matériau, appliqué à chaque sommet dans toutes les passes (l'exemple balance une feuille d'autant plus que son UV est
haut), avec réglages d'objet (évaluation, distance d'arrêt, écriture de vitesse, invalidation du cache d'ombres) et un arrêt du
balancement dans les niveaux de clipmap du soleil au-delà d'un seuil (biais de 3, de 0 à 30) ; une collection de paramètres de matériau
partagée par tous les graphes qui la lisent ; et un clip de vent d'os (direction, angle, fréquence). Aucun réglage de vent propre à
l'herbe ou au feuillage de l'éditeur n'a été trouvé [à vérifier].

## 4. Coûts et budgets

| Poste | Valeur | Nature |
|---|---|---|
| Choix de niveau, terrain 8 × 8 × 256, œil mobile | 2,4 µs par image (médiane), 51 µs au 99e centile ; 0,3 µs à l'arrêt | mesuré, Node |
| Construction du niveau 0 d'un composant de 256 quads | jusqu'à 53 ms, étalée | mesuré, Node |
| Chargement de 64 composants | 0,3 à 0,9 s de fil principal, étalées ; collision environ 0,1 s ; 34 Mo de mots emballés en 25 à 60 ms | mesuré, Node |
| Part du fil principal accordée aux terrains | 2 ms par image | règle du moteur |
| Coup de pinceau de 21 × 21 | écriture 0,06 ms ; image qui l'envoie 3,9 ms (médiane), 176 Ko ; collision 1,9 Ko, 0,02 à 0,03 ms | mesuré, Node |
| Textures de poids | 264 Ko par composant de 256 quads et par groupe de quatre couches | calcul du moteur |
| Collision | au plus 330 Ko par composant de 256 quads, dans `budget.physics.memoryBytes` | calcul du moteur |
| Champ de collision refait | 0,5 ms (64 quads), 3,7 ms (256) | mesuré |
| Herbe, une pièce de 16 384 cellules | 3,3 ms (203 ns la cellule), 13 µs par étape ; image fixe 0,2 µs ; œil mobile 3,5 µs pour 64 pièces | mesuré, Node |
| Feuillage de l'éditeur, 94 709 instances | remplir 254 ms ; enregistrer 252 ms ; orbite 16,7 / 18,2 / 184 ms (médiane / p95 / pire) ; saut de 57 ms ; tas JS 0,6 Go | mesuré, Chrome sans tête, M2 Max, WebGPU, terrain de 512 m |
| 1 040 836 instances | remplir 2,2 s ; enregistrer 907 ms ; trait de 77 coups 53 ms ; effacement 50 ms ; orbite 16,7 / 17,5 / 195 ms ; saut de 200 m 207 ms ; tas 1,4 Go | idem |
| Dans les deux cas | 3 900 à 5 000 instances dessinées ; repères : 100 000 `object.mesh` partageant tout = 12 images par seconde et +1,6 Go, 20 000 placements = 60 images par seconde et 2,4 Go | idem |
| Document, une instance | 44 octets ; environ 45,8 Mo pour 1 040 836 | calcul de l'étude |
| Éditeur, terrain 2049² (1 024 composants), rayon 50 m | déplacement : sculpter 3,6 → 2,5 ms, lisser 7,3 → 2,1 ms ; réécriture des blocs 11,1 → 5,4 ms ; cercles du pinceau 4,6 → 0,2 ms ; trait sur 513² : 18 ms en moyenne, 33 ms au 95e centile, aucune tâche longue | mesuré le 2026-11-05 |

La médiane de 16,7 ms en orbite est celle de la synchronisation verticale ; le pire de 184 à 195 ms est un saut de caméra, pas une image
typique. Le moteur n'a pas de budget de cadence propre au terrain, seulement les 2 ms de fil principal.

## 5. Réglages

### 5.1 Terrain du moteur

| Nom | Plage | Défaut | Effet |
|---|---|---|---|
| `components` | deux entiers > 0 | obligatoire | composants en x et z |
| `grain` | 16, 32, 64, 128, 256 | 64 | quads par côté |
| `quad` | > 0 | 1 m | mètres entre échantillons |
| `heights` | `(c0 · grain + 1) × (c1 · grain + 1)` | plat à 0 | hauteurs en mètres |
| `material` | un matériau | `meshStandard` gris | porté par chaque composant |
| `loadingRange` | > 0 | infini | portée de chargement depuis une source |
| `layers` | 0 à 16 | aucune | `name`, `blend` (`weight`, `height`, `alpha`), `physicalMaterial` (nom, friction ≥ 0, restitution 0 à 1), `minimumWeight` |
| `physicalMaterial` | idem | celle du monde | matière des quads sans couche dominante |
| `collision` | booléen | vrai | composants solides |

Constantes internes : hystérésis de niveau 0,1 ; marge de déchargement 0,1 ; fil principal 2 ms ; collision 64 m de marge et 16 bits ;
pièces d'herbe regardées par image 64 ; bandes de garde 1,3 et 1,4.

### 5.2 Réglages du monde touchant terrain et végétation

| Nom | Défaut | Plage | Effet |
|---|---|---|---|
| `pixelError` | 1 | ≥ 0 | erreur en pixels du choix de niveau du terrain et de la coupe de géométrie ; 0 garde le niveau 0 |
| `worldStreamingCameraSource` | vrai | booléen | l'œil de chaque vue est une source de streaming, terrains compris |
| `foliageDensityScale` | 1 | 0 à 1 | part des copies qui se mettent à l'échelle dessinée |
| `grassDensityScale` | 1 | ≥ 0 | multiplicateur de densité de l'herbe |
| module `terrain` | allumé | | éteint : composants, maillages, textures, collision, herbe, pas d'image et budget lâchés ; terrains laissés déclarés dans la scène ; créations refusées (`MODULE_OFF`) |
| partie `grass` | allumée | | éteinte : l'herbe seule est lâchée |
| module `foliage` | allumé | | éteint : plus aucune copie « à l'échelle » dessinée ; lecture de surface et requêtes instantanées refusées |

Niveaux de rendu : `smooth` 0 et 0, `balanced` 0,4 et 0,4, `fine` 0,8 et 0,8, `max` et `cinematic` n'écrivent rien. Le groupe a été
ajouté le 2026-11-11 (`50653f063e`), lu par la mesure de la machine avec les seuils GPU 18, 42, 115 ; `viewDistance` met aussi à
l'échelle les distances de coupe des copies. Aucun niveau n'écrit un réglage de forme du terrain. Le niveau `smooth` n'a donc **aucune
végétation** : à noter pour les niveaux de Trillion3D Desktop.

### 5.3 Réglages propres à l'éditeur

Cellule de feuillage 32 m ; placements vivants 5 000 (tous types) ; cellules construites à la fois 2 ; déplacement de l'œil avant de repeser 4 m (feuillage) et 8 m (herbe) ; cellules d'herbe poussées par image 4 ;
portée d'une variété sans coupe 200 m ; portée d'une dispersion 1 000 m ; poses listées d'un coup par `terrain.scatterPoses` 4 000 ; attente avant de replacer une dispersion 250 ms ; spline par défaut : largeur 20 m,
côtés 10 m, bouts 20 m ; masque peint d'une dispersion 256 × 256 ; pinceau de feuillage : rayon 0,1 à 81,92 m (2,5), densité de peinture 0 à 1 (0,5), d'effacement 0 à 1 (0) ; `[` `]` : 5 %, Ctrl : 0,02.

### 5.4 Sculpture

Les réglages de sculpture (une cinquantaine : noyau de lissage, modes et paliers d'aplanissement, bruit, érosion, érosion par l'eau, rampe, miroir, région, collage, peinture du sol,
pinceaux) sont des défauts du moteur tiers convertis en mètres (section 8) : seuil d'érosion 64, 28 passes, pluie 128, charge 0,3, 75 pas, rampe de 20 m et côtés de 0,4, bruit 128, lissage
de détail éteint (0,3). Ils ne se reprennent pas ; l'inventaire complet est dans les réglages de sculpture de l'éditeur (`sculptSettings.ts`).

### 5.5 Type de feuillage

| Champ | Plage | Défaut | Effet |
|---|---|---|---|
| `painting.density` | 0 à 10 000 | 100 | instances par 10 m × 10 m |
| `painting.radius` | ≥ 0 m | 0 | distance minimale entre instances du type |
| `painting.scaling` | `uniform`, `free`, `lockXY`, `lockXZ`, `lockYZ` | `uniform` | axes qui partagent une échelle |
| `painting.scaleX/Y/Z` | intervalle | (1, 1) | échelle par axe, z vers le haut |
| `painting.densityAdjustmentFactor` | 0 à 1 000 | 1 | multiplicateur de « Réappliquer » |
| `placement.zOffset` | intervalle | (0, 0) | décalage le long de l'axe de l'instance |
| `placement.alignToNormal` | booléen | vrai | suit la normale du sol |
| `placement.alignMaxAngle` | 0 à 359° | 0 (illimité) | inclinaison maximale |
| `placement.randomYaw` | booléen | vrai | |
| `placement.randomPitchAngle` | 0 à 359° | 0 | |
| `placement.groundSlopeAngle` | intervalle | (0°, 45°) | pente permise |
| `placement.height` | intervalle | ± 2 621,44 m | altitude permise |
| `placement.landscapeLayers`, `exclusionLandscapeLayers` | canaux | aucun | seulement là où peint, jamais là où peint |
| `placement.minimumLayerWeight` | 0 à 1 | 0,5 | |
| `placement.collisionWithWorld`, `collisionScale` | booléen ; x y z ≥ 0 | faux ; 0,9 | refuse un point où la boîte du modèle entrerait dans un maillage de la scène ou dépasserait d'un rebord |
| `placement.averageNormal`, `averageNormalSingleComponent`, `averageNormalSampleCount` | booléen, booléen, 0 à 1 000 | faux, vrai, 10 | normale du sol moyennée sur des tracés autour du pied du modèle |
| `instance.cullDistance` | intervalle | (0, 0) | 0 = jamais coupé |
| `instance.enableDensityScaling` | booléen | faux | suit le groupe `foliage` |
| `procedural.*` | | | `collisionRadius` 1 m, `shadeRadius` 1 m, `numSteps` 3 (0 à 100), `seedsPerStep` 3 (0 à 100), `initialSeedDensity` 1, `averageSpreadDistance` 0,5 m, `spreadVariance` 1,5 m, `distributionSeed` 0, `maxInitialSeedOffset` 0, `canGrowInShade` faux, `spawnsInShade` faux, `maxInitialAge` 0, `maxAge` 10, `overlapPriority` 0, `proceduralScale` (1, 3), `scaleCurve` (0, 0)–(1, 1), `densityFalloff` éteint |
| Volume : `seed`, `tileSize`, `size` | | 42, 100 m, 100 m × 100 m | surfaces : paysage et maillages ; volume bloquant 10 m × 10 m, bloque tous les volumes |

Valeurs par défaut du feuillage : centimètres du moteur tiers lus comme mètres ÷ 100 (section 8).

### 5.6 Règles d'une dispersion

| Règle | Plage | Défaut |
|---|---|---|
| `density` | 0 à 2 par m² | 0,1 |
| `spacing` | 0,1 à 50 m | 2 |
| `minScale`, `maxScale` | 0,01 à 20 | 0,8 ; 1,2 |
| `randomRotation` | booléen | vrai |
| `randomTilt` | 0 à 45° | 0 |
| `slopeAlign` | 0 à 100 (0 vertical du monde, 100 normale du terrain) | 0 |
| `altitudeMin`, `altitudeMax` | ± 10 000 m | −1 000 ; 1 000 |
| `slopeMin`, `slopeMax` | 0 à 90° | 0 ; 90 |
| `waterDistance`, `roadDistance` | facultatifs | absents |
| graine | entier | 1 |

### 5.7 Variété d'herbe

| Champ | Plage | Défaut | Effet |
|---|---|---|---|
| `density` | 0 à 1 000 | 400 | copies par 100 m² là où la couche pèse 1 |
| `useGrid` | booléen | vrai | grille jitterée ; faux : suite de Halton |
| `placementJitter` | 0 à 1 | 1 | écart au point de grille (borné sous 0,99) |
| `startCullDistance`, `endCullDistance` | ≥ 0 m | 100 ; 100 | début du fondu, fin de dessin ; 0 ne fait rien pousser |
| `allowedDensityRange` | deux nombres | [0, 1] | poids de couche où la variété pousse |
| `scaling` | `uniform`, `free`, `lockXZ` | `uniform` | |
| `scaleX/Y/Z` | intervalles | [1, 1] | |
| `randomRotation`, `alignToSurface`, `castShadow` | booléens | vrai | |
| herbe : `enableDensityScaling` | booléen | vrai | suit `grassDensityScale` |

## 6. Édition

### 6.1 Outils

Le mode **Paysage** : nouveau terrain, ajout ou retrait d'une rangée de composants, changement de taille (avec ou sans rééchantillonnage), import (OpenEXR, RAW 16 bits, PNG 8 et 16 bits ; plage d'altitude de
± 256 m) et export (EXR, PNG 16, RAW 16 ; relief combiné, de base, ou une retouche seule), sculpture, peinture, splines (gardées dans le document, réappliquées dans une retouche « Splines » redessinée entière),
informations de couche (matière physique, dureté, poids minimal, mélange, friction, restitution).

Le mode **Feuillage** (mode distinct, colonne d'outils à part) : peindre, effacer, réappliquer, une instance, remplir, sélectionner (clic, lasso, tout, rien, invalides), supprimer, poser au sol, gizmo, cadrer. Un
panneau porte les réglages de l'outil, les filtres (paysage, maillages statiques, translucide), la palette de types (fichier de type partagé `.foliage.json` suivi par chaque scène qui l'a) et les volumes. La
dispersion d'ADS reste un calque du panneau du mode Paysage.

### 6.2 Modèle de données dans le document de niveau

| Bloc | Contenu |
|---|---|
| `world.layers` (forme d'ADS) | calques `relief` : carte EXR, origine, taille, élévation min et max, grain, retouches (deltas par bloc de 64, alpha signé, verrou, masque), jusqu'à quatre matières de sol et leur image de poids ; calques `scatter` : modèles pondérés, masque, graine, règles, suivi du relief, zone, collision |
| `landscape` | splines (points x z y, largeur, chute latérale ; chute de bout ; élever ; creuser ; couche peinte), retouche réservée aux splines, informations de couche |
| `foliage` | `types` (modèle, activé, verrouillé, fichier partagé, peinture, placement, instance, procédural, cellules d'instances), `volumes`, `grass` (types d'herbe liés à une couche, variétés), `blockingVolumes` |

`landscape` et `foliage` sont gardés à côté de `world.layers`, jamais dedans, pour qu'ADS ouvre toujours la scène ; un champ ajouté plus tard
porte son défaut, donc une scène plus ancienne s'ouvre. Unités : mètres, jamais centimètres. Un module éteint dans le projet retire du monde
construit sa part (le paysage retire `world`, `landscape` et l'herbe ; le feuillage retire types, instances et volumes mais garde l'herbe) sans
toucher le document : tout revient avec le module, et un jeu sans paysage ne demande rien au moteur.

### 6.3 Actions exposées aux agents

Le registre de l'éditeur compte **47 actions `terrain.`** et **28 actions `foliage.`**, toutes exposées par MCP.

| Famille | Actions (sans préfixe) |
|---|---|
| Terrain : gestion, import et export | `create`, `generate`, `update`, `remove`, `get`, `list`, `reorder`, `grow`, `resample`, `importHeightmap`, `exportHeightmap`, `heightAt`, `surfaceAt` |
| Terrain : retouches, sculpture, peinture, matières | `addEdit`, `updateEdit`, `removeEdit`, `reorderEdits`, `setMask`, `sculpt`, `paint`, `setBrush`, `setToolSettings`, `ramp`, `mirror`, `copyRegion`, `setPasteGizmo`, `paste`, `clearRegion`, `pickFlattenTarget`, `setGroundMaterials`, `setLayers`, `setLayerInfo` |
| Terrain : splines et dispersion | `addSpline`, `updateSpline`, `setSplinePoint`, `insertSplinePoint`, `removeSplinePoint`, `removeSpline`, `selectSpline`, `listSplines`, `applySplines`, `addScatter`, `updateScatter`, `paintScatterMask`, `setScatterMask`, `deriveScatterMask`, `scatterPoses` |
| Feuillage | `addType`, `updateType`, `removeType`, `createTypeAsset`, `saveTypeAsset`, `list`, `stats`, `instances`, `setTool`, `paint`, `erase`, `placeSingle`, `reapply`, `fill`, `select`, `removeSelected`, `transformSelected`, `frame`, `addVolume`, `updateVolume`, `removeVolume`, `resimulate`, `addBlockingVolume`, `updateBlockingVolume`, `removeBlockingVolume`, `addGrass`, `updateGrass`, `removeGrass` |

Côté moteur, onze outils d'agent de terrain nomment leur terrain par l'`id` de sa création : créer ; écrire hauteurs, décalages, trous et poids ;
régler composant, portée de chargement, matière physique (terrain et composant) ; lire une surface ; disposer. Aucun outil n'est listé pour
l'herbe [à vérifier]. `foliage.stats` dit la part d'instances dessinée à la densité du monde.

