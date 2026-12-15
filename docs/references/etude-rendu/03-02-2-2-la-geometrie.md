# etude-rendu — 2.2 La géométrie … 2.4 Les tables de chemins (DEC-142)
Index : [etude-rendu.md](../etude-rendu.md)

### 2.2 La géométrie

#### 2.2.1 Vocabulaire minimal

- **Meshlet ou cluster** : un petit paquet de triangles voisins (64 à 128), traité comme une
  unité : on décide d'un coup de le dessiner ou de l'ignorer. « Cluster » s'emploie quand les
  paquets forment une hiérarchie de niveaux de détail.
- **Culling (élimination)** : ne pas dessiner ce qu'on ne verra pas : hors du champ de la
  caméra (frustum), caché derrière autre chose (occlusion), tourné de dos (backface), ou
  « cône » (un paquet dont tous les triangles tournent le dos).
- **HZB** : une pyramide d'images réduites de la profondeur, pour savoir vite si un objet est
  derrière un mur.
- **Deux passes** : on dessine ce qui était visible à l'image précédente, on bâtit le HZB, puis
  on teste le reste. Rien ne clignote, rien n'est raté.
- **LOD (niveau de détail)** : plusieurs versions d'une forme, de plus en plus simples avec la
  distance. **Erreur à l'écran** : de combien de pixels la version simplifiée diffère de
  l'originale.
- **DAG** : un graphe de paquets à plusieurs niveaux, chaque niveau simplifiant le précédent ;
  le GPU choisit, paquet par paquet, le niveau juste.
- **Bords verrouillés** : en simplifiant un groupe, on ne touche pas aux arêtes qui touchent les
  voisins, pour éviter les fissures.
- **Rastérisation logicielle** : transformer des triangles en pixels dans un programme de
  calcul, utile quand les triangles font un pixel (le circuit du GPU y est lent).
- **Visibility buffer** : une image où chaque pixel ne contient que « quel triangle de quel
  objet » ; les matériaux s'appliquent après, une seule fois par pixel.
- **Binning de matériaux** : trier les pixels par matériau pour que le GPU traite ensemble des
  pixels semblables.
- **Impostor octaédrique** : une « photo » d'un arbre prise sous une centaine d'angles, collée
  sur une carte qui tourne vers la caméra.
- **HLOD** : un niveau de détail pour un groupe d'objets (une cellule du monde).
- **Quadrique (QEM)** : la méthode classique de simplification : on retire les arêtes dont la
  suppression change le moins la forme, mesurée par une somme de distances à des plans.
- **Quantification** : stocker une position sur 16 bits au lieu de 32.

#### 2.2.2 Les construire : meshoptimizer et les meshlets

