# etude-effets-visuels — 16. Simulation GPU et mémoire … 21. Bancs ajoutés
Index : [etude-effets-visuels.md](002-etudes-etude-effets-visuels.md)

> **Statut.** Mise à jour de recherche et développement du 2026-12-18 (DEC-140, DEC-313). Elle ne
> décide rien. Ni design, ni spec, ni code. Suite de 008 (méthode, brevets, jeux). Marques :
> **source**, **inférence**, **non vérifié**. Aucun chiffre n'est une mesure de notre moteur.
> Chaque chiffre porte son matériel quand la source le donne.

## 16. Simulation GPU : compactage, tri, mémoire par particule

### 16.1 Compactage et nombre de vivantes

**Ce qui est publié (2025-2026).**

- Le motif « liste des vivantes en deux exemplaires, liste des mortes, arguments de dessin et de
  calcul écrits par le GPU » reste la base (003 §3.1). Un système en Rust le fait :
  **bevy_hanabi** 0.19.0 (publié environ 2026-06-27) puis 0.20.0, licence MIT ou Apache-2.0.
  Il regroupe les instances d'un même effet dans un seul lot de calcul, trie les rubans en
  parallèle, gère des effets parents et enfants avec des événements de naissance **sur le GPU**
  (depuis 0.15), et attend qu'un effet soit prêt avant de le faire tourner (0.17).
  **source** (journal des changements du dépôt ; documentation générée).
- **Enshrouded** (jeu livré) garde un état persistant par particule, deux listes d'indices actifs
  en va-et-vient, une liste libre ; il calcule le nombre de groupes **d'après le nombre actif**, et
  exécute plusieurs paquets de particules en un seul lancement. Sa conclusion : « beaucoup de
  petits lancements sont rapides ». **source** (GPC 2025, diapositives de Feller).
- L'app de référence compacte par **un ajout atomique par groupe de fils** ; l'ordre des
  survivantes dépend de l'ordonnancement ; le processeur garde un majorant corrigé par une relecture
  (001 §4 flux B, PTC-F3). **source** (001).

**Comment faire mieux (inférence).**

1. **Compactage stable.** Une somme préfixe par bloc donne à chaque survivante sa place dans
   l'ordre d'entrée. Le résultat est le même à chaque exécution : c'est la condition du chemin
   « film » de DEC-201. Coût probable : une passe de plus ; à mesurer (banc 21).
2. **Bornes sûres sans relecture** (001 Q-4, Q-5). Le nombre maximal de vivantes d'un émetteur est
   le taux de naissance multiplié par la durée de vie maximale, plus les rafales. Le GPU garde le
   compte exact. Le processeur n'a besoin que de la borne, calculée à la déclaration de l'effet.
   La boîte englobante vient de la position de naissance, de la vitesse maximale et de la gravité
   sur la durée de vie. Aucune relecture n'est nécessaire (DEC-173).
3. **Mise à jour en place.** Avec des listes d'indices, chaque fil écrit sa propre place : un
   seul tampon d'état suffit, au lieu des deux ou trois de l'app de référence (001 §7).
4. **Rien sur les graphes de travail.** Les graphes de travail du GPU (D3D12) génèrent des tâches
   depuis un nœud de shader (ACM, 2024-08-09, génération procédurale). Je n'ai trouvé aucune source
   qui les applique aux particules, et Metal n'a pas d'équivalent connu ici. **Non vérifié ; ne pas
   en dépendre.**

### 16.2 Tri GPU : l'attente active entre blocs n'est pas sûre sur Apple

**Ce qui est publié.**

- Le tri par chiffres « Onesweep » (NVIDIA, 2022-06-03) lit et écrit les clés deux fois par passe
  au lieu de trois : 29,4 milliards de clés par seconde pour 256 millions de clés de 32 bits sur A100.
  Il dépend d'un cumul « à retour en arrière décroché » : un bloc **attend** le résultat des blocs
  précédents. **source** (article arXiv 2206.01784).
