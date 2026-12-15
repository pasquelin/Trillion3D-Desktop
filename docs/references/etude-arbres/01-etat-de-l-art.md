# Étude de recherche : les arbres et les buissons en temps réel et en cinéma — partie 1/3
Index : [etude-arbres.md](../etude-arbres.md)

## 1. Ce que le mainteneur a décidé, et la question tranchée

Le mainteneur demande (ses mots, 2026-12-15) « les meilleurs arbres et buissons que l'on sache faire aujourd'hui, sans les contraintes du web et sans perte d'images par seconde », avec « des réglages pour le jeu et pour le cinéma », « une interface enrichie pour la personne qui fabrique » et « une taille réaliste ».

Règles qui cadrent : plus d'images par seconde qu'Unreal pour une image plus belle (DEC-069, C-10, C-11) ; toutes les plateformes à égalité, tout se lit au démarrage (DEC-148) ; rien n'est absent parce qu'une machine ne le porte pas (DEC-142) ; scène immobile = coût quasi nul (D16) ; aucun appel de dessin par arbre (D7) ; aucune allocation par instance (D4) ; rien ne bloque une image, aucune lecture GPU attendue (D13) ; tout est réglable (règle 4) et pilotable (règle 3) ; chaque fonction est un module que le projet choisit (DEC-101).

La question : quelle est la meilleure façon connue de **fabriquer, varier, placer, trier, dessiner à toute distance, animer, éclairer, ombrer et régler** des arbres et des buissons, avec quelle **taille réaliste garantie**, quels replis par matériel, quel budget par niveau, quels profils « jeu » et « cinéma », quelle interface, et quelles mesures prouveront qu'on bat Unreal ?

Mots simples, une fois pour toutes (ceux de l'étude de l'herbe sont repris) :
- **Grappe (cluster)** : un petit paquet de 128 à 256 triangles que le GPU accepte ou rejette d'un coup.
- **Assemblage** : un arbre décrit comme « un tronc plus des milliers de copies de quelques feuilles, brindilles et branches », rangées comme de simples positions au lieu d'être recopiées en triangles.
- **Voxel** : un petit cube de volume. Au loin, le feuillage devient un nuage de cubes de la taille d'un pixel, au lieu de triangles.
- **Imposteur** : une « photo » d'un arbre prise de nombreux côtés, que l'on affiche sur un carré à grande distance.
- **Alpha-test / carte de feuilles** : un carré portant une image de feuilles, dont les pixels transparents sont jetés au dessin. C'est la technique classique, et celle qui coûte le plus en surdessin.
- **Surdessin (overdraw)** : le GPU colorie plusieurs fois le même pixel parce que des surfaces se recouvrent.
- **Os / pivot** : un point de pliage. Le vent plie le tronc, puis les branches, puis les feuilles, chacun autour de son pivot.
- **Transmission** : la lumière qui traverse une feuille et la fait paraître verte et lumineuse à contre-jour.
- **BVH / structure d'accélération** : l'index que le GPU construit pour lancer des rayons ; reconstruit quand la géométrie bouge.
- **Allométrie** : les rapports réels entre la hauteur d'un arbre, son diamètre de tronc et la largeur de sa couronne.

## 2. L'état de l'art, technique par technique

