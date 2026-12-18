# etude-rendu — 2.2 La géométrie … 2.4 Les tables de chemins (DEC-142) (partie 1/2)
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
son parent au-dessus. **source** (principe publié ; Karis et al.) La spec de l'app de référence stocke les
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

**Streaming des pages** : les paquets sont rangés en pages (32 Ko chez l'app de référence, spec). Le GPU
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
chez l'app de référence en 5.7. **source** (documents d'Epic cités par la recherche) Méthode classique : 3 à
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

#### 2.2.12 Les faiblesses de l'app de référence à battre (spec, § 11)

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