- Le moteur PlayCanvas (WGSL, port d'un code MIT de Thomas Smith) écrit en commentaire que cette
  attente exige une **garantie de progression des fils** ; les puces Apple, Mali et Adreno ne
  l'ont pas ; il y garde un tri en passes séparées. **source** (code du moteur ; date non lue).
- Un tri Apple en Rust, **forge-sort** : sur M4 Pro (20 cœurs GPU, 48 Go, médiane de 7 passes,
  entiers 32 bits aléatoires), 4 millions de clés en 5 242 millions de clés par seconde sans copie
  (environ 0,8 ms) ; 16 millions en 4 131 (environ 3,9 ms) ; **avec valeurs associées**
  (« sort_pairs ») 882 millions par seconde à 16 millions de clés. Son algorithme : histogramme
  des octets hauts, dispersion par ajout atomique **sans attente**, puis trois passes de poids
  faible fusionnées. Les deux pages du même README donnent des temps différents (4 millions : 3,17
  ou 1,77 ms avec copie) : **ordre de grandeur seulement**. **source** (README, 2026-02-20).
  **Licence AGPL-3.0 : interdite** (`deny.toml`). On lit l'idée, on n'en reprend aucune ligne.
- AMD (2025-05-06) réduit la mémoire temporaire d'Onesweep par des tampons circulaires. Ne sert
  pas Apple. **source** (GPUOpen).
- Une documentation tierce mesure sur un GPU de station (matériel non précisé) que la variante
  « une lecture » à retour en arrière est **plus lente** que quatre noyaux simples : 15,79 ms contre
  9,90 ms à 10^8 clés flottantes. **Non vérifié** (matériel non donné).
- L'app de référence : tri bitonique jusqu'à 131 072 éléments, tri par chiffres au-delà, tri **éteint
  par défaut** pour les sprites (001 §4, CL-4). **source** (001).

**Pour nous (inférence).**

- Tri par chiffres de 8 bits, **sans attente active entre blocs** : un noyau d'histogramme, un cumul,
  une dispersion. Chemin identique sur tous les GPU ; un chemin plus rapide à attente active
  seulement là où la garantie existe (DEC-142 : tous les chemins écrits).
- Le tri doit porter des **paires** (clé, indice), pas des clés seules : le chiffre de 882 contre
  4 131 millions par seconde montre l'écart.
- **Ne trier que ce qui l'exige.** Avec la transparence sans ordre (section 22), le tri ne sert
  plus qu'aux rubans, aux ordres explicites et au film. Enshrouded expose six modes de tri choisis
  par l'effet, dont « aucun » (diapositives de Feller). **source** + **inférence**.
- Pour 131 072 éléments ou moins : tri en mémoire de groupe, pas de passe globale.
- Les barrières entre passes coûtent cher sur une architecture à tuiles : un dépôt de projet
  (2026-04-13) en compte 38 pour un tri à 8 passes de 8 bits. **Anecdote d'un projet de
  hobbyiste ; non vérifié** ; la conséquence (fusionner les passes) vaut d'être mesurée.

### 16.3 Mémoire par particule

**Ce qui est publié.**

- JangaFX annonce, sur sa feuille de route, « plus de 500 millions de particules GPU sur une carte
  de 24 Go » pour la réécriture de son système (2025-04-17). C'est un **objectif**, pas une mesure.
  Cela fait au plus 48 à 51 octets par particule, listes comprises (24 Go divisés par
  500 millions, selon Go ou Gio) : **inférence**.
- L'app de référence : champs de 4 octets, deux à trois tampons, tampon de rendu copié, vecteurs
  de mouvement précis actifs par défaut, demi-précision éteinte (001 §7, PTC-F16). Un état de
  16 champs de 4 octets fait 64 octets ; en deux ou trois tampons : 128 à 192 octets
  (**inférence**, exemple, pas une mesure).
- hanabi range les particules de plusieurs effets dans de grands tampons partagés (« slab ») : une
  seule allocation, sous-découpée (journal 0.17.0). **source**.

**Cible proposée (inférence, à mesurer).**

| Donnée | Forme | Octets |
|--------|-------|:------:|
| Position | 3 × entier de 16 bits, relatif à la boîte de l'effet | 6 |
| Vitesse | 3 × demi-flottant | 6 |
| Âge et durée de vie | 2 × demi-flottant | 4 |
| Rotation, variante | demi-flottants ou entiers de 8 bits | 4 |
| Graine | entier de 32 bits (le reste vient du hachage de la graine) | 4 |
| Couleur, taille, opacité | **non stockés** : courbes lues à l'âge | 0 |
| Image précédente (mouvement) | **non stockée** : déduite de la vitesse | 0 |
| Liste active, liste libre | 4 + 4 octets | 8 |
| **Total** | | **32 à 40** |

Gain visé : 3 à 6 fois moins que les défauts de l'app de référence, et au moins au niveau de
l'objectif de JangaFX. À prouver par le banc `prep-particules-memoire`. La position en entiers
relatifs à la boîte suppose un effet à boîte connue (bornes sûres, 16.1) ; un effet sans boîte
garde des flottants de 32 bits.

## 17. Un langage d'effet sans explosion de pipelines

**Le fait.** Enshrouded compile **un programme de calcul par type de particule**, écrit en HLSL.
Résultat chiffré, matériel nommé (RTX 2070) :

| Mesure | Valeur | Source |
|--------|--------|--------|
| Types de particules / définitions d'effets / nœuds | 376 / 1 689 / 16 519 | diapositives de Feller, GPC 2025 |
| Pipelines (approximatif) | **6 787** pour les effets, 711 pour tout le reste | idem |
| Binaires de shaders | 761 Mo ; le plus gros pipeline : 489 Ko | idem |
| Mémoire vidéo prise par les pipelines d'effets | environ 1,5 Go (budget de mémoire annoncé : 8,4 Go avec les effets, 6,9 Go sans ; lecture de la diapositive) | idem |
| Compilation à l'exécution | plus de 30 minutes | idem |

Ce qu'ils ont tenté : retirer des branches qui se dupliquaient (60 s de compilation hors ligne
gagnées sur une console), remplacer des bruits procéduraux par une texture ; **échec** : remplacer
les expressions par un index de table, car les shaders devenaient trop gros et instables ;
**en cours** : évaluer les expressions comme des **données** (« 0,2 × aléa(0,3 ; 1) » devient
« $0 × aléa($1 ; $2) »), avec une machine virtuelle jugée « trop générale », donc des expressions
courantes paramétrées. Ils concluent : « les permutations de shaders restent un problème ».
**source** (diapositives).