Marques : **source** (page ouverte pendant cette étude, le 2026-12-15 sauf mention), **rapporté** (résumé secondaire ou notes de la session web, source d'origine non rouverte), **inférence** (mon raisonnement), **non vérifié** (équivaut à `[à vérifier]`).

### 2.1 Géométrie complète ou cartes de feuillage en alpha

**Ce que c'est.** Deux familles. (a) La *carte* : une feuille ou un bouquet de feuilles est une image sur un carré, avec transparence ; peu de triangles, beaucoup de surdessin. (b) La *géométrie complète* : chaque feuille est de vrais triangles ; beaucoup de triangles, mais des surfaces opaques que le GPU sait trier sans jeter de pixels.

**Qui fait quoi.**
- **Unreal (feuillage Nanite)** : la page de documentation (titrée 5.9, **expérimental**, **source**) dit que le feuillage garde « un aspect volumique sans cartes ni niveaux de détail à la main » ; trois pièces : assemblages, voxels, animation par os (2.2, 2.3, 2.5). Le plus gros arbre de la présentation de 2025 compte **41 millions de triangles, 12 pièces uniques, 2 160 instances de pièces, 850 os** ; la scène montre **500 000 instances de dizaines de variétés d'arbres de 1 à 10 millions de polygones chacune** (**source**, doc « Nanite Foliage » et « Nanite Assemblies », ouvertes le 2026-12-15). Le studio dit que « 95 % de l'écran est souvent du feuillage » et que la scène tourne à **60 images par seconde avec lancer de rayons sur une PS5 de base** (**rapporté** : compte rendu de presse du State of Unreal, 2025-06-03 ; chiffres du studio, matériel indiqué mais conditions non publiées ; le studio précise que la présentation n'est pas représentative du jeu final). Le feuillage Nanite est **désactivé par défaut** (case à cocher du projet) et la doc avertit de la prudence en production (**source**).
- **Unity** : arbres du terrain et SpeedTree en maillages avec **groupes de niveaux de détail** ; le fondu entre niveaux coûte cher en dessins ; sur la scène de démonstration forestière de Unity (2018) le fondu a été coupé « sur le plus d'objets possible » et la végétation du petit format supprimée au-delà de 25 m (**source** : blog Unity du 2018-06-29, https://unity.com/blog/industry/book-of-the-dead-quixel-wind-scene-building-and-content-optimization-tricks). Le dessin « GPU Resident Drawer » d'Unity 6 réduit les appels côté processeur sans chiffre publié ; il demande Forward+ et le calcul ; la doc dit qu'il « allonge les builds » et que le gain « dépend de la scène » (**source** : doc 6.0). Un rapport d'anomalie Unity dit que le fondu de niveaux animé ne marche pas avec lui (**rapporté** : suivi d'anomalies Unity, résolution annoncée en 6000.2.12f1, non confirmée par moi).
- **Ghost of Yōtei (Sucker Punch, 2025-10-23)** : les montagnes lointaines contiennent plus d'un million d'arbres, rochers et buissons, ramenés par le tri GPU à ≈ 60 000 éléments dessinés (**source** : blog PlayStation, voir l'étude de l'herbe 2.1). L'équipe y parle d'un rendu entièrement piloté par le GPU pour la végétation.
- **Ghost of Tsushima (2020)** : plantes « équipées d'articulations qui répondent au vent local », même bruit de rafale sur arbres et buissons que sur l'herbe ; **au loin, tout le feuillage est remplacé par une texture dessinée par les artistes** (**source** : blog PlayStation « Crafting the world of Tsushima », 2020-07-09 et article d'un blog tiers, **rapporté** pour le détail).
- **Horizon Forbidden West (Guerrilla)** : « texturage différé en tuiles » pour accélérer le feuillage et la géométrie à test alpha (**source** : résumé de la session GDC, James McLaren ; diapositives non lues).

**Le surdessin des cartes** (**source**) : le test alpha empêche le rejet précoce par la profondeur, car le programme de pixel doit tourner pour décider de jeter ; les triangles sont traités par blocs de 2×2 pixels, donc un triangle fin coûte quatre pixels (« quad overshading », voir l'article « Overdraw in Overdrive », https://blog.selfshadow.com/publications/overdraw-in-overdrive/). Un message de forum de développeur : « le surdessin est de loin le plus gros problème du feuillage » (**rapporté**, vieux fil de 2007). Un blog de 2026 donne des facteurs de 8-15× vers 1-2× sans source : **non utilisé**. Le fondu en alpha-to-coverage donne de meilleurs bords, pour un coût plus élevé (**rapporté**, même fil).

**Piège.** La géométrie complète n'est pas gratuite : il faut un moteur qui sache trier des dizaines de millions de petits triangles (grappes, tampon de visibilité, rastériseur logiciel pour les triangles sous le pixel). Sans cela, le choix « tout en vrai » ruine l'image par seconde. Notre moteur est conçu pour cela (P3, `T-RND-1` à `T-RND-3`), donc la carte alpha n'a plus de raison d'être **le chemin par défaut** (**inférence**).

**Verdict.** Retenu : feuilles en **géométrie opaque** (aucun test alpha au dessin des surfaces visibles), avec les contours découpés dans le maillage ; la carte alpha reste un format d'**import** et un repli pour les GPU qui ne tiennent pas la charge (profil `fast`, chemin C). Pour les rayons (cinéma), le test alpha se garde, accéléré par les micro-cartes d'opacité (2.12).

### 2.2 Instances massives et assemblages : la mémoire est le vrai mur

**Ce que c'est.** Un arbre réaliste de 40 millions de triangles ne tient ni sur disque ni en mémoire de flux s'il est écrit en triangles. L'assemblage range les feuilles et brindilles comme un tableau de matrices qui pointent vers quelques pièces uniques.

**Chiffres d'Epic** (**source** : docs « Nanite Assemblies » et « Nanite Foliage », ouvertes le 2026-12-15 ; matériel et conditions non précisés dans les pages ; **chiffres annoncés par l'éditeur**) : le plus gros arbre passe de 3,5 Go à ≈ 29 Mo sur disque ; la mémoire de flux d'un arbre dans une vue passe de ≈ 36 Mo à ≈ 2,7 Mo ; un assemblage porte jusqu'à 65 000 pièces ; aucune duplication de géométrie ; les matrices des pièces sont calculées « à la demande » pendant le tri des grappes ; au loin les pièces fusionnent dans le maillage de base et perdent leur identité. **Limites écrites** : un assemblage ne peut pas en contenir un autre (une seule couche d'instances) ; les pièces d'un assemblage squelettique restent rigides dans la pose de repos (elles suivent un os mais ne se déforment pas) ; les données par instance ne sont pas lisibles par le graphe de matière ; chaque assemblage garde sa propre copie des données de pièces (rien n'est partagé entre assemblages qui citent les mêmes pièces).

**Chaîne de création d'Unreal** (**source**, docs ; modules expérimentaux) : un utilitaire de construction d'assemblages, une passerelle PCG, l'éditeur de végétation procédurale (2.9), l'import USD avec schémas de liaison aux os.

**Notre idée** (**inférence**) : (1) autoriser **deux couches** (feuille → grappe de feuilles → arbre) comme le font les moteurs de rendu de cinéma, où l'on imbrique les instances (« une feuille instanciée sur un arbre, lui-même instancié dans une forêt », **source** : fil du forum AOUSD sur le « Hydra 2.0 » et article Karma/Houdini de novembre 2026, à propos des **risques d'aplatissement** : certains chemins de rendu développent les instances et perdent la mémoire gagnée ; il faut vérifier qu'on les garde partagées) ; (2) **partager** les pièces entre arbres d'une même espèce (Epic ne le fait pas) ; (3) exposer **une couleur et une phase par instance de pièce** (Epic non : la valeur par instance n'est pas lisible), donc des feuilles qui jaunissent une à une.

### 2.3 Le lointain : voxels, imposteurs, élagage stochastique, Gaussiennes

**Voxels (Unreal, 5.7 à 5.9, expérimental).** Le constructeur voxélise les grappes en briques de **4×4×4 voxels**, au plus **128 briques par grappe** ; une grappe passe des triangles aux voxels seulement si l'erreur de simplification est plus faible ; à l'exécution, les grappes de voxels sont triées par profondeur et rastérisées avant-arrière avec une permutation de shader spéciale ; chaque voxel garde une **distribution de normales** et le pixel en tire une au hasard (bruit absorbé par le lissage temporel ; un traitement direct de la distribution est « prévu ») (**source** : doc « Nanite Foliage »). La doc dit que les voxels vont « généralement mieux que les triangles au loin », sans chiffre. Les propriétés de voxélisation « changeront ou disparaîtront probablement » (**source**). Un fil de forum de 2025 signale que les ombres par rayons ne marchent pas avec les arbres voxélisés en 5.7 (**rapporté**, une anecdote ; état en 5.8 **non vérifié**). La session web a relevé dans le source local que la détection de « géométrie fine » du lissage temporel s'allume d'elle-même quand le feuillage Nanite est actif (**rapporté**, lecture non rouverte ici ; aucun chemin de source repris).

**Imposteurs.** Technique ancienne (cartes octaédriques à 8×8 ou plus de vues ; variantes à profondeur de pixel). Je n'ai trouvé **aucun article de recherche de 2023 à 2026 qui l'améliore** : le plus récent est un partage de communauté d'août 2025 (200 000 arbres sur un terrain, avec la question non résolue du surdessin) (**source** : https://discourse.threejs.org/t/a-forest-of-octahedral-impostors/85735). Unity et Ghost of Tsushima (2.1) les remplacent ou les suppriment au loin. Les imposteurs coûtent du surdessin (carré à bords transparents) et ne s'éclairent bien qu'avec des normales et de la profondeur cuites.

**Élagage stochastique (Pixar, 2007).** « Stochastic Simplification of Aggregate Detail » (Cook, Halstead, Planck, Ryu, rapport technique Pixar 06-05a, SIGGRAPH 2007) : pour des détails faits d'un très grand nombre de petits objets (feuilles, herbe), on **retire au hasard des éléments et on agrandit les autres** pour conserver l'aspect moyen ; « Stochastic Pruning » (Cook et Halstead) l'illustre sur une plante de 320 000 feuilles (**source** : https://graphics.pixar.com/library/StochasticSimplification ; https://graphics.pixar.com/library/StochasticPruning/paper.pdf). C'est le même principe que la **couverture constante** de l'herbe, appliqué aux feuilles d'une couronne. Il est repris pour le temps réel par des travaux de feuillage multirésolution (**rapporté** : résultat de recherche cite Gasch et coll., non lu).

**Gaussiennes (3DGS).** Des méthodes de niveau de détail par grappes de Gaussiennes existent (Virtualized 3D Gaussians, arXiv 2505.06523, mai 2025, dont les scènes de test contiennent des arbres ; GaussianPlant, arXiv 2512.14087, décembre 2025, reconstruction de plantes) mais **aucun papier trouvé** ne les propose comme moyen de dessiner des forêts animées par le vent (**source** : pages arXiv, résumés seulement). **Écarté** pour le dessin de base : ni vent, ni éclairage dynamique natif. Retenu comme **piste d'import** (capturer un vrai arbre) (**inférence**).

**Ce que nous retenons** (**inférence**) : une chaîne continue **triangles pleins → grappes simplifiées → voxels ou volume de feuilles → fusion au fond**, avec l'élagage stochastique sur les feuilles intermédiaires ; l'imposteur n'est qu'un repli du chemin réduit. Un **banc** départagera voxels et imposteurs à profondeur, y compris sur Apple8 (B-arbres-4).

### 2.4 Niveaux de détail continus, sans saut

- **Epic** : le niveau de détail d'un arbre se décide **par grappe**, avec erreur de simplification (la doc des voxels) ; le fondu de feuillage classique reste dithéré par défaut (spec TVG, amendement du 2026-12-15).
- **Unity** : groupes de niveaux de détail par objet ; le fondu animé coûte cher et se coupe (2.1).
- **Alpha haché** (Wyman et McGuire, I3D 2017, **source** : https://research.nvidia.com/labs/rtr/publication/wyman2017hashed ; diapositives GDC 2017 de NVIDIA) : au lieu d'un seuil fixe, un seuil par pixel tiré d'un hachage de la position ; le bruit est stable dans le temps et ne scintille pas plus que le test classique ; le suivi de 2019 (IEEE TVCG) analyse l'interaction avec le lissage temporel. **Brevet** : NVIDIA a déposé une demande sur « la génération de valeurs hachées stables dans le temps » appliquée au géométrie lointaine à alpha (**source** : fiche USPTO 10417813, étendue à examiner) ; **à confier au conseil** comme `etude-brevets-rendu.md`.
- **Notre ligne** (**inférence**) : le fondu entre niveaux se fait par **sélection stochastique à graine par instance et par grappe** (même idée que le semis emboîté de l'herbe), jamais par un mélange de deux dessins ; le fondu se paie en pixels écartés, pas en dessins doublés.

### 2.5 Vent hiérarchique : tronc, branches, feuilles

**Les méthodes**
- **Décalage de sommets hiérarchique** (Habel, Kusternig, Wimmer, « Physically Guided Animation of Trees », Eurographics 2009) : un seul programme de sommets plie l'arbre entier, jusqu'à des milliers de branches et des dizaines de milliers de feuilles « presque sans coût » (**source** : https://www.cg.tuwien.ac.at/research/publications/2009/Habel_09_PGT/). GPU Gems 3, chapitre 6 : mouvement du tronc par deux bruits (parallèle et perpendiculaire au vent), joints à angle phénoménologique (**source** : https://developer.nvidia.com/gpugems/gpugems3/part-i-geometry/chapter-6-gpu-generated-procedural-wind-animations-trees ; 2008). GPU Gems 3, chapitre 16 (Crysis) : un pliage principal de la plante entière plus un pliage de détail des feuilles ; touche et destruction (**source** : https://developer.nvidia.com/gpugems/GPUGems3/gpugems3_ch16.html ; 2008).
- **Pivots dans la couleur des sommets** (Unity, scène de démonstration de 2018, **source**) : trois techniques : pivot hiérarchique pour les arbres (tronc 0, branches de niveau A entre 0 et 1, branches de niveau B à 1, dans le canal vert), pivot unique pour l'herbe et les buissons, animation procédurale sinon ; une texture « flutter » donne les pivots des branches de géométrie dure ; le vent est piloté par le volume des sons de vent.
- **Os et peau sur GPU (Unreal 5.7 et après)** : le vent est simulé par une **hiérarchie d'os**, pas par décalage de sommets (WPO) ; raison écrite : le WPO oblige l'artiste à fixer un déplacement maximal « au pire cas », donc des bornes trop larges, du surdessin, et il oblige à répartir chaque matière en lots séparés ; avec la peau, les bornes viennent des matrices d'os. **100 000 os mis à jour en ≈ 0,1 ms de GPU** (**source** : doc « Nanite Foliage » ; matériel non indiqué). L'animation s'arrête sous une taille à l'écran (0,1 par défaut) ; les arbres lointains peuvent encore recevoir du vent. Le module de vent dynamique (expérimental) : groupes de simulation sur les os, **seulement un vent global, pas de simulation de champ proche, pas de collision avec joueurs ou objets**, données à importer depuis un fichier JSON ou un schéma USD (**source**, même page). Les assemblages ne se déforment pas (2.2).
- **Rafales** : Ghost of Tsushima emploie des « vorticles » (particules invisibles qui génèrent du vent, que d'autres systèmes échantillonnent) pour le vent de gameplay ; le jeu précise qu'il privilégie le volume sur la précision (**source** : Game Developer, couverture de la GDC 2021, 2021-07-23). Sony Santa Monica (God of War) : simulation de vent 3D variable dans l'espace, balancement d'arbres et de feuilles « sans os » (**source** : résumé de session GDC, https://gdcvault.com/play/1026036/Interactive-Wind-and-Vegetation-in). Une machine à états de rafale (montée en sigmoïde vers une cible aléatoire, maintien, descente) est lue dans le moteur d'arbres d'Unreal par la session web (**rapporté**, idée seulement).
- **Contrainte physique** : Pirk et coll., « Windy Trees », ACM TOG 2014 : réponse mécanique d'un modèle d'arbre en croissance au vent (contrainte, flexion, rupture) (**source** : https://www.cs.purdue.edu/cgvlab/www/resources/papers/Pirk-ACM_Trans_Graph-2014-Windy_Trees_Computing_Stress_Response_for_Developmental_Tree_Mod.pdf).
- **« À la Pixar »** : je n'ai trouvé **aucune source publique** sur un vent d'arbre de Pixar. Le seul document Pixar utile ici est l'élagage stochastique (2.3). **Non vérifié.**

**Ce qu'il faut retenir** (**inférence**) : (a) **os ou pivots** valent mieux que le décalage libre de sommets, pour les bornes de tri et la vitesse exacte du lissage temporel ; (b) trois niveaux (tronc, branche, feuille) suffisent, selon tous les moteurs ; (c) la fréquence de mise à jour **baisse avec la distance** (Epic coupe sous une taille à l'écran) ; (d) le vent est **celui du monde**, partagé avec l'herbe, les particules, l'audio (EX-14), alors que le vent dynamique d'Unreal n'a ni collision ni champ proche ; (e) les rafales sont un champ à l'horloge du monde, figé en pause, jamais à la cadence des images (leçon de l'herbe).

### 2.6 La lumière qui traverse les feuilles

- **Habel, Kusternig, Wimmer, « Physically Based Real-Time Translucency for Leaves », EGSR 2007** : une fonction de transport par pixel, développée sur la base directionnelle du moteur de Half-Life 2 (**source** : https://diglib.eg.org/items/e7e2b825-64f0-4059-adf9-1ad4a2f089aa). **Un brevet américain, US 7 589 723, « Real-time rendering of partially translucent objects »** existe (**source** : fiche Google Patents ; titulaire et lien avec ce papier **non vérifiés** `[à vérifier]` ; **à confier au conseil** avant tout usage).
- **Unity** : matière HDRP « Translucent », carte d'épaisseur et profil de diffusion, transmission directe sans diffusion sous la surface ; ses curseurs supplémentaires de transmission directe et indirecte « cassent les règles PBR » et ne sont pas livrés (**source** : blog de 2018).
- **Unreal** : « deux faces » et « sous-surface » dépréciés depuis 5.7 au profit de Substrate (**rapporté**, notes de la session web). Piège connu : le feuillage Nanite assombrit l'albédo selon le sens de la face (fil de forum, **rapporté**).
- **Trillion3D (web)** : une couche « mince » avec transmission `saturate((0,5 − N·L)/2,25) · D_GGX(0,36, saturate(−V·L))` et une ombre de transmission en `e^(−distance · densité)` ; elle convient aux feuilles (**rapporté** : notes de la session web ; formule lue dans le code web, non reprise comme valeur du natif).
- **Ce qu'on retient** (**inférence**) : le **minimum** est une transmission réelle, avec l'ombre de transmission, **par feuille** (épaisseur) ; le « mieux » est de lire l'**occlusion de canopée** (2.8) pour la face dans l'ombre des feuilles voisines, et de donner à la couleur de transmission une valeur par instance de pièce (2.2).

### 2.7 Ombres des feuillages denses et ombres virtuelles

- **Unity** (2018) : l'ombre de la petite végétation est coupée vers 15 m ; la végétation du petit format est coupée vers 25 m ; les cascades du soleil sont **une grande source d'appels de dessin** (**source**).
- **Unreal** : la doc du feuillage dit que la performance des ombres virtuelles « demande de couper l'animation au loin » ; sans cela le cache d'ombre se vide à chaque image. Un message de forum signale 8 à 11 ms de passe d'ombre avec des arbres procéduraux dont le cache s'invalide à chaque image (**rapporté**, une anecdote, voir l'étude de l'herbe 2.2).
- **Idée à reprendre** (étude de l'herbe 3.4) : couches d'ombre : dynamique près, **pose de repos figée** moyenne, ombre de contact au loin, invalidation **quantifiée** par puissances de 2 pour ne pas vaciller. Pour les arbres, la couche figée est **bien plus rentable** que pour l'herbe : une couronne est grosse, elle couvre beaucoup de pages (**inférence**).
- **Rayons dans les ombres du feuillage** : avec les micro-cartes d'opacité, voir 2.12.

### 2.8 Ombrage ambiant dans la couronne

- **Unity** : des « sondes d'occlusion » ajoutent une visibilité du ciel aux feuillages denses (**source**, blog de 2018).
- **Lumen / éclairage global d'Unreal** : bonne prise en compte des feuillages Nanite, mais lourd ; l'annonce de 5.8 présente un Lumen « Lite » jusqu'à deux fois plus rapide (**source** : message d'annonce 5.8, 2026-06-17, voir l'étude de l'herbe 2.2).
- **Proposition** (**inférence**) : une valeur d'**occlusion de ciel par grappe de feuilles**, calculée à la génération de l'arbre (ou rafraîchie par groupes), écrite comme un attribut, plus une **normale de couronne** (normale vers l'extérieur d'une sphère ou d'un ellipsoïde) pour éviter le bruit des normales de feuilles. La technique de normale-proxy est ancienne (**non vérifié** : pas de source trouvée pour cette étude).

### 2.9 Génération procédurale et variation

**Les méthodes**
- **Weber-Penn** (1995) : paramètres de tronc, branches récursives, feuilles. **Kuth et coll., « Real-Time GPU Tree Generation », HPG 2025** : implémentation en **graphes de travail** (D3D12) du modèle de Weber-Penn, qui envoie la géométrie directement au rastériseur ; autorat dans le moteur, niveau de détail continu propre à l'image, animation détaillée, détails saisonniers (fleurs, fruits, neige) ; **3,13 ms** pour générer les arbres uniques de la scène de test et les dessiner dans le G-buffer sur une AMD Radeon RX 7900 XTX (**source** : page de la bibliothèque EG, publiée 2025-06-20, DOI 10.2312/hpg.20251168, licence **CC BY 4.0 pour le papier** ; le PDF dépasse la limite de lecture, **texte non lu**, le chiffre vient de la page de résumé ; la licence d'un éventuel code est **non vérifiée**).
- **Colonisation d'espace** (Runions, Lane, Prusinkiewicz, 2007, Eurographics Workshop on Natural Phenomena) : l'arbre pousse vers des points d'attraction qui marquent l'espace libre, donc il **réagit à son environnement** (obstacles, voisins) ; limite connue : il faut repousser tout l'arbre quand l'environnement change (Pirk et coll., ACM TOG 2012) (**source** : https://www.algorithmicbotany.org/papers/colonization.egwnp2007.html ; https://cs.purdue.edu/homes/bbenes/papers/Pirk12ToG.pdf). Étendue pour le contrôle artistique (Patrick, Rege, Bailey, 2014).
- **Éditeur de végétation procédurale d'Unreal (PVE)** : graphe de nœuds ; Grower (simulation botanique : croissance, phototropisme, gravité, bifurcation, **auxine** qui règle la dominance apicale, **éthylène** qui règle où finit le feuillage) ; semis de graines ; Mesh Builder (rayon de branche par la règle de Léonard) ; palette et distribution de feuillage par conditions ; **Export** qui produit un asset de feuillage Nanite ou un maillage statique et **génère les données de vent** ; réglages « d'âge » par **cycles d'itération**, pas par années ; les assets de 5.7 **ne s'ouvrent pas** en 5.8 ; le module est expérimental et « des changements d'architecture substantiels peuvent survenir entre versions » (**source** : doc PVE 5.8, ouverte le 2026-12-15). Annonce 5.8 : « végétation biologiquement exacte, prête pour Nanite, qui réagit au vent » (**source** : message d'annonce, 2026-06-17).
- **Variation** (Epic) : une graine donne plusieurs plantes ; orientation aléatoire ; emplacements de feuillage « nuls » pour créer du vide (**source**, doc PVE).

**Ce qui manque à Epic** (**inférence**, d'après la doc PVE) : aucun lien entre l'**âge** et une **taille réelle** (« cycles, pas années » ; aucune table d'espèce) ; aucun contrôle statistique de la **variation d'un peuplement**. C'est là qu'on peut faire mieux (partie 2, 3.6).

### 2.10 Collisions, interaction, destruction

- **Unreal** : le vent dynamique n'a **pas de collision avec les joueurs ni les objets** (**source**, doc) ; la spec confirme qu'aucune interaction native n'existe pour l'herbe (TVG-F20) ; des greffons du marché ajoutent l'abattage d'arbres procéduraux (**rapporté** : fiche de forum Fab d'un tiers, hors moteur).
- **CryEngine** : arbres cassables par booléen au point d'impact, morceaux de feuillage rattachés aux pièces cassées ; flexion au toucher par une corde simple dans un volume proxy (**source** : pages de doc CRYENGINE 5 « Vegetation 05 Trees (Breakable) » et « Touch Bending », anciennes).
- **Recherche** : Li et coll., SIGGRAPH 2025, rupture de branches en temps réel par représentation à brins et tiges de Cosserat ; des simulations à courte échelle de temps rendent des ruptures par flexion, torsion et rupture (**source** : https://cs.purdue.edu/homes/bbenes/papers/Li25Sigg.pdf, résumé ; **coût temps réel non lu**).
- **Horizon Forbidden West** : les équipes voulaient que toute la végétation réagisse aux personnages mais le budget l'a limité au vent (**rapporté** : discussion de fans, non vérifié).
- **Retenu** (**inférence**) : le **champ de déformation partagé avec l'herbe** pour les buissons et les branches basses ; un arbre se coupe en **sous-squelette** (le tronc au sol devient un corps rigide, souche gardée) ; la rupture fine de branches est **hors de la première version**, à étudier après P6e.

### 2.11 Saisons et couleur

- **SpeedTree** : une valeur globale de saison de 0 à 1, une courbe, chaque feuille mélange sa texture de printemps et d'automne avec une variation par feuille ; **pas de chute de feuilles** dans ce mécanisme (**source** : https://docs.speedtree.com/doku.php?id=season).
- **Recherche** : Braitmaier, Diepstraten, Ertl (2004) font changer la couleur par la loi d'éclairage ; des travaux plus récents partent de la concentration de **trois pigments** (chlorophylle, caroténoïdes, anthocyanes) et font varier le calendrier entre forêt, arbre et feuille (**source** : résumés de recherche, lecture non rouverte). Pratique de production : certains échangent des jeux de textures plutôt que de calculer dans le shader pour éviter du surdessin (**rapporté**, page d'un artiste).
- **Retenu** (**inférence**) : un **réglage de saison global** (et un décalage par espèce et par instance), une couleur de feuille décrite par pigments (deux ou trois valeurs), la chute des feuilles par **retrait de pièces d'assemblage** (une feuille retirée est une instance de moins, donc un coût qui baisse en automne). Interagit avec le vent (feuilles mortes) et la lumière (transmission change avec la couleur).

### 2.12 Rayons dans un feuillage animé (cinéma, et rendu hybride)

- **NVIDIA RTX Mega Geometry, système de feuillage** : annoncé en aperçu à la GDC 2026 (billet du 2026-03-10), il utilise des **structures de haut niveau partitionnées** (on ne reconstruit que les partitions qui changent) pour instancier et mettre à jour de grandes parties d'une scène à chaque image, afin de tracer des chemins de lumière dans des environnements denses de « millions d'éléments de feuillage animés de façon unique » ; aucun chiffre de ms, de GPU ou d'instances ; **pas de date de disponibilité** (**source** : https://developer.nvidia.com/blog/nvidia-rtx-innovations-are-powering-the-next-era-of-game-development). Un studio annonce l'adopter. Le **jeu Alan Wake 2** montre 5 à 20 % d'images en plus et 300 Mo de VRAM en moins avec la géométrie par grappes (pas du feuillage ; **source** : même billet).
- **Microsoft DXR, grappes et TLAS partitionnée** : aperçu public du **2026-10-28** (Agility SDK 1.722.0-preview, modèle de shader 6.10 en aperçu) ; une grappe contient jusqu'à **256 triangles et 256 sommets** ; échantillon de forêt : **plus de 60 millions de plantes sur 25 km²**, en temps réel avec grappes et TLAS partitionnée, **sans image par seconde ni GPU publiés** pour cet échantillon (**source** : https://devblogs.microsoft.com/directx/clas-ptlas-preview/). Pilotes disponibles chez NVIDIA (toutes les RTX), AMD (Radeon RX 9000) et Intel (Arc B et Core Ultra série 2 et 3) ; Qualcomm visé au premier ou deuxième trimestre 2027 (**source**, même billet). Équivalent Vulkan chez NVIDIA : `VK_NV_partitioned_acceleration_structure` (**rapporté** : résultat de recherche, spécification non ouverte).
- **Micro-cartes d'opacité (OMM)** : `VK_EXT_opacity_micromap`, promue en `VK_KHR_opacity_micromap` ; **le gain publié sur de la végétation à test alpha : la passe de traçage passe de 7,90 à 3,58 ms sur une NVIDIA RTX 5080, soit −55 % de temps GPU pour les deux passes concernées** (jeu d'Indiana Jones en tracé de chemins, **source** : blog NVIDIA « Path tracing optimizations in Indiana Jones : opacity micromaps and compaction of dynamic BLASes ») ; **jusqu'à 31 % sur un GPU Arm Mali G2** (**source** : blog Arm, scène unique ; « jusqu'à » n'est pas un chiffre typique). La version promue change l'interface (micro-cartes désactivées par défaut avec « ray query »). Aucune mesure indépendante entre fabricants trouvée.
- **Pour le cinéma hors temps réel** : la forêt se stocke en **instances imbriquées** (USD `PointInstancer`) et non en copies ; piège : un chemin de rendu qui **aplatit** les instances en copies perd la mémoire gagnée (**source** : docs OpenUSD de NVIDIA ; fil AOUSD, voir 2.2).
- **Pour nous** (**inférence**) : le mode cinéma garde le même générateur et ajoute le tracé de rayons sur grappes avec TLAS partitionnée ; **le chemin de base du temps réel ne dépend pas des rayons**. Sur la machine de mesure (Metal, Apple8), les rayons matériels ne sont pas supposés (**non vérifié** : les fonctions de rayons d'Apple sur M2 Max ne sont pas relues ici) ; aucune fonction n'est supprimée pour autant (DEC-142).

### 2.13 Anti-crénelage et lissage temporel : le piège principal des arbres aussi

- Le feuillage fin scintille sous le lissage temporel et sous les agrandisseurs d'image (DLSS, FSR, XeSS). Unreal allume une détection de « géométrie fine » du lissage temporel quand le feuillage Nanite est actif (**rapporté**, 2.3). Des vecteurs de mouvement exacts d'un feuillage animé par os sont nécessaires : le décalage de sommets (WPO) les rend difficiles, la peau d'os les connaît (**inférence**, cohérent avec la doc d'Epic sur les bornes).
- Notre ligne : **vecteurs de mouvement exacts** (l'état d'os de l'image précédente est conservé : leçon de l'herbe), masque « géométrie fine », alpha haché sur le seul repli (2.4), voxels avec **normale tirée par pixel et lissée par le lissage temporel** (le bruit existe : à mesurer sous les trois agrandisseurs).

### 2.14 Les chiffres publiés et ce qu'ils ne prouvent pas

| Chiffre | Source | Ce qu'il prouve | Ce qu'il ne prouve pas |
|---|---|---|---|
| 100 000 os en ≈ 0,1 ms | doc Epic, matériel non nommé | le coût du vent par os est faible | aucun coût de dessin, d'ombre, de tri |
| 500 000 instances, 1 à 10 M de polygones par arbre, 60 images/s sur PS5 de base avec rayons | doc et presse (2025) | ordre de grandeur de ce qu'un moteur à grappes tient sur console | matériel non détaillé, scène unique, le studio dit « non représentatif » |
| 3 500 Mo → 29 Mo (disque), 36 → 2,7 Mo (flux) | doc Epic | gain de l'assemblage sur un arbre extrême | la qualité perdue, le coût du tri |
| 3,13 ms pour générer et dessiner les arbres uniques | HPG 2025, RX 7900 XTX | la génération sur GPU tient en quelques ms | nombre d'arbres, résolution, vent, ombres |
| 7,90 → 3,58 ms (rayons, OMM) | NVIDIA, RTX 5080 | l'OMM divise par 2 le coût d'un alpha en rayons | n'est pas du temps réel sans rayons |
| > 1 million d'éléments → ≈ 60 000 dessinés | Sucker Punch, 2025 | un tri GPU réduit un monde à quelques dizaines de milliers | pas de ms |
| 60 M de plantes sur 25 km² | Microsoft, 2026-10 | l'ordre de grandeur d'un échantillon à rayons | ni fps ni GPU |

**Aucun chiffre complet « arbres dessinés par image, ms, matériel » n'est publié.** Les cibles de la partie 4 sont des **déductions** à mesurer.

### 2.15 Taille réaliste : ce que dit la botanique

**Valeurs d'espèces (ordres de grandeur, avec leur source)**

| Espèce | Hauteur adulte courante | Maximum cité | Diamètre du tronc | Durée de vie | Source |
|---|---|---|---|---|---|
| Hêtre commun (*Fagus sylvatica*) | 25 à 35 m en forêt ; ≈ 20 m isolé (couronne plus large) | 50 m | jusqu'à 1,5 m (max 3 m) | ≈ 300 ans (500 observés) | Wikipédia (anglais), page ouverte le 2026-12-15 |
| Épicéa commun (*Picea abies*) | 35 à 55 m | 62,71 m (Slovénie) | 1 à 1,5 m | 532 ans (arbre daté) | idem |
| Pin sylvestre (*Pinus sylvestris*) | ≈ 35 m, 1 m de diamètre ; > 45 m et 1,7 m sur sites très productifs | 46,6 m (Estonie) | ≈ 1 m | 150 à 300 ans (max 760) | idem |
| Chêne pédonculé (*Quercus robur*) | « jusqu'à 20 m » (Wikipédia) ; 20 à 40 m (RHS) ; 25 à 30 (40) m (pépiniériste) : **les sources divergent** | 40 m | pas donné (circonférence parfois > 10 m) | souvent > 500 ans | Wikipédia ; fiches RHS et d'un pépiniériste |
| Séquoia côtier | — | 116,22 m (record) | — | — | Wikipédia « List of tallest trees » |
| Douglas | — | 99,5 m | — | — | idem |

Ces valeurs sont des **repères**, pas un jeu de données : leur provenance est une encyclopédie ouverte, **à remplacer par des relevés forestiers** (inventaires nationaux, tables d'allométrie régionales) au design. Les sources qui divergent (chêne) disent que **la taille dépend du site et du peuplement**.

**Les lois qui lient les dimensions (source)**
- **Jucker et coll. (Global Change Biology 23, 2017, 108 753 arbres dont 2 395 récoltés pour la biomasse)** : le diamètre du tronc se déduit de la hauteur H (m) et du diamètre de couronne CD (m) : `D ≈ 0,557 × (H × CD)^0,809 × exp(0,0562/2)` (cm) ; **erreur quadratique moyenne 9,7 cm** avec une équation mondiale (coefficient de variation moyen 43,3 %), **8,1 cm** (35,8 %) en séparant angiospermes et gymnospermes ; écart-type sur l'échelle logarithmique 0,45 puis 0,35 ; les gains les plus nets pour les angiospermes des forêts boréales et tempérées de conifères (**source** : https://pmc.ncbi.nlm.nih.gov/articles/PMC6849852/, texte ouvert, **les 10 derniers % non lus**, les tableaux par région en annexe **non lus**).
- **Hauteur selon le diamètre (Chapman-Richards)** : la forme de référence des inventaires forestiers ; les meilleures versions ajoutent des variables de **peuplement** (hauteur dominante comme substitut d'âge et de qualité de site ; indice de compétition ; indice de site climatique) et des **modèles mixtes** (**source** : résumés de travaux d'Indiana, de la région acadienne et de la côte Pacifique ; Jenkins et coll. 2003 pour les États-Unis ; coefficients **non lus**).
- **Distribution des diamètres d'un peuplement** : la loi de Weibull modélise bien un peuplement équienne unimodal ; ses paramètres se déduisent du diamètre moyen et du coefficient de variation ; ce coefficient **baisse quand le diamètre moyen monte** (26 % et 16 % à 28 cm pour des tilleuls plantés peu ou très serrés) (**source** : résumés de recherche, lecture non rouverte ; à valider pour d'autres espèces).
- **Disposition des arbres** : la fonction K de Ripley teste l'écart à un semis de Poisson ; les peuplements réels sont tantôt agrégés (hêtre, bouleau), tantôt aléatoires, tantôt réguliers après éclaircie naturelle (**source** : résumés de travaux danois, finlandais, brésiliens ; **aucune source trouvée** sur la génération de forêts virtuelles par ces lois).

**Ce que cela implique** (**inférence**) : une forêt crédible n'est pas « un arbre de taille fixe, dupliqué avec un facteur d'échelle aléatoire ». Elle est un **tirage dans une distribution** (par espèce, par âge, par site) qui respecte (1) les **rapports** hauteur–diamètre–couronne dans l'enveloppe de Jucker, (2) une **dispersion** réaliste (coefficient de variation de l'ordre de 20 à 40 % sur les diamètres d'un peuplement mûr : ordre de grandeur de la littérature citée, **à étalonner**), et (3) une **disposition spatiale** qui n'est pas uniforme. Voir 3.6 pour la méthode et le contrôle.

### 2.16 Les dix techniques qui comptent le plus

1. **Feuillage en géométrie opaque par grappes**, sans test alpha au dessin (2.1).
2. **Assemblage à deux couches** et pièces partagées : la mémoire est le premier mur (2.2).
3. **Vent par hiérarchie d'os ou de pivots**, à fréquence décroissante, champ de monde unique (2.5).
4. **Lointain continu** : grappes simplifiées → voxels → fusion, élagage stochastique (2.3).
5. **Tri GPU à deux niveaux** (cellule puis arbre puis grappe), sans parcours processeur (2.1, TVG-F4).
6. **Vecteurs de mouvement exacts et masque de géométrie fine** pour le lissage temporel (2.13).
7. **Transmission et ombre de transmission par feuille**, plus occlusion de canopée (2.6, 2.8).
8. **Ombres en couches** dont une pose de repos figée, invalidation quantifiée (2.7).
9. **Génération paramétrique sur graine**, âge réel et peuplement statistique : la taille réaliste (2.9, 2.15).
10. **Cinéma par grappes, TLAS partitionnée et micro-cartes d'opacité**, instances imbriquées (2.12).

### 2.17 Où Unreal est faible (à dépasser) et ce qu'il fait bien (le minimum)

**Faible** (**source**, docs 2026-12-15, sauf mention) :
- Le feuillage Nanite est **expérimental, éteint par défaut** ; les propriétés de voxels « changeront » ; les assets du PVE de 5.7 ne s'ouvrent pas en 5.8 ; les ombres par rayons des arbres voxélisés ont échoué en 5.7 (**rapporté**).
- **Assemblages à une seule couche**, pièces non déformables, pas de partage entre assemblages, pas de valeur par instance de pièce dans les matières.
- **Vent global seulement, sans collision ni champ proche** ; données de vent importées d'un JSON.
- Arbre de grappes parcouru **sur le processeur** pour le feuillage ordinaire (TVG-F4), un composant par type et par cellule (TVG-F5), données d'édition d'une centaine d'octets par instance (TVG-F6).
- Pas de lien entre âge et taille réelle ; **les « cycles » du Grower ne sont pas des années**.
- Vent par décalage de sommets sur les arbres ordinaires : ombres invalidées en continu (TVG-F8).

**Bon, donc le minimum à égaler** (**source**) : voxels sans carte ni niveau à la main ; assemblages avec 29 Mo pour un arbre de 41 millions de triangles ; os mis à jour à 0,1 ms pour 100 000 os ; fondu stochastique ; mise à l'échelle de densité par qualité ; une chaîne de création complète (graphe, export, vent).