- **meshoptimizer** (Arseny Kapoulkine, licence **MIT**, admise par `deny.toml`) offre un
  constructeur de meshlets : limites d'exemple 64 sommets / 126 triangles (recommandé pour
  NVIDIA), 64/64 ou 128/128 pour d'anciens GPU AMD, cône de rejet de poids 0,25 par défaut ;
  une variante « Flex » favorise la proximité spatiale. **source**
  (https://github.com/zeux/meshoptimizer)
- **Choix de Bevy** : 128 triangles max, partitionnement du graphe des triangles par la
  bibliothèque METIS avec un déséquilibre minimal, viser 126 triangles ; moins de petits paquets
  coincés pendant la simplification. **source**
  (https://jms55.github.io/posts/2025-03-27-virtual-geometry-bevy-0-16) METIS sous Apache 2.0
  depuis 2013 : **non vérifié** ; à contrôler contre `deny.toml`.
- **Sur Apple**, la taille idéale d'un paquet pour un mesh shader n'est pas publiée. La largeur
  d'un « warp » est de 32 sur Apple (Metal by Example) **source**, donc des multiples de 32 sont
  naturels : 64 sommets / 128 triangles est un point de départ à mesurer. **inférence**

#### 2.2.3 Les éliminer

Méthode actuelle, décrite par les moteurs de jeu depuis 2015 (Wihlidal, GDC 2016
« Optimizing the Graphics Pipeline with Compute » : **non vérifié**, texte non retrouvé) :

1. par instance (objet entier) : frustum, puis HZB ;
2. par paquet : frustum, HZB, cône de rejet, taille à l'écran ;
3. par triangle (option) : rejet des triangles de dos, trop petits ou hors des centres
   d'échantillons ;
4. deux passes pour l'occlusion (cf. vocabulaire). **source** (la spec du dépôt, et la pratique
   de Bevy)

Sur Apple, un object shader peut faire les étapes 1 et 2 et compacter les survivants avant le
mesh shader (exemple complet : Metal by Example, frustum + cône + somme de préfixes).
**source** (https://metalbyexample.com/mesh-shaders/)

Deux voies sur M2 Max, à **écrire derrière une même interface et mesurer** (DEC-130) :

- **Voie A, mesh shaders** : un dessin par lot de paquets, lancé par le processeur (pas
  d'indirect), élimination dans l'object shader. Pas de tampon de paquets visibles à écrire,
  mais le nombre de groupes est fixé à l'avance : on lance « tout » et l'object shader jette.
  **inférence**
- **Voie B, calcul + dessin indirect classique** : un calcul fait l'élimination, écrit les
  paquets visibles et les arguments d'un dessin indirect, puis un dessin classique ou un calcul
  rastérise. Le dessin indirect hors mesh est disponible dès Apple3. **source** Le GPU décide
  seul. **inférence** C'est le repli exigé par T-RND-2 et le chemin des appareils sans mesh
  shaders.

Témoignages sur Apple, faible niveau de preuve : un grille de 8192 groupes sur M2 Max sans souci
(Metal by Example), une limite de 1024 groupes citée par un lecteur, 5630 échoué sur visionOS :
**la limite s'interroge sur l'appareil, elle ne se suppose pas**. Des fils du forum Apple
(722047, 724525) signalent de mauvaises performances de mesh shaders sur M1 et conseillent
d'utiliser un dessin classique s'il est plus rapide. **source** Un banc de 2021 (Tellusim)
compare mesh shaders, dessin indirect multiple et rastérisation en calcul sur plusieurs GPU,
dont Apple : « la rastérisation en calcul bat les meilleurs mesh shaders » ; il ne mesure que la
profondeur, sans élimination fine. **source**, ancien.

#### 2.2.4 La géométrie virtualisée au-delà de Nanite

Le principe : on découpe un modèle en paquets de 128 triangles, on regroupe 8 à 32 paquets
voisins, on simplifie le groupe de moitié en gardant ses bords, on redécoupe en paquets, et on
recommence jusqu'à une racine : le DAG. À l'exécution, le GPU choisit pour chaque zone le paquet
dont l'erreur projetée tient sous un pixel : détail fin de près, grossier de loin, sans fissure
car les bords sont partagés. **source** (Karis, Stubbe, Wihlidal, SIGGRAPH 2021, « A Deep Dive
into Nanite Virtualized Geometry » ; résumé de meshoptimizer)

Briques publiées et licences :

| Brique | Qui | Licence | Note |
|---|---|---|---|
| la démo `clusterlod` : construit le DAG complet, un seul fichier | meshoptimizer | MIT **source** | n'inclut pas la structure de choix des paquets ni le streaming **source** |
| `meshopt_simplify` avec attributs, verrou de bord, mode « sparse » | idem | MIT **source** | |
| `meshopt_partitionClusters` : regroupe les paquets voisins | idem | MIT **source** | |
| Bevy « virtual geometry » (meshlets) | Bevy, jms55 | MIT/Apache 2.0 : **non vérifié** | Rust, wgpu ; atomiques 64 bits sur textures ; Vulkan et Metal ; pas de MSAA ; rastérisation logicielle des paquets de moins de 64 px de côté ; élimination par BVH en travail **source** |

Faits chiffrés (**source**, matériel nommé) :

- zeux.io (septembre 2025) : une scène de 1,64 milliard de triangles (18,9 milliards avec
  instances, 36 Go de glTF) se construit en 2 min 35 s à 3 min 20 s sur 16 cœurs (Ryzen
  7950X), pour 45 à 60 Go de mémoire de pointe ; rendu en 16 ms (rastérisation) ou 26 ms
  (rayons) sur une RTX 3050 avec un réservoir de 2 Go de géométrie.
  (https://zeux.io/2025/09/30/billions-of-triangles-in-minutes/) Lecture : *construire* n'est
  plus le problème ; la *mémoire de pointe* l'est (point NAN-F11 de la spec). **inférence**
- Bevy : rastérisation logicielle sous 64 pixels de côté ; la pose en textures atomiques a
  gagné environ 0,42 ms sur une scène simple ; la remise à zéro de l'image a coûté 0,68 ms avec
  la commande générique contre 0,01 ms avec un calcul maison ; l'élimination par BVH est « le
  plus gros goulot ». Lecture : **un détail de mise en œuvre pèse plus qu'une idée neuve**.
  **inférence** Bevy n'explique ni sa mémoire ni son modèle d'erreur : **source** (absence).

**Modèle d'erreur** (le point qui a coûté quatre versions au moteur web, **source** dépôt) :
l'erreur est **cumulée** vers la racine (celle d'un parent n'est jamais inférieure à celle de ses
enfants, sinon trous ou doublons) ; on la projette avec la distance minimale à la sphère
englobante du groupe, et on garde un paquet si son erreur projetée est sous le seuil et celle de
son parent au-dessus. **source** (principe publié ; Karis et al.) La spec d'Unreal stocke les
erreurs sur 16 bits (NAN-F10) ; nous stockerons en 32 bits ou en « log » (**inférence**). Pour
les formes ensuite déformées (vent, squelette), **borner la longueur des arêtes** (CL-6).
**source**

**Rastérisation des petits triangles** : un paquet dont les triangles font quelques pixels est
rastérisé en calcul, un thread par triangle, qui écrit `profondeur | identifiant` sur 64 bits
avec un maximum atomique ; les gros triangles passent par le circuit du GPU. Seuil d'environ 32
pixels et gain « environ ×3 » sur les triangles d'un pixel : résumé d'un wiki secondaire, non
retrouvé dans les diapositives : **non vérifié**. Bevy : 64 px de côté. Plan B sans 64 bits :
deux écritures 32 bits (profondeur puis identifiant), plus cher, indépendant des atomiques 64
bits. **inférence**

**Streaming des pages** : les paquets sont rangés en pages (32 Ko chez Unreal, spec). Le GPU
écrit la liste des pages dont il a besoin, le processeur les charge, l'image reste complète car
on dessine au pire un paquet plus grossier. **source** (spec) Défauts à battre : pages racines
jamais évincées avec arrêt fatal (NAN-F1), décision en retard de plusieurs images (F2),
installation en série limitée à 128 pages par image (F3). Les textures éparses d'Apple servent
aux textures ; le placement de tampons épars existe en Apple8 (Metal 4). **source** Lire par un
système de stockage asynchrone, priorité par erreur, budget borné, ne dépend pas de Metal.
**inférence**

**Ce que font les autres** :

- **NVIDIA RTX Mega Geometry** : des paquets (jusqu'à 256 triangles) deviennent des structures
  d'accélération pour les rayons (CLAS), avec des « templates » réutilisables, un arbre global
  partitionné, une standardisation dans DirectX (préversion annoncée en octobre 2026), et deux
  circuits dédiés aux clusters sur Blackwell. **source** (blogs NVIDIA et DirectX) Sans objet
  pour le M2 Max, mais **le même découpage en paquets sert aux rayons** : garder des paquets de
  128 triangles laisse la porte ouverte. **inférence**
- **Displaced micro-meshes (NVIDIA Ada)** : état du programme non confirmé. **non vérifié**
- **Tessellation de Nanite** (5.3 expérimentale, 5.4 utilisable) : on subdivise des paquets à la
  volée et on déplace par la matière ; bogue de direction de déplacement sur terrain avec échelle
  Z (UE-367789, encore là en 5.8). **source** forum Epic, faible niveau de preuve ; détails
  **non vérifié**.
- **CuRast** (arXiv 2604.21749) rastérise des milliards de triangles en logiciel avec CUDA :
  titre seulement lu, sans objet pour Metal. **source**/**non vérifié**

#### 2.2.5 Où cette famille est faible, et la correction

Source : documents d'Epic cités par des moteurs de recherche ; le billet « Bringing Nanite to
Fortnite » n'a pas pu être ouvert (403), faits de seconde main. **source** de seconde main.

| Faiblesse | Fait | Correctif connu | Pour nous |
|---|---|---|---|
| **Feuillage découpé** (une feuille est un rectangle dont on perce l'alpha) | un pixel masqué coûte presque comme un pixel dessiné ; le vide de la texture ajoute du recouvrement **source** | vraie géométrie de feuille ; ou « voxels » (128 briques de 4×4×4 par paquet, normales par voxel, rastérisés à part ; 5.7 expérimental) **source** | géométrie réelle de près ; à distance, une « enveloppe » qui conserve la **couverture** (part de ciel cachée) |
| **Disparition des cimes** | la canopée s'éclaircit avec la distance, l'arbre devient nu **source** | voxels ; couverture conservée | mesurer la couverture à chaque niveau (test T3D-4) **inférence** |
| **Géométrie fine** (murs, vitres, câbles) | la simplification fait disparaître des morceaux disjoints **source** ; le moteur web l'a vécu | pénaliser la disparition d'un morceau mince, verrouiller par morceau, préserver l'aire ; pas de mode « prune » sur ces cas | règle d'erreur qui compte l'aire visible perdue ; banc de murs fins **inférence** |
| **Objets animés** | squelette « bêta » en 5.7 ; plantes à squelette instancié qui font chuter le thread de jeu dans des rapports d'utilisateurs ; vent sur voxels signalé cassé **source** forums | déformation après élimination, bornes élargies ; ou LOD classique | § 2.2.9 |
| **Vent par décalage de sommets** | bornes d'élimination élargies, élimination moins efficace **source** (doc Epic : le vent par os permet des bornes optimales) | vent par os | réglage de vent par os dès le design de P6c |
| **Recouvrement** | pour la même surface, plus de triangles dessinés **source** (doc Epic) | ordre des triangles, HZB fine, paquets plus petits aux endroits critiques | § 2.2.8 |
| **Mémoire** | pages racines jamais évincées ; mémoire minimale croissante **source** (spec) | éviction des pages racines avec repli grossier toujours en mémoire ; signal en cas de manque | NAN-F1, EX-9 |
| **Rien n'est évité quand rien ne change** | toute la traversée est refaite **source** (spec) | cache de visibilité, mise à jour partielle | D16 |
| **Tout ou rien par objet** | un matériau non géré renvoie tout l'objet au repli **source** (spec) | repli par partie | NAN-F7 |
| **Permutations de pipelines** | chaque combinaison est un shader **source** (spec) | peu de variantes, tables de matériaux | NAN-F5 |

Les performances sont partagées : Epic dit que du feuillage en vraie géométrie est plus rapide
en Nanite que des cartes à alpha ; un utilisateur dit le contraire pour alpha + vent par
sommets ; une étude d'Arm (de Mori à Nanite) cite vent par sommets et masque comme causes
principales de la baisse. **source** Le gain dépend du contenu : un banc de scène de
comparaison par type de contenu (C-10). **inférence**

#### 2.2.6 Niveaux de détail classiques

Pourquoi les garder : personnages animés, objets translucides, feuillage lointain, petits
accessoires instanciés par milliers, tout appareil sans 64 bits. **inférence** (DEC-138 le
demande aussi.)

- **Simplification quadrique** (Garland et Heckbert, 1997, et 1998 pour les attributs) : à
  chaque arête on mesure l'erreur de la fusion, on fusionne la moins chère d'abord. **non
  vérifié** ici (aucune page trouvée ne cite l'article) ; à lire avant le design.
- **`meshopt_simplify`** (MIT) : erreur relative à l'étendue de la forme (1e-2 vaut environ 1 %)
  ou absolue ; poids d'attributs (normales environ 1, UV 10 à 100) ; `LockBorder` ; `Sparse`
  (simplifier un sous-ensemble) ; `Permissive` (passer les coutures d'attributs) ; `Prune`
  (retirer les îlots). **source** (README) Disponible dans un crate Rust (`meshopt`, binding) :
  **non vérifié**, à vérifier en P4.
- **Coutures** : endroit où UV ou normales diffèrent (plusieurs sommets à la même position). Les
  simplificateurs ordinaires cassent ces bords. Remèdes : verrouiller les sommets de couture (zéro
  fissure, qualité plus faible) ou mode permissif avec poids d'attributs (meilleur, risque de
  textures déformées). **source** (README) Pour les LOD d'un objet, pas de fissure entre
  niveaux ; il y en a **entre morceaux** d'un terrain ou d'un bâtiment modulaire : verrouiller
  les bords communs. **inférence**
- **Choisir le niveau** : par **erreur à l'écran**, pas par distance (le HLOD du moteur web
  bascule par distance ; le natif bascule par erreur projetée) **source** pour le fait,
  **inférence** pour la recommandation. **Hystérésis** (marge entre seuil de montée et de
  descente) : conseil général, **source** faible. **Fondu tramé** (on dessine les deux niveaux
  avec un motif de points sur environ 0,5 s ; bien avec lissage temporel, bruité sans ; coûte
  les deux niveaux pendant le fondu) : **source** (Cesium,
  https://cesium.com/blog/2022/10/20/smoother-lod-transitions-in-cesium-for-unreal/). **Saut
  sous-pixel** (erreur sous un pixel + lissage temporel, le saut se cache) : choix des systèmes
  virtualisés, **source** (zeux.io). **Conservation de la couverture** (ajuster alpha ou échelle
  des feuilles à chaque niveau) : technique connue des artistes techniques, **non vérifié**
  comme pratique publiée ; à prototyper.
- **Impostors octaédriques** : Epic documente 12×12 = 144 vues pour le demi-espace supérieur,
  utilisés pour les arbres de Fortnite quand Nanite est coupé (plugin Impostor Baker).
  **source** Limites : des cartes qui réagissent mal à la lumière, ombres à part. **source**
  Pour nous : arbres lointains, avec cuisson de la normale et du relief, nombre de vues réglable
  par niveau de rendu. **inférence**
- **Mon avis sur DEC-071** : un simplificateur « à nous » est demandé. Deux voies : écrire le
  nôtre (quadrique avec attributs) ou appuyer le nôtre sur meshoptimizer pour le bas niveau et
  ajouter nos règles d'erreur (aire, couverture, murs fins). La seconde est plus courte et
  permise par la licence MIT. **inférence** La question du lien avec du code C est posée en fin
  de document.

#### 2.2.7 HLOD

Le moteur web a quatre constructeurs de HLOD par cellule (`merge`, `approximate`, `simplify`,
`instanced`) ; sa difficulté notable : « des niveaux fusionnés qui redessinaient plusieurs
millions de triangles ». **source** (dépôt, P6 et étude) Lecture : la **fusion** fait gagner des
appels de dessin mais pas des triangles ; seule la **simplification** en fait gagner.
**inférence**

Recommandation pour le natif (**inférence**) : HLOD par cellule, à clé de contenu
(reconstruction partielle, comme le moteur web) ; constructeur par défaut par **simplification**
de volume, la fusion en option pour « beaucoup de petites pièces » ; bascule par erreur
projetée, atomique, avec quelques images d'échauffement (valeur du moteur web : 5) ; les cellules
lointaines passent par le **même DAG de clusters**, bords communs verrouillés ; matériaux cuits
dans un atlas à plafond (valeurs du moteur web : 1 024 px, 2 Gio max, **à ne pas fixer en dur**)
et matériau translucide cuit « vu à travers » ; **mesurer le nombre de triangles par niveau**,
pas seulement les appels de dessin.

#### 2.2.8 Optimisation des triangles au cook

Les gains les moins chers, à faire au cook (P4), dans cet ordre :

1. **Indexer** (réunir les sommets identiques) : sans cela la simplification est mauvaise
   (exemple de zeux : 90 millions de sommets pour 30 millions de triangles). **source**
2. **Cache de sommets** : `optimizeVertexCache` (adaptatif, valable pour tous les GPU) ; la
   variante FIFO se calcule 2 fois plus vite, résultat un peu moins bon. **source**
3. **Recouvrement** : `optimizeOverdraw`, seuil 1,05 (on accepte 5 % de cache en moins). **source**
   pour la fonction ; l'effet sur un GPU à tuiles Apple est **non vérifié** (**inférence** : il
   peut moins en profiter).
4. **Ordre de lecture des sommets** par première utilisation. **source**
5. **Quantifier** : positions sur 16 bits relatives à la boîte de l'objet (ou 10-11-11), normales
   octaédriques sur 8 bits par axe, UV sur 16 bits. Valeurs du moteur web (cellules de 2^-p cm,
   p = 7 par défaut moins une moyenne, normales 8 bits) : **source** ; leur pertinence en natif :
   **non vérifié**.
6. **Compresser** (README de meshoptimizer, **source**) : codec de sommets, sans perte sur des
   données quantifiées, 2 à 4 fois plus petit, décodage 3 à 6 Go/s sur processeur de bureau ;
   codec d'index, 1 à 1,2 octet par triangle (contre 6 pour trois index 16 bits), 3 à 6 Go/s ;
   codec de meshlets, 5 à 7 bits par triangle pour la topologie, 9 à 12 bits au total avec les
   références de sommets, 7 à 10 Go/s. Sur M2 Max : **non vérifié**. Draco : compresse mieux,
   décode lentement, fait pour le web, pas pour le streaming de pages (**non vérifié**).
   Décodage sur GPU : aucune source (**non vérifié**) ; avec la mémoire unifiée d'Apple, un
   décodage sur processeur, en tâche de fond, juste après la lecture d'une page, est plausible.
   **inférence**
7. **Ordre de grandeur** (calcul, **inférence**) : un million de triangles non compressés coûte
   environ 6 Mo d'index (16 bits) plus 16 à 32 Mo de sommets ; avec les codecs, de l'ordre de
   1,2 Mo d'index plus 5 à 12 Mo de sommets. À mesurer avec nos formats.

#### 2.2.9 Personnages animés

Les personnages sont ce que la virtualisation traite le moins bien : le squelette est « bêta »
chez Unreal en 5.7. **source** (documents d'Epic cités par la recherche) Méthode classique : 3 à
5 LOD par personnage, même squelette (moins d'os aux niveaux lointains), LOD de morphs
(désactiver les cibles de forme trop fines), simplification qui protège les zones de déformation
(coudes, épaules, visage) en les pondérant fortement dans l'erreur quadrique. **non vérifié**
comme pratique publiée (pratique courante). Le choix se fait par erreur à l'écran, avec fondu
tramé ou saut caché par le lissage temporel. **inférence** L'animation sur GPU (T-RND-12) déforme
les sommets une fois par image dans un tampon qui sert à tout (ombres, passe principale) ; la
mémoire unifiée d'Apple s'y prête. **inférence**

Frontière à écrire dans `geometrie-virtualisee.md` : « virtualisé seulement si la forme déformée
est calculée **avant** l'élimination et que les bornes en tiennent compte ». **Tant que ce n'est
pas mesuré, les personnages restent en classique (P6b).** **inférence**

#### 2.2.10 Visibility buffer et binning

- **Burns et Hunt, « The Visibility Buffer: A Cache-Friendly Approach to Deferred Shading »,
  JCGT 2013** : n'écrire que la visibilité (petit), appliquer les matériaux ensuite, ce qui
  réduit l'ensemble de travail quand la bande passante est limitée ; les triangles doivent être
  classés par matériau. **source** (https://jcgt.org/published/0002/02/04/paper.pdf)
- **The Forge (2024)** : prototype « Visibility Buffer 2.0 » où deux calculs filtrent les
  triangles et remplissent profondeur et visibilité sans appel de dessin. **source**
- **Binning** : un calcul compte les pixels par matériau, remplit une liste par matériau, un
  lancement indirect par matériau applique l'ombrage : peu de divergence, le coût du matériau se
  paie une fois par pixel. **inférence**
- **Format** : 32 bits (instance + triangle) plus profondeur à part, ou **64 bits en une seule
  écriture atomique**. Le 64 bits est celui de la rastérisation logicielle. Pour Metal (question
  Q-5 de la spec) : une texture `RG32Uint` vue comme `ulong`, ce que la note 7 d'Apple autorise
  « seulement sur un GPU qui prend en charge les atomiques 64 bits ». **source** (note 7)
- **Dérivées** : le visibility buffer perd les dérivées pour le filtrage de textures, à recalculer
  depuis les sommets. **non vérifié** (pas de source retrouvée). **MSAA** : Bevy dit qu'il n'est
  pas compatible. **source** On prévoit le lissage temporel (T-RND-5).

#### 2.2.11 Végétation (lien avec P6c)

- **Arbre proche** : vrai feuillage en triangles, assemblé de feuilles et branches **instanciées**
  (la forme de la feuille existe une fois en mémoire), ligne de « Nanite Assemblies » (5.7,
  expérimental). **source** L'économie de mémoire vient de la réutilisation de pièces, pas de la
  simplification.
- **Arbre moyen** : voxels ou enveloppes qui conservent la couverture. **source** (voxels Epic)
- **Arbre lointain** : impostor octaédrique avec ombre séparée ; seuil à vérifier. **inférence**
- **Herbe** : instances massives, LOD par densité (on retire des brins et on grossit ceux qui
  restent), élimination par cellule, vent dans un tampon. **non vérifié** pour les valeurs.
- **Vent** : par os ou par champ de vent par cellule, jamais par décalage de sommet quand l'objet
  est virtualisé. **source** (doc Epic sur le vent par os)
- P6c dépend des deux familles (virtualisée et classique). **inférence**

#### 2.2.12 Les faiblesses d'Unreal à battre (spec, § 11)

NAN-F1 pages racines non évictables avec arrêt fatal ; F2 décision de streaming en retard ; F3
mises à jour de streaming en série avec allocations ; F4 aucun travail évité quand rien ne
change ; F5 explosion des permutations de pipelines ; F6 tampons de travail de taille fixe et
débordement silencieux ; F7 repli tout-ou-rien par objet ; F8 qualité qui dépend de la charge
du pool sans signal ; F9 variantes par plateforme ; F10 erreur de LOD en demi-précision ; F11
pointe de mémoire à la construction. **source** Ajouts de cette étude : feuillage découpé et
vent par décalage ; squelette en bêta ; coût des masques.

#### 2.2.13 Comment la géométrie monte sur une machine plus puissante (DEC-141)

- **M3 et après (Apple9)** : dessin de mesh lancé par le GPU (arguments indirects) et toutes les
  atomiques 64 bits : la voie A (mesh shaders) devient entièrement décidée par le GPU. L'interface
  à deux voies de P3 écrit déjà ses arguments de dessin dans un tampon pour que cette voie soit
  ajoutable sans réécriture. **inférence**
- **NVIDIA, AMD, Vulkan et D3D12** : les paquets de 128 triangles se transforment en structures
  d'accélération de paquets (Mega Geometry) ; « conçu sans être mesuré ». **inférence**
- **Plus de mémoire et de cœurs** : réservoir de pages plus grand, plus de pages installées par
  image, cook plus rapide (la construction se parallélise ; la mémoire de pointe est bornée, F11),
  tailles de pool, seuils de rastérisation logicielle et pas de plafond de triangles : tout est un
  réglage dont le défaut se lit sur la machine. **inférence**
- **Plusieurs GPU** : non étudié. **non vérifié**
- **Plus de pixels** : l'erreur à l'écran est en pixels, donc le détail monte avec la
  définition sans réglage supplémentaire. **inférence**

### 2.3 Le ciel, l'atmosphère et la météo

#### 2.3.1 En deux minutes

Un ciel réaliste, ce sont cinq travaux qui ne coûtent pas du tout la même chose :

1. **L'air** (atmosphère) : il bleuit le ciel, rougit le soleil couchant, voile les montagnes.
   Le moins cher, car calculable une fois dans de petites tables.
2. **Les nuages** : le plus cher, car chaque pixel demande de « marcher » dans un volume ; on le
   rend supportable en calculant peu de pixels par image et en réutilisant les images passées.
3. **Le brouillard** : de hauteur, presque gratuit ; « volumétrique » (qui reçoit les rayons de
   lumière et les ombres), il coûte une grille 3D par image.
4. **Le ciel de nuit** : soleil, lune et étoiles placés d'après la date, l'heure et le lieu ; il
   faut des données dont la licence compte.
5. **La météo** : pluie, neige, surfaces mouillées, foudre, vent ; surtout des effets sur les
   matières et les particules, reliés à une seule « météo ».

Deux constats sur le moteur web **source** (`trillion3d-niveaux-de-rendu.md` §2.7,
`trillion3d-lumiere-et-reflets.md`) : il a déjà une atmosphère par tables (transmittance 256×64,
diffusion multiple, perspective aérienne par tranches), des nuages tracés par rayons dans un
volume de bruit, un brouillard de hauteur, un volume de brouillard (8 pixels × 128 tranches,
historique 0,9), des rayons de lumière en demi-résolution et une capture du ciel en cube (2
faces par image, neuf harmoniques) ; et **aucun niveau de rendu n'écrit de réglage de nuage** :
les nuages ont un seul réglage quel que soit l'appareil. C'est le premier trou à combler.

#### 2.3.2 L'atmosphère physique

Quand la lumière du soleil traverse l'air, les petites molécules (diffusion de Rayleigh) renvoient
surtout le bleu ; les poussières et gouttelettes (diffusion de Mie) renvoient la lumière vers
l'avant (halo blanc autour du soleil, brume) ; l'**ozone**, couche d'air haute, absorbe un peu de
rouge-orangé et donne le bleu profond du crépuscule. Sans ozone, le coucher de soleil vire au
vert-jaune sale. **source** (Hillaire 2020, liste des ingrédients « Ozone absorption ») ;
**inférence** pour la raison physique, non relue dans une source précise.

Trois familles :

| Famille | Idée | Points forts | Points faibles |
|---|---|---|---|
| **Formules ajustées** (Preetham, Hosek-Wilkie 2012) | une formule donne la couleur du ciel selon le soleil et la turbidité (trouble) | presque gratuit ; Hosek-Wilkie est spectral et tient compte de l'albédo du sol | pas de vue depuis l'espace, pas de perspective aérienne, soleil sous l'horizon limité (**source** résumé ; limites **inférence**) |
| **Tables précalculées** (Bruneton 2008/2017) | toute la diffusion, rebonds multiples compris, dans de grandes tables 3D/4D lues ensuite | très fidèle, référence de la littérature | précalcul lourd quand l'atmosphère change ; tables 4D grosses ; pas d'ombre douce des nuages ; artefacts d'horizon **source** (diapositives de Hillaire 2020, « Limitations ») |
| **Petites tables rafraîchies à la demande** (Hillaire 2020) | quatre petites tables recalculées quand l'air ou le soleil change ; l'image n'en fait que des lectures | s'adapte en direct ; coût indépendant de la résolution ; sert aussi à la perspective aérienne | la diffusion multiple est une approximation |

**Bruneton (précalculé)** : implémentation de référence publique de 2017, avec couche d'ozone,
rendu spectral ou approché en luminance, documentation
(https://ebruneton.github.io/precomputed_atmospheric_scattering/). **source** La licence n'est
pas écrite sur la page lue ; probablement de type BSD à trois clauses : **non vérifié**. On en
retient (a) les rebonds multiples précalculés et (b) le rendu **spectral** (quelques longueurs
d'onde au lieu de trois couleurs, converties à la fin) ; la page note que la version approchée
donne « presque les mêmes résultats ». **source**

**Hillaire 2020** : « A Scalable and Production Ready Sky and Atmosphere Rendering Technique »,
Eurographics Symposium on Rendering / Computer Graphics Forum 39(4), 2020 (diapositives :
https://blog.selfshadow.com/publications/s2020-shading-course/hillaire/s2020_pbs_hillaire_slides.pdf).
**source** Le texte complet n'a pas pu être lu (accès refusé) ; tout vient des diapositives.
Quatre tables :

- **transmittance** (la lumière qui traverse l'air jusqu'à un point) : 256×64 dans les
  implémentations connues (résumé tiers et valeur du moteur web) **source** ;
- **diffusion multiple** (les rebonds multiples approchés d'un coup) : 32×32 (résumé tiers)
  **source** ;
- **vue du ciel** (couleur selon la direction, basse résolution) : 96×50 (résumé tiers) **source** ;
- **perspective aérienne** (grille 3D devant la caméra, voile bleuté selon la distance) :
  32×32×16 (résumé tiers) **source**.

Coûts annoncés (GTX 1080, chiffres ambigus dans mon extraction du PDF) : construire les tables
environ 1,03 ms, rendre le ciel en 720p environ 0,14 ms, total annoncé environ 0,31 ms ; ces
trois chiffres ne se recoupent pas : **non vérifié**. À retenir seulement : de l'ordre de la
milliseconde au pire, une fraction de milliseconde en régime stable. Un résumé tiers cite
environ 0,5 ms pour la transmittance et 1 ms pour l'ensemble sur un iPhone 6s (**non vérifié**) ;
une réimplémentation tierce mesure 0,036 ms pour la table de vue du ciel sur une GTX 1060
(https://www.github.com/AirGuanZ/AtmosphereRenderer, **source**, mesure de l'auteur).

Limites écrites par l'auteur : la diffusion multiple approchée marche pour une diffusion
« isotrope » mais s'écarte si elle devient directionnelle ; pour des coefficients très forts et
colorés, la teinte dérive de la référence ; les ombres douces des nuages sur l'air ne sont pas
directement prises en charge. **source** (diapositives) Proposition de l'auteur : une **carte
d'ombre de Beer** (on stocke la courbe de transmission d'un milieu homogène plutôt qu'une
profondeur), qui évite l'assombrissement à tort avec la distance au plan de nuages et sert à
l'auto-ombrage des nuages. **source**

**Rendu spectral et ordre de diffusion** : 8 à 16 longueurs d'onde au lieu de 3 ; couchers de
soleil et ozone plus justes, comparaison plus fidèle à une référence (C-11) ; coût multiplié par
le nombre de longueurs d'onde mais sur de petites tables qui ne changent que si le soleil
bouge. **inférence** Une diffusion simulée explicitement sur les ordres 2 à 4, le reste par
l'approximation, pour un niveau « référence » : **inférence**, aucune source lue ne donne le gain
visible.

**Soleil, lune, étoiles** :

- Positions d'après date, heure, lieu : formules de Jean Meeus, *Astronomical Algorithms* ; des
  bibliothèques Rust existent (`astro`, MIT, certaines versions retirées ; `meealgi`, Apache-2.0
  ou MIT, 2017, édition Rust ancienne). **source** (docs.rs, lib.rs) Les licences du livre ne sont
  pas celles du code : **non vérifié**. L'algorithme du soleil et de la lune tient en quelques
  centaines de lignes : le moteur peut l'écrire lui-même (nos noms, sans dépendance), le tester
  contre des valeurs d'almanach, précision de quelques secondes d'arc, bien au-delà du besoin
  visuel. **inférence**
- Phases de la lune par l'angle d'élongation ; éclairement nocturne jusqu'à environ un
  demi-millième de celui du soleil en pleine lune (ordre de grandeur de photométrie, **inférence**) ;
  éclipses, lumière cendrée, lumière zodiacale en options de luxe.
- Étoiles à trois niveaux (**inférence**) : (1) une image du ciel étoilé en carte sphérique,
  simple mais figée ; (2) un **catalogue d'étoiles** (position, magnitude, couleur), points
  lumineux qui scintillent et tournent avec l'heure sidérale ; le catalogue Hipparcos compte
  environ 118 000 étoiles ; ses conditions de réutilisation et celles du catalogue Yale :
  **non vérifié** ; (3) la **Voie lactée** en image : la carte du ciel de Gaia (ESA) est sous
  licence **CC BY-SA 3.0 IGO** (attribution et partage dans les mêmes conditions).
  **source** (https://www.cosmos.esa.int/en/web/gaia/milky-way) C'est un frein pour une image
  livrée comme ressource : voir « Questions pour le mainteneur ». Stellarium est sous GPL
  (de mémoire, **non vérifié**) : on ne reprend rien de lui.
- Adaptation de l'œil : la nuit la vision « scotopique » est plus bleutée et moins colorée ; une
  option de « vision de nuit » dans l'exposition donne un réalisme que peu de moteurs offrent.
  **inférence**
- Crépuscule : civil (0 à −6°), nautique (−6 à −12°), astronomique (−12 à −18°) (définitions
  astronomiques courantes, **inférence**) ; avec l'ozone, la table de vue du ciel donne l'heure
  bleue sans rien ajouter ; l'ombre de la Terre sur le ciel sort de la même physique si le calcul
  inclut la sphère terrestre. **inférence**

#### 2.3.3 Les nuages volumétriques

Un nuage est un **volume** : chaque point a une densité. Pour dessiner un pixel, on envoie un
rayon qui avance par pas (« ray marching »), on lit la densité à chaque pas, et on calcule la
lumière qui y arrive par d'autres petits rayons vers le soleil. Un résultat de qualité demande de
l'ordre de 128 pas par rayon avec 6 pas de lumière chacun (technique de base ; l'article de 2016
propose d'en retirer 15/16). **source** (https://arxiv.org/pdf/1609.05344.pdf, résumé de
recherche) À 4K, impossible sans astuces.

| Système | Idée | Coût annoncé | Source |
|---|---|---|---|
| **Horizon Zero Dawn / Nubis (2015, 2017)**, Guerrilla | cartes de météo 2D (couverture, type, précipitation) + bruit Perlin-Worley 3D ; marche par rayons ; un pixel sur 16 mis à jour (blocs 4×4) : 16 images de latence, image pleine | moins de 2 ms sur PS4 (résumé de recherche) | guerrilla-games.com (« Nubis », « horizon-zero-dawn ») ; 1/16 : diapositives de Hillaire **source** ; 2 ms : **non vérifié** |
| **Nubis Evolved (2022)** | nuages de ciel, d'environnement et d'effets ; cycle jour/nuit ; atténuation des artefacts temporels sur nuages rapides ; lumière interne | environ 2 ms pour les « définitions de nuages de ciel » | diapositives SIGGRAPH 2022 **source** ; détail temporel **non vérifié** |
| **Nubis³ (2023)** | du 2,5D à des **voxels** : champ de distance compressé pour accélérer la marche, modélisation par simulation de fluide, montée en résolution sans goulot de mémoire, approximations pour bords sombres et lueur intérieure | non publié sur la page lue | https://www.guerrilla-games.com/read/nubis-cubed **source** ; coûts **non vérifié** |
| **Frostbite (Hillaire 2016)** | nuages et brouillard dans un cadre physique unifié ; intégration analytique pour que la luminosité ne dépende pas du pas | non lu | diapositives **source** ; coûts **non vérifié** |
| **Red Dead Redemption 2 (Bauer 2019)** | un seul tracé pour nuages proches et brouillard ; atmosphère composée à part ; quart de résolution + lissage temporel : résultat immédiat mais plus flou | non publié | via les diapositives de Hillaire 2020 **source** ; présentation de Bauer non lue |
| **Flight Simulator 2024** | aucune source officielle ; les forums décrivent des voxels et une reconstruction temporelle | | **non vérifié** |
| **Nuages matériaux d'Unreal (Hillaire 2020)** | une couche décrite par un graphe de matière ; diffusion multiple physique ; ombre de Beer | non lu | diapositives **source** (comparaison seulement) |
| **« Clouds in the Cloud », HPG 2023** | cache densité et lumière sur des sphères aux hauteurs des couches | non lu | résumé https://diglib.eg.org/handle/10.2312/hpg20231138 **source** ; contenu **non vérifié** |

Techniques à retenir :

1. **Cartes de météo** : une image 2D en coordonnées monde (couverture, type, précipitation) qui
   décide quels nuages existent où ; faite de bruits qui défilent, en partie peinte à la main
   (message de l'auteur de Nubis, résumé de recherche **source**). C'est la prise d'art-direction.
2. **Réutilisation dans le temps** : une fraction des pixels par image (1/16 chez Guerrilla, un
   quart de résolution chez Rockstar) et un historique. Danger : traînées sur nuages rapides ou
   caméra qui tourne, ce que « Nubis Evolved » dit traiter (**source** titre et résumé ; méthode
   précise non lue). **inférence** : mieux vaut une résolution réduite plus un historique filtré
   avec rejet quand la vitesse apparente dépasse un seuil, qu'un motif fixe de 16 images.
3. **Lumière multiple dans le nuage** : les « octaves » de Wrenninge (Oz, SIGGRAPH 2013) : plusieurs
   versions de l'éclairage où l'on divise épaisseur optique, diffusion et directionnalité à chaque
   octave, puis on les additionne ; pensées hors temps réel et reprises en temps réel (une thèse
   de l'université de Washington annonce 2 à 3 ms : résumé, **non vérifié**).
   (https://history.siggraph.org/learning/art-directable-multiple-volumetric-scattering-by-wrenninge,
   **source**) Les « bords sombres et lueur intérieure » de Nubis³ visent le même but. **source**
4. **Ombres de nuages au sol** : la carte de Beer lue par le soleil, l'air et le brouillard. Le
   moteur web a déjà une « ombre des nuages » dans la passe du soleil. **source**
5. **Éclairage du ciel par les nuages** : un ciel couvert est la plus grosse source de lumière
   diffuse : la capture du ciel pour la lumière doit contenir les nuages, sinon un ciel gris éclaire
   comme un ciel bleu. **inférence**
6. **Plusieurs couches** : cirrus, cumulus, stratus ; une couche = une altitude, un profil de
   densité, une carte ; jusqu'à trois couches en option, coût proportionnel. **inférence**

Coût sur la machine de référence : les 2 ms de Guerrilla sont sur PS4 (2013). Le M2 Max est plus
puissant mais sans unité de rayons ni bande passante d'un PC haut de gamme ; 1 à 2 ms pour un
réglage « élevé » sans effort est une attente, avec un surcoût à 4K : **inférence**, à fixer par
un banc.

#### 2.3.4 Brouillard et rayons de lumière

- **Brouillard de hauteur** : densité qui diminue avec l'altitude, exp(−k·(h − h0)), calculée en
  forme fermée dans le shader d'objet ; le moteur web le fait avec une couleur tirée du ciel et un
  lobe solaire. **source** Défaut classique : atmosphère et brouillard superposés sans accord
  comptent deux fois le voile lointain ; le design dit lequel gouverne quelle plage de distance.
  **inférence**
- **Froxels** : cases d'une grille 3D collée à la caméra. Wronski (SIGGRAPH 2014, Ubisoft) a posé la
  méthode (grille remplie par calcul : lumière diffusée, lumières locales, ombres) ; Hillaire
  (Frostbite, 2015) l'a refaite de façon physique avec nuages et atmosphère ; The Last of Us Part II
  l'a utilisée en production. **source** (frostbite.com 2015 ; SIGGRAPH History) Chiffres en
  millisecondes : non trouvés, **non vérifié**. Moteur web : 8 px × 128 tranches, historique 0,9,
  16 échantillons au plus haut niveau. **source**
- Points à traiter (**inférence**, sauf mention) : réutilisation temporelle avec rejet quand la
  lumière bouge ; le brouillard lit les ombres des lumières (les cartes d'ombre de P3c doivent être
  lisibles depuis la grille) ; un **cadre unique avec les nuages** (approche de Bauer) évite un
  raccord visible (**source**, diapositives de Hillaire) ; au-delà de la grille (par exemple 200
  m), la perspective aérienne prend le relais, raccord difficile ; volumes locaux (brume de rivière,
  fumée) ; rayons de lumière gratuits dans un brouillard volumétrique avec ombre, flou radial écran
  seulement en repli de bas niveau (demi-résolution, 3 passes dans le moteur web **source** ; faux
  dès que le soleil sort de l'écran).
- **Brume, poussière, humidité** : un paramètre de turbidité module les coefficients de Mie ;
  peu coûteux (il ne coûte que quand il bouge). **inférence**

#### 2.3.5 La météo

**Un seul état qui pilote tout** (**inférence**, appuyée par la carte de météo de Guerrilla) :
couverture, type, humidité/turbidité, vent, précipitation, température, foudre. C'est la seule
entrée du ciel, du brouillard, de la pluie, des surfaces, du son et de la lumière. Chaque réglage
est déclaré, chaque changement est une commande. Pour les transitions, **faire avancer la carte**
(les nuages se déplacent avec le vent) plutôt que mélanger deux cartes (les nuages fondraient) :
plus naturel, plus simple pour la réutilisation temporelle ; les petites tables du ciel se
recalculent pendant la transition, acceptable.

- **Pluie** : trois couches classiques (Tatarchuk, SIGGRAPH 2006,
  https://advances.realtimerendering.com/s2006/Tatarchuk-Rain.pdf : **source**, contenu exact non
  relu en entier) : traînées proches, gouttes sur l'objectif ou la fenêtre, brume lointaine, plus
  éclaboussures, ondulations dans les flaques. Le moteur web a des particules de pluie en sprites
  alignés sur la vitesse (`trillion3d-particules.md` l.30), sans éclairage ni ombre des
  particules (l.694) : un défaut sous un réverbère. **source**
- **Neige** : flocons plus lents, avec turbulence, éclairés, plus accumulation. **inférence**
- **Occlusion de la pluie** : une carte de hauteur du dessus lue par chaque goutte. **inférence**
- **Surfaces mouillées, flaques, neige** : un matériau mouillé est plus sombre et saturé, plus
  lisse, avec un Fresnel plus fort ; les flaques par un masque dans les creux ; la neige par un
  masque sur les surfaces tournées vers le ciel ; la neige sur surface mouillée forme de la glace.
  **source** (exemples de la communauté et d'Unity, blog 3dworldgen ; aucun talk de studio relu ;
  pratique standard, **inférence**). Pour le moteur : un « état de surface » (humidité, neige) dans
  une carte monde basse résolution autour de la caméra, lue par le shader de matière avec **une
  seule branche**, au lieu d'un shader de plus par matériau. **inférence**
- **Vent** : un champ (direction, force, rafale) lu par les nuages, les arbres et l'herbe, les
  particules, les vagues, le son : **une seule source**. **inférence** Le moteur web suit le vent
  dans les particules ; pour la végétation : **non vérifié**.
- **Foudre** : événement, trait lumineux dans le volume, lumière courte et intense par le chemin du
  soleil, tonnerre retardé ; coût nul hors éclair. **inférence**
- **Arc-en-ciel** : cône d'environ 42° autour du point opposé au soleil (fait d'optique connu,
  **inférence**, non sourcé ici) ; lecture de la densité de gouttelettes, petit calcul d'angle.
  **Brume de chaleur, mirages, halos, parhélies, couronnes** : effets d'image ou options de très
  haut réalisme ; aucune source lue sur le temps réel. **inférence**
- **Cycle jour/nuit** : la position du soleil et une horloge du monde réglable (vitesse, date,
  lieu, latitude, saison) ; les tables ne se recalculent que si le soleil a bougé de plus qu'un
  seuil réglable. **inférence**

#### 2.3.6 Le ciel et la lumière globale

Le ciel est la plus grosse source de lumière indirecte d'une scène extérieure : (1) la **lumière
du ciel** (cube capturé réduit à neuf harmoniques, neuf nombres qui décrivent grossièrement la
lumière venant de chaque direction) ; le moteur web capture 2 faces par image, ce qui bloque la
boucle d'images (difficulté D-38) ; le natif capture sur une file de travail asynchrone, sans
bloquer, et seulement quand le ciel a changé de plus qu'un seuil (le moteur web : plus de 4× sur la
couleur du soleil ou du ciel pour une mise à jour complète) **source** pour les faits du moteur
web, **inférence** pour la marche à suivre ; (2) l'**occlusion du ciel** (part du ciel visible
depuis un point : le moteur web la fait par SDF, 9 cônes, quand le ciel est dynamique **source**) ;
en natif, les sondes de P3c plus de l'occlusion à l'écran ; **un ciel changeant ne doit pas
obliger à tout recalculer** (ne repasser que la couleur d'entrée des sondes) ; (3) **les nuages
comme couvercle** : un ciel couvert réduit le soleil et augmente le diffus ; les harmoniques se
calculent avec nuages. **inférence**

**Exposition** : le ciel peut être 10 000 fois plus lumineux que l'ombre. Le moteur web écrit toute
lumière préexposée et coupe à 32 256 par canal (demi-flottants) **source** ; le natif peut stocker
plus large (question Q-8 du dépôt). Le soleil dans l'image doit être limité (pour ne pas faire
exploser le flou), pas la lumière qu'il donne. **inférence**

#### 2.3.7 Ce qui se recalcule, et ce que coûte un ciel immobile (inférence)

| Élément | Ce qui le fait changer | Régime stable |
|---|---|---|
| Table de transmittance | l'atmosphère (rare) | 0 |
| Table de diffusion multiple | atmosphère + angle du soleil | 0 tant que le soleil bouge sous le seuil |
| Table de vue du ciel | angle du soleil, altitude de la caméra | 0 si stables |
| Perspective aérienne | caméra, soleil, ombre des nuages | recalcul si la caméra bouge de plus qu'un seuil, sinon lecture seule |
| Capture du ciel pour la lumière | soleil + nuages + atmosphère | file asynchrone, au-delà d'un seuil |
| Nuages | vent, carte de météo, caméra | historique réutilisable si caméra et soleil fixes |
| Brouillard volumétrique | lumières, ombres, densité, caméra | grille à chaque image sauf si tout est immobile |
| Étoiles, lune | heure du monde | quelques opérations par image |

Le cas « on ne touche à rien » se mesure par un banc de non-régression : la somme des passes du
ciel, quand rien ne change, doit coûter une lecture de table par pixel plus la composition. Cible à
fixer par un banc. **inférence** D16 le demande déjà (« Un soleil qui ne bouge pas ne coûte rien »,
`P3c-image-complete.md` l.66).

#### 2.3.8 Ce qu'Unreal fait mal, et ce qui a été difficile dans le moteur web

Comparaison seulement :

- la diffusion multiple suppose un air isotrope et dérive avec des coefficients forts et colorés ;
  l'ombre douce des nuages sur l'air n'est pas native **source** (limites écrites par Hillaire) ;
- la perspective aérienne est une grille de profondeur limitée (début à 100 m par défaut dans la
  documentation) : au-delà, les objets lointains manquent de voile ; réglage manuel **source**
  (forum Epic, « SkyAtmosphere in a miniature world ») ;
- nuages plus sombres en bas avec diffusion multiple approchée ; nuages non éclairés par le ciel
  dans le tracé de chemin **source** (forum Epic) ;
- artefacts rapportés par des utilisateurs (ombres de nuages, bandes sur brouillard et nuages
  lointains, nuages mal réfléchis quand le centre de planète est déplacé) : **non vérifié**, pas des
  défauts confirmés ;
- Unity rapporte que la diffusion multiple du brouillard ignore l'opacité des nuages à cause de
  l'ordre de rendu **source** (documentation HDRP) : le rangement des passes est un problème
  général.

À faire mieux (**inférence**) : un seul cadre pour nuages, brouillard et air ; une ombre de Beer dès
le premier jour ; une perspective aérienne dont la profondeur suit la caméra ; un banc qui compare
chaque niveau à un tracé de chemin de référence (C-11).

Difficultés du moteur web (**source**, `trillion3d-lumiere-et-reflets.md`,
`trillion3d-niveaux-de-rendu.md`) : capture du ciel qui tient la boucle d'images (D-38) ;
débordement des demi-flottants (D-33) ; ciel uniforme et sol blanc qui varie selon la hauteur des
sondes (D-30) ; un lieu éclairé par le ciel seul ne rebondit rien (D-32) : tout ce qui donne de la
lumière doit armer les sondes (le natif garde la règle, EX-28) ; des réglages de ciel rangés dans
un autre groupe que leur sujet et une documentation qui se contredit ; aucun réglage de nuage par
niveau ; ciel et particules qui ne s'éclairent pas entre eux.

#### 2.3.9 Les niveaux de rendu : ce qui doit être réglable

Grille de départ (DEC-138 : « chacune [option] un réglage par niveau de rendu », T-REG-2), d'après
les cinq niveaux du moteur web : `smooth` (modeste, web), `balanced`, `fine`, `max` (défaut),
`cinematic`. **Les valeurs sont des points de départ à valider par banc, aucune n'est mesurée.**
**inférence** Le niveau sans plafond (DEC-141) s'ajoute au-dessus : voir § 2.3.10.

| Réglage | smooth | balanced | fine | max | cinematic |
|---|---|---|---|---|---|
| Atmosphère : tables | 3 couleurs, petites | 3 couleurs | 3 couleurs, ozone | 8 longueurs d'onde | 16 longueurs, ordres 2 à 4 explicites |
| Perspective aérienne : tranches | 8 | 16 | 16 | 32 | 64, profondeur adaptée à la caméra |
| Étoiles | image | image | catalogue | catalogue + scintillement | catalogue + Voie lactée + adaptation à la nuit |
| Nuages : couches | 1 | 1 | 1 à 2 | 2 à 3 | 3 + cirrus fin |
| Nuages : résolution du tracé | 1/16 | 1/16 | 1/8 | 1/4 | 1/2 |
| Nuages : pas de marche / de lumière | 32 / 3 | 48 / 4 | 64 / 5 | 96 / 6 | 128+ / 8 |
| Nuages : diffusion multiple | 1 octave | 2 | 3 | 4 | 5 + ombre de Beer pleine résolution |
| Ombre des nuages au sol | non | carte statique | carte de Beer | + atmosphère | + ombre colorée proche |
| Brouillard volumétrique | off | 16 px × 64 | 8 px × 128 | 8 px × 128, ombres | 4 px × 128, 16 échantillons, ombres des lumières locales |
| Rayons de lumière | flou radial | flou radial | grille | grille | grille + nuages |
| Pluie, neige | peu | normal | éclairées | + éclaboussures | ombres, gouttes sur l'objectif |
| Surfaces mouillées, neige | masque par matériau | carte monde | carte monde | + flaques actives | + ondulations, glace |
| Foudre, arc-en-ciel | foudre simple | + arc-en-ciel | idem | + brume de chaleur | + halos |
| Seuils de recalcul | larges | moyens | moyens | fins | très fins |

Le soleil et la lune d'après date et lieu, et le brouillard de hauteur, sont partout activés.

#### 2.3.10 Comment le ciel monte sur une machine plus puissante (DEC-141)

- Un niveau **sans plafond** au-dessus de `cinematic` : plus de longueurs d'onde, tracé des nuages
  jusqu'à la résolution pleine, couches de nuages en nombre libre, froxels plus fins, tous les
  ordres de diffusion explicites ; chaque nombre est un réglage dont le défaut se lit sur la
  machine. **inférence**
- **Rayons matériels** : le ciel éclairé par rayons (nuages éclairés et ombres des nuages sur le
  terrain par vrais rayons, capture du ciel plus riche) est un chemin de P10 sur les appareils qui
  en ont. **inférence** (le rapport de ciel le range en P10.)
- **Grande échelle** : planète entière, très grandes distances (P10, P6c). **inférence**
- Un écran à haute définition ou haute cadence monte le coût des nuages et du brouillard, pas celui
  des tables : le tracé par fraction de pixels s'adapte au budget. **inférence**

### 2.4 Les tables de chemins (DEC-142)

Le mainteneur a tranché (DEC-142, 2026-11-18) : **aucune fonction n'est absente parce que le M2
Max ne la porte pas**. Chaque chemin est écrit ; il est choisi **au démarrage d'après les
capacités lues sur le matériel** (famille GPU, jeu de fonctions déclaré par le pilote), jamais
d'après un nom de machine ; il se relit et se force par commande et par réglage ; une fonction que
le matériel ne porte pas est **bloquée** (visible, avec la raison), jamais retirée ; un chemin qui
ne s'exécute pas ici est « conçu sans être mesuré » jusqu'à ce qu'une machine qui le porte le
mesure. Dans cette étude, aucun chemin M3 et plus n'est « remis à plus tard » : ceux de P10 sont
des chantiers qui écrivent des chemins complets, pas des reports. Chaque design concerné tient sa
table (capacité demandée, chemin pris, repli, état). Tables de départ, d'après les faits de
§ 2.0 (**inférence** ; l'état « mesuré » vaut pour une mesure à venir sur la machine de
référence : aucun chemin n'est mesuré aujourd'hui) :

**Géométrie**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| Mesh shaders avec dessin lancé par le GPU (Apple9) | tri par object shader, dessin de mesh indirect | voie A lancée par le processeur, puis voie B | conçu sans être mesuré |
| Mesh shaders (Apple7) | voie A, élimination par object shader | voie B (calcul + dessin indirect) | à mesurer (B1) |
| Aucun mesh shader | voie B | — | à mesurer (B1) |
| Atomiques 64 bits min/max (Apple8, macOS) | rastérisation logicielle `profondeur\|identifiant` | deux écritures 32 bits | à mesurer (B2) pour le premier ; le second conçu sans être mesuré tant qu'aucune machine ne le prend comme chemin |
| Jeu complet des atomiques 64 bits (Apple9) | idem, avec les opérations supplémentaires utiles à la visibilité | min/max seul | conçu sans être mesuré |
| Garantie de progression (Apple11) | traversée par files persistantes | traversée par niveaux | conçu sans être mesuré ; la traversée par niveaux se mesure (B5) |
| Rayons matériels ou structure de paquets (Mega Geometry) | paquets en structure d'accélération | rayons logiciels sur paquets | conçu sans être mesuré |

**Lumière**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| Unité de rayons dédiée (Apple9, NVIDIA, AMD) | rayons matériels en chemin principal, sondes en caches de radiance (P10) | rayons de l'API de Metal sur unités ordinaires, puis sondes et passes à l'écran | conçu sans être mesuré |
| Rayons dans le calcul (Apple6) | étage optionnel (miroirs, ombres dures, visibilité) | champ de distance ou sondes seules | à mesurer (B12) |
| Aucun rayon | sondes mises à jour dans le temps + passes à l'écran (P3c) | précalcul (sondes cuites) | à mesurer (B11, B13) |
| MetalFX débruitant | débruiteur Apple | débruiteur à nous | à mesurer (B14) ; non vérifié aujourd'hui |
| Débruiteur appris NVIDIA | Ray Reconstruction | débruiteur à nous | conçu sans être mesuré |
| Sortie EDR (écran compatible) | flottant 16 bits étendu | SDR avec tonalité | à mesurer (B18) |

**Ciel**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| File de calcul asynchrone | tables et capture du ciel en parallèle | même file que le graphique, étalée sur plusieurs images | à mesurer (B16) |
| Rayons matériels | ciel et nuages éclairés par rayons (P10) | tables et nuages par marche de rayons dans un volume | conçu sans être mesuré |
| Mémoire et calcul suffisants | niveau sans plafond (nombre de longueurs d'onde, couches, résolution) | `cinematic`, puis niveaux inférieurs | à mesurer (B16) pour les niveaux jusqu'à `cinematic`, le reste conçu sans être mesuré |

**Comment valider sur cette machine un chemin qui n'y tourne pas** (DEC-142 point 3,
**inférence** pour la mise en œuvre) :

1. **Compilation** : chaque shader de chaque chemin est compilé, à chaque contrôle, pour la famille
   GPU visée (Apple9 par exemple), même sans pouvoir l'exécuter ; une erreur de compilation fait
   échouer le contrôle. Pour Vulkan et D3D12, la compilation des shaders vers leurs formats
   (SPIR-V, DXIL) fait de même.
2. **Tests de sélection avec des profils de capacités simulés** : une table de profils (M2, M3, M4,
   un GPU NVIDIA avec rayons, un GPU sans mesh shader) alimente le sélecteur de chemin ; le test
   vérifie, pour chaque profil, le chemin pris, le repli, l'état « bloqué » et la raison affichée,
   sans GPU. Le sélecteur ne lit que les capacités, jamais un nom de machine.
3. **Exécution contrôlée de ce qui peut l'être** : un chemin dont le résultat se vérifie sans la
   fonction (par exemple, le même rendu avec le chemin de repli forcé par commande) est comparé
   pixel à pixel au chemin principal sur cette machine ; ce qui ne se compare pas reste « conçu sans
   être mesuré ».
4. **Le rapport** liste, pour chaque système, les chemins mesurés et ceux conçus sans être mesurés.

---