**Pourquoi cela compte pour nous.**

- DEC-297 : un seul langage d'effet, compilé vers le processeur et la carte. Le piège est de
  compiler **un programme par effet** : le coût de l'app de référence (PTC-F10, PSO par émetteur)
  et d'Enshrouded vient de là. hanabi génère aussi ses shaders depuis des gabarits, un par effet
  (DeepWiki, 2026-09-20 : **source de seconde main**).
- AGENTS.md : « rien ne bloque une frame, compilation comprise ».

**Forme recommandée (inférence).**

1. Les **expressions et paramètres** sont des **données** : tables de constantes et petits
   programmes à pile lus par un nombre fixe de noyaux. Une expression courante devient une entrée de
   la table, pas un nouveau shader.
2. Un **noyau par famille de modules** (naissance, forces, collision, courbes, rendu), pas un par
   effet. Un effet est la liste de ses modules et de ses tables.
3. Les modules **chauds** (collision, tri, bruit) restent compilés à l'avance.
4. Le même format de données sert le processeur : mêmes tables, même résultat (DEC-297, EX-1).
5. Chaque effet déclare un **délai maximal** de préparation et un repli (EX-28).
6. Trois nombres sont suivis dès le premier banc : **pipelines, mégaoctets de binaires, secondes de
   compilation**. Cible : des centaines de pipelines pour des centaines d'effets (**inférence**),
   contre 6 787 pour 1 689 définitions.

Banc : `prep-effets-pipelines` (section 21).

## 18. Fumée et feu en grille

### 18.1 État de l'art 2025-2026

**EmberGen 2.0, alpha publique du 2026-11-25** (JangaFX ; Windows, Linux, Apple silicon). Les chiffres
sont **ceux de l'éditeur, repris par des sites** (Digital Production, RenderBob, DoubleJump,
WorkflowShelf, CGinterest) ; aucun n'est un banc indépendant.

| Point | Chiffre (source) |
|-------|------------------|
| Domaine virtuel | 8 192 voxels par axe ; la simulation **suit** l'émetteur ; un domaine dense reste possible |
| Mémoire des voxels actifs | environ 200 millions pour 6 Gio ; 300 millions pour 8 Gio ; 1 milliard pour 24 Gio ; plafond de conception 2,15 milliards pour 48 Gio (estimations de l'éditeur) |
| Comparaison avec la version 1 | la version 1 plafonne à environ 400 millions de voxels denses, soit environ 100 millions de voxels creux (CG Channel, 2025-01-27) ; l'éditeur annonce 10 à 15 fois plus de voxels actifs |
| Octets par voxel actif | environ 26 à 32 (6 Gio ÷ 200 M ; 24 Gio ÷ 1 G) : **inférence** |
| Essai de combustion | 364,5 millions de voxels actifs, 3 à 5 images par seconde sur RTX 6000 ; la vidéo est accélérée (RenderBob) |
| Budget des présets neufs | environ 4 Go de mémoire vidéo (Born Digital, 2026-12-04) |
| Combustion | modèle à **oxygène et suie** ; « la fumée est un gaz non brûlé » ; point de rosée ; jusqu'à 23 composants dans une même simulation ; rayonnement du corps noir |
| Ce qui manque encore | boucles, remise à l'échelle du temps, particules, **cache de volumes** (feuille de route) |
| Défaut des grilles creuses | écrasement du bord d'un panache qui s'étend : l'éditeur dit l'avoir réglé |

Ce que cela prouve : une grille creuse GPU tourne sur les puces Apple (**source** : liste de
plateformes de l'éditeur). Ce que cela **ne** prouve **pas** : qu'un jeu peut en payer des centaines
de millions. Un essai à 364,5 millions tourne à 3 à 5 images par seconde sur une carte de station
(**inférence** : un budget de jeu se compte en millions de voxels).

**EA SEED, Vaporwave** (GPC 2025, diapositives de Chris Lewin). **source.**

- But : simuler **tout l'air** autour du joueur ; les simulations de fluide « standard » ne sont pas
  assez efficaces ; le rendu de volume standard convient mal à un contenu épais, hétérogène et
  rapide.
- Méthode : **grilles emboîtées en « clipmap »** : une suite de grilles de même nombre de voxels,
  chacune deux fois plus grande que la précédente ; **recherche en temps constant, sans table**, sans
  effet de cache, sans remaillage. Défaut avoué : le détail fort n'existe qu'à un endroit.
- Déplacement de la grille avec la caméra : astuce du **nombre de Courant entier** (déplacement d'un
  nombre entier de cellules) : exact dans une grille, mais un saut apparaît à la frontière ; un
  filtre « de suppression des sauts » avec zone de transition le masque.
- Pression : **multigrille en clipmap** (Martin et Cartwright, 1996) à la place de la pile de
  niveaux réduits.
- Interaction : un seul champ de vitesse et quatre matériaux visuels et physiques ; collision par le
  champ de distance global de l'app de référence ; une interface de données donne aux particules GPU
  un accès en lecture et en écriture à la simulation.
- Rendu : marche de rayon jusqu'au tampon de profondeur, **sans froxels, sans reprojection
  temporelle** ; occlusion volumétrique (voir 24.5).
- Temps : 64×64×32×3 voxels : **1 ms** de simulation ; 128×128×64×3 : **2,5 ms**, « sur une plateforme
  console » non nommée. Le « ×3 » est probablement le nombre de niveaux (**inférence**) : cela fait
  environ 0,39 puis 3,1 millions de voxels.
- Limites annoncées : mémoire de l'allocation dense, tir à longue portée, collision « moyenne »,
  jeu en réseau.

**L'app de référence (001 et documentation).**

- Grilles denses en texture 3D, plafonds fixes (001 CL-20, PTC-F18) ; modèle de gaz à deux grandeurs
  principales : densité et température ; la combustion d'EmberGen en a quatre (fumée, combustible,
  température, flammes) selon un tutoriel comparatif de 2025-08-21 (**source**).
- La documentation du moteur range les fluides 3D parmi les gabarits « conçus pour le cinéma » et
  les gabarits 2D parmi ceux « optimisés pour les jeux » ; les volumes hétérogènes sont marqués
  « expérimentaux » (version 5.6). **source.** Un guide propose de **cuire** un fluide en planche
  d'images pour les effets de fond.
- Un cache de volumes importé de 10,6 Go de VDB donne 879 Mo (environ 12 fois) : voir 20.

### 18.2 Les trois voies de grille creuse

DEC-200 demande une grille 3D creuse avec une version processeur à grille réduite. La section 14
ferme une voie. Il en reste trois.

| Voie | Principe | Pour | Contre | Brevets (14) |
|------|----------|------|--------|--------------|
| **A. Clipmaps emboîtées** | N grilles denses de même taille, centrées sur la caméra ou l'effet | Accès en temps constant, aucune indirection, pire cas borné (Vaporwave) ; version processeur évidente (même schéma, grille plus petite) | Mémoire dense par niveau ; détail fort en un seul lieu ; sauts à rebasculer | Aucun élément des brevets lus |
| **B. Briques creuses, table écrite par le GPU** | Table de pages en tampon ; une passe de calcul marque les briques occupées de l'image précédente et alloue dans une réserve | Mémoire proportionnelle à la matière ; panaches longs ; semblable à EmberGen 2 | Indirection à chaque lecture ; coûteuse aux coins de briques ; allocation à borner (le « nombre maximal de tuiles » d'EmberGen tronque le panache quand il est atteint) | Ni décision du processeur, ni ressources en tuiles : hors revendication 1 de US 9,940,689 (**inférence**, à faire lire) |
| **C. Dense réduite** | Une grille dense de 64³ à 128³ | La plus simple ; c'est la version processeur | Mémoire et temps croissent avec le volume | Aucun |

**Recommandation (inférence).** Livrer **A** comme chemin de base (scènes de jeu autour du joueur),
**B** comme chemin des grands panaches, **C** comme repli processeur. Un banc tranche (21). Ce choix
reste à valider par le conseil (DEC-199).

### 18.3 Ce qui bat l'app de référence

- **Plus réaliste** : combustion à quatre grandeurs au moins, rayonnement du corps noir lu dans la
  température, suie, rendu sans reprojection (donc sans traînées) : sources en 18.1.
- **Plus rapide à qualité égale** : multigrille de clipmap pour la pression à la place des itérations
  voisines (Vaporwave) ; la simulation tourne à 1 ms pour 0,39 million de voxels sur une console.
- **Moins de mémoire** : creux (B) ou emboîté (A) à la place d'un cube dense ; voxels en demi-flottant
  par canal ; le gain de 26 à 32 octets par voxel actif d'EmberGen 2 est la barre à tenir.
- **Le feu en jeu, pas seulement en cinéma** : l'app de référence classe les fluides 3D « cinéma ».
- **Flipbook cuit comme palier de LOD** (DEC-202, quatre niveaux) : le guide de l'app de référence
  le dit aussi pour les effets de fond. Ce palier reste.

### 18.4 Un détail d'EmberGen 2 à garder en tête

JangaFX mène un essai de « rendu rustique » : des **taches gaussiennes** posées sur une grille de
voxels, sans étirement, avec **environ 64 Mo** de mémoire vidéo (feuille de route, 2026-03-16).
C'est une expérience d'éditeur, non livrée. **Pari à mesurer**, pas une recommandation.

## 19. Fluides d'effet : MPM, SPH

DEC-202 garde les fluides MLS-MPM **éteints** par défaut. Cette partie ajoute des chiffres publiés.

| Banc public | Particules | Temps par pas | Matériel et conditions | Source |
|-------------|-----------:|--------------:|------------------------|--------|
| MLS-MPM, WebGPU | 98 010 | 0,424 ms | Radeon RX 6950 XT, Ryzen 5 7600X, Chromium 149, Windows 11 ; médiane de 120 pas, horodatage GPU | README du dépôt flow-mpm-fluid |
| idem | 999 297 | 4,036 ms | idem ; le coût croît en ligne droite à partir de 50 000 | idem |
| MLS-MPM, OpenGL (calcul) | 131 072 | 0,575 ms par sous-pas | RTX 3080 10 Go, pilote 617.14, Windows 11 ; 24 sous-pas par image, médiane de 3 séries | README du dépôt MPM (2026-03-27) |
| idem, WebGPU | 131 072 | 1,085 ms par sous-pas | même machine, Chrome 155 | idem |
| MLS-MPM, WebGPU | environ 100 000 | temps réel | **GPU intégré** AMD (Ryzen 7 5825U) | Codrops, 2025-02-26 ; matsuoka-601, 2025-01-15 |
| idem | environ 500 000 | temps réel | RTX 3060 portable | idem |

**Ce que les chiffres disent (inférence).**

- Un fluide d'effet de **100 000 à 300 000 particules** tient dans un budget d'effet sur un GPU
  intégré ou moyen. Un million de particules coûte environ 4 ms sur une carte haut de gamme : un
  effet « héros », pas un effet de fond.
- Sur la même machine, le chemin **natif** va environ **1,9 fois plus vite** que le même banc en
  WebGPU (0,575 contre 1,085 ms à 131 072). Cela appuie le choix de ne brider qu'à l'export web
  (AGENTS.md) ; **non vérifié** hors de ce banc d'un seul auteur.
- Le transfert de particules vers la grille se fait par `atomicAdd` (article de matsuoka-601). Avec
  des **entiers en virgule fixe**, l'addition est associative : l'ordre des fils ne change plus le
  résultat. C'est une piste de chemin déterministe sans atomiques ordonnés pour DEC-201 (**inférence** :
  à prouver par un banc ; la précision de la virgule fixe est un risque).
- Brevet : voir 14. MPM et FLIP restent sur **grille plate** (blocs denses ou table de hachage de
  blocs), sans arbre ni sous-cellules.
- Licences des dépôts ci-dessus : **non vérifiées**. Lecture seule.

SPH : un article de 2025-09-01 (Unity) annonce 168 600 particules par milliseconde sur un tri par
comptage et somme préfixe. Matériel non extrait de ma lecture : **non vérifié**, non repris.

## 20. Caches de simulation et volumes cuits

**Chiffres publics.**

| Format | Taux | Conditions | Source | Admis ? |
|--------|------|-----------|--------|:-------:|
| Texture de volume creux animée de l'app de référence | 10,6 Go de VDB → 879 Mo (environ 12 fois) | explosion de 4 s à 60 images par seconde, import dans l'éditeur | tutoriel de la communauté, 2025-08-21 | n/a (comparaison) |
| ZibraVDB | « 95 à 99 % » ; 191 Mo → 2,5 Mo (76 fois) ; 30 Go → 1 Go selon un témoignage | décompression sur GPU, une image à la demande | page du vendeur | **non** : licence commerciale fermée |
| NeuralVDB (NVIDIA) | 10 à plus de 100 fois sur du VDB déjà compressé ; **140,9 fois** sur des volumes de densité | réseaux de neurones hiérarchiques ; entraînement par image, accéléré par un départ à chaud (1,2 à 3,1 fois) | ACM Transactions on Graphics, 2024-02-28 | **à éviter** : dépend d'un entraînement ; DEC-332 demande une voie sans réseau pour les textures, même logique |
| VDB non compressé d'un outil | « compression de VDB » est **retardée** sur la feuille de route de JangaFX | | feuille de route, 2025-04-28 | n/a |

**Lecture de VDB.**

- OpenVDB est sous **Apache-2.0 depuis la version 12.0 (2024-10-31)** ; avant : MPL-2.0.
  **source** (Phoronix ; dépôt). Il est en C++ : pas dans le moteur (AGENTS.md). Le cuiseur d'assets
  est un programme à part ; DEC-332 y admet des encodeurs C et C++ par un pont natif en crate
  frontière. Une lecture VDB dans le cuiseur est donc possible par cette voie (**inférence**).
- Deux ports en Rust pur existent : **vdb** 0.1.0 (licence MIT, 49 000 lignes, lecture et écriture
  de fichiers VDB, couche NanoVDB, publié il y a environ deux mois) et **openvdb-rs** (Apache-2.0,
  annoncé le 2026-11-23, octets identiques à la référence selon l'auteur). Le lecteur **nanovdb-rs**
  est en **MPL-2.0 : refusé** (DEC-061). Maturité, maintenance et exactitude : **non vérifiées**.

**Ce que l'app de référence fait** (001 §7) : blocs bruts sans compression propre, mémoire de volumes
de 5 000 Mo, interpolation éteinte. **Ce que l'on fait mieux (inférence).**

1. Importer VDB **dans le cuiseur** seulement. Le moteur ne lit jamais un VDB.
2. Format d'exécution **à nous** : briques de 8³ ou 16³, voxels en 8 bits avec une plage par brique,
   **delta temporel** par brique entre images voisines, codage entropique à décompression rapide,
   accès direct à une image (saut à un repère, 3.18). Aucune dépendance à un réseau de neurones.
3. Taux visé : **supérieur à 12 fois** (la barre de l'app de référence) à qualité mesurée par
   FLIP-image. Le taux ne vaut que par son banc ; aucune valeur n'est promise ici.
4. Le même format sert le cache de simulation (001 EX-15) et les explosions héros de 3.6.

## 21. Bancs ajoutés (en plus de ceux de 002 §8)

| Banc | Question | Mesure |
|------|----------|--------|
| `prep-compactage-stable` | compactage stable par préfixe contre ajout atomique par groupe | ms, identité d'une exécution à l'autre, 10⁴ à 10⁷ particules |
| `prep-tri-gpu-apple` | tri de paires en passes sans attente active, fusionné ou non, contre tri bitonique | ms et Mkeys/s pour 10⁴ à 1,6×10⁷ ; barrières ; mémoire |
| `prep-particules-memoire` | état de 32 à 40 octets, un tampon, mouvement déduit | octets par particule, ms, erreur de position (FLIP-image) |
| `prep-effets-pipelines` | noyaux par famille et expressions en données contre un noyau par effet | nombre de pipelines, Mo de binaires, secondes de compilation, ms par image |
| `prep-fumee-clipmap-briques` | voies A, B et C de 18.2 | ms par pas, octets par voxel actif, qualité, taille de panache |
| `prep-mpm-virgule-fixe` | transfert par entiers en virgule fixe contre flottants | écart de pixel entre deux GPU, ms |
| `prep-cache-volume` | format maison contre VDB brut | taux, ms de décompression par image, erreur FLIP-image |
