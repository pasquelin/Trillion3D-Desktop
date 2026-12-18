# Étude de recherche : terrain et végétation — mise à jour du 2026-12-18, partie 1/3 : le terrain

Index : [etude-herbe.md](007-etudes-etude-herbe.md) · [etude-arbres.md](002-etudes-etude-arbres.md) · suite : [018 végétation](018-etudes-etude-terrain-vegetation-vegetation-2024-2026.md), [019 réponses aux questions, brevets, non vérifié](019-etudes-etude-terrain-vegetation-questions-brevets-et-non-verifie.md).

Date : 2026-12-18. Agent : recherche (DEC-140, DEC-313, DEC-323). Chantier : P6 (terrain et végétation), avec P3 (rendu, ombres : spec 024), P4 (chargement : spec 017), P5 (physique : spec 027), P10 (géométrie dense : spec 014, textures virtuelles : spec 031).
Spec couverte : `001-etude-reference.md` (lue, y compris la section 14). Cette étude ne refait ni l'herbe ni les arbres : elle les met à jour en partie 2 (fichier 018) et traite ici ce que les études 002 à 012 ne couvraient pas, le **terrain**.

Marques : **source** (page, diapositive ou brevet ouvert et lu pendant cette étude, avec sa date), **rapporté** (dit par un résumé ou un article de tiers, source d'origine non relue), **inférence** (mon calcul ou mon raisonnement), **non prouvé** (cherché, rien trouvé), **non vérifié** (cherché, page inaccessible ou texte non lu). Aucun chiffre n'est une mesure de notre moteur. Règle de vie privée tenue : toutes les requêtes ont porté sur le sujet technique seul.

« L'app de référence » désigne le moteur étudié dans 001. Ses noms ne sont pas repris (DEC-071).

## 1. Ce que le mainteneur a décidé, et ce que cette étude tranche

| Décision | Effet sur le terrain et la végétation |
|---|---|
| DEC-299 | Champ de vent commun ; herbe générée sur GPU ; terrain modifiable pendant le jeu ; arbres posés qui suivent le sol retouché dans l'éditeur. |
| DEC-298 | Une seule physique en double précision (DEC-330 : 32 bits dans la cellule, 64 bits pour placer les cellules) ; chargement de régions en fond ; cinq sortes de versions lointaines. |
| DEC-302 | Un seul découpage du monde pour tous les usages. |
| DEC-332 | Jamais de technique brevetée ; on s'en inspire pour faire mieux par une autre voie. |
| DEC-334 | Météo locale dans le ciel de P3 ; textures virtuelles. |
| DEC-141, DEC-148 | Aucune machine n'est une référence ; chaque système monte avec le matériel. |
| DEC-313 | Chaque algorithme cite son état de l'art vérifié. |

Déjà retenu dans `docs/regles/03-techniques-de-pointe/04-grands-mondes-t-mon.md` : T-MON-7 (génération en deux étages), T-MON-8 (détail sur GPU), T-MON-10 (relief par tuile de cellule, maillage déduit par le GPU), T-MON-13 (champ de vent unique) et T-RND-39 (ombre lointaine par champ de hauteur). Cette étude **confirme** ces lignes par des preuves publiées et **précise** ce qui reste ouvert. Elle ne les refait pas.

Question que l'étude tranche : pour chaque question ouverte Q-1 à Q-4 et Q-7 à Q-15 de la section 14 de 001, quelle option a les meilleures preuves publiées ? Les réponses sont en partie 3 (fichier 019). Ce fichier donne les preuves du terrain.

## 2. L'état de l'art du terrain, technique par technique

### 2.1 Les trois façons de choisir le maillage du relief

**Ce que c'est.** Un relief est une grille de hauteurs. Le moteur doit choisir, à chaque image, combien de triangles dessiner à chaque distance, sans fissure.

**A. Quadtree décidé sur GPU, tuile par tuile.** Un quadtree est un arbre où chaque carré se coupe en quatre.
- Far Cry 5 (Ubisoft, GDC 2018, diapositives : texte extrait et lu en grande partie, **source**) : monde de 10 km sur 10 km, relief écrit au demi-mètre, racine du quadtree de 2 km, secteurs de 64 m (160 sur 160), six niveaux, environ 500 tuiles en mémoire sur des dizaines de milliers sur le disque. Chaque nœud porte une carte de hauteurs R16_UNORM de 129 sur 129, une carte de normales BC3 de 132 sur 132 et une carte de couleur BC1 de 132 sur 132. Le parcours du quadtree, le culling (champ de vision, tampon d'occlusion, faces arrière) et le raccord entre niveaux tournent sur GPU. Coût du traitement GPU sans le dessin : environ 0,1 ms par image, « presque gratuit » en calcul asynchrone (la diapositive le dit ainsi). Budget cible du terrain plein écran : environ 2 ms GPU. Le matériel n'est pas nommé dans les diapositives lues : le chiffre ne vaut que comme cible de studio. Le jeu garde une structure CPU séparée pour les requêtes de hauteur et de matière.
- Call of Duty (Activision, SIGGRAPH « Advances in Real-Time Rendering » 2023, diapositives et notes : texte extrait, lu en partie, **source**) : un quadtree de patchs ; aux feuilles, des sommets procéduraux sur une grille régulière ; aux branches, une maille simplifiée qui ne stocke que X et Y (la hauteur Z est relue dans la carte), avec fondu des sommets vers le parent. Terrain au plus de 16,8 km sur 16,8 km, secteurs de 64 m. Un masque de découpe de 1 bit par sommet fait les trous (huit sommets par octet).
- Ghost of Tsushima (Sucker Punch, GDC 2021, diapositives « streaming » lues, **source**) : tuiles de 200 m, budget de « 6M » par tuile (unité non écrite, lue comme 6 Mo : inférence ; environ 1 300 tuiles), cartes de 513 sur 513 (environ 0,4 m par texel), culling du terrain par triangle et occlusion avec la profondeur de l'image précédente (CPU et GPU).

**B. Clipmaps de géométrie.** Des grilles régulières emboîtées autour de la caméra, chacune deux fois plus grossière que l'intérieure (Losasso et Hoppe, SIGGRAPH 2004 ; version GPU : GPU Gems 2, chapitre 2). Avec n = 255, les triangles font environ 5 pixels de large en 1024 sur 768 (**source**, GPU Gems 2).
- **Brevet** : US 7,436,405 B2 (Microsoft, « Terrain rendering using nested regular grids »). Revendication 1 lue : grilles régulières emboîtées, zones de transition de largeur w = min(n/10, min_width), mélange z' = (1 − α)z + αz_c, morphing dans un vertex shader. La page de l'office la donne **« Expired - Lifetime », expiration ajustée 2024-09-27** (**source**, Google Patents ; ce statut est une supposition de la page, pas une conclusion juridique). Inférence : la technique est libre depuis cette date. Le conseil le confirme (019, section 2).
- Un jeu de production a employé une variante : un clipmap guidé par l'erreur verticale, tiré d'une conférence GDC sur le paysage d'un moteur de jeu de rôle (année non relue ; **rapporté** par un dépôt public qui cite la conférence ; conférence non lue).

**C. Variantes récentes.**
- UDLOD et « chunked clipmap » (Kühnert, mémoire de licence 2022 ; mémoire de master 2025, CC BY 4.0) : le quadtree est divisé en petites tuiles sur GPU, dessinées par un seul appel indirect et fondues dans le vertex shader ; les données vivent dans un clipmap en morceaux qui donne un accès en temps constant, un repli gracieux si une tuile manque, et le filtrage trilinéaire et anisotrope. Démontré sur la Saxe entière à 1 m (**source** : dépôt public et mémoires). Code **MIT ou Apache-2.0** (deux licences au choix, **source** : pages du dépôt d'origine et de sa reprise de 2026-04-29) : licences de la liste blanche, mais le code est lié au moteur Bevy. On le lit comme référence.
- Maillage par mesh shaders : une communication SIGGRAPH 2020, un mémoire de master (2022) et un mémoire de licence (2025-01-27, terrain SRTM sous Vulkan) existent. **Aucune mesure publiée ne montre qu'ils battent calcul + dessin indirect sur un terrain** (**non prouvé** : recherche ; rien de lisible). Le mémoire de 2022 conclut que le gain d'un arbre binaire concurrent « reste limité en pratique » (**rapporté**, résumé).
- Un billet d'un laboratoire inconnu (2025-10-20) annonce 0,4 ms au lieu de 8,4 ms pour le choix des niveaux (RTX 4070, WebGPU). L'auteur et la méthode ne sont pas vérifiables : **écarté**, aucun usage.

**Ce que fait l'app de référence** (001, flux B, TVG-F1, TVG-F22) : niveaux de détail recalculés et envoyés à chaque image même scène immobile ; culling GPU seulement sur le champ de vision, souvent éteint avec les ombres virtuelles ; un maillage cuit de la géométrie virtualisée, éteint par défaut.

**Comment battre l'app de référence** (**inférence**, appuyée par les sources ci-dessus) :
1. Choisir les tuiles sur GPU avec occlusion par la pyramide de profondeur : FC5 le fait, l'app de référence ne le fait pas (TVG-F22).
2. Ne rien refaire scène immobile : le choix de tuiles ne tourne que si la caméra ou le relief change (D16, EX-3).
3. Garder une copie de hauteur lisible par le processeur à part, pour la physique (FC5 et Tsushima le font aussi : 32 bits côté physique).
4. Ne pas imposer de taille de composant : FC5 emploie 129 échantillons par nœud, une taille de la forme 2^n + 1 choisie pour ses niveaux, pas une contrainte de tuile de jeu (001, section 12).
5. Mesurer clipmap contre quadtree avant de figer (banc déjà prévu : `prep-monde-terrain`, T-MON-10).

### 2.2 Précision et stockage de la hauteur

**Faits.**
- FC5 : R16_UNORM par tuile (**source**). Tsushima : 2 octets par texel pour la hauteur et 4 octets pour la copie de physique ; la diapositive dit « attention à la précision à 8 km » (**source**).
- Horizon : hauteur 16 bits à 0,5 m par texel (déjà dans 001, EX-36 ; diapositives relues).
- Jolt (le moteur de physique choisi) range un champ de hauteurs en 16 bits **avec une plage par bloc** (« schéma de compression variable », **source** : code et commentaire de l'auteur, dépôt public, relu le 2026-12-18).
- L'app de référence : 16 bits sur une plage fixe de ±256 m, pas vertical de 0,78 cm à l'échelle de création (001, section 7, TVG-F11).

**Calcul** (**inférence**, arithmétique) : 16 bits donnent 65 535 pas. Sur 1 000 m de dénivelé dans une même tuile, le pas vaut 1,5 cm. Sur 8 km, il vaut 12 cm. **La plage par tuile rend la précision indépendante de la taille du monde.** Une tuile qui couvre 200 m de relief calme a un pas de 0,3 cm.

**Combinaison recommandée** : 16 bits normalisés par tuile, avec un décalage et une échelle par tuile ; une copie 32 bits pour la physique (DEC-330 : 32 bits dans la cellule) ; les retouches en deltas séparés (2.5). Pari à mesurer : une plage par tuile coûte un raccord de bords à surveiller (la hauteur de deux tuiles voisines doit se décoder à la même valeur au bord : essai par paire de niveaux, EX-2).

**Compression sur disque.** Le format LERC d'Esri (Apache-2.0 pour le code) donne de bons chiffres sur des hauteurs : facteur 3 à 8 par rapport à la compression générique à 1 cm de tolérance, 8 à 20 à 50 cm (**source** : document d'Esri, 2016). Mais **LERC est breveté** et Esri a publié le brevet pour « le SIG, la cartographie terrestre et extra-terrestre et les sciences de la Terre » (**source** : note NASA Earthdata, 2016-02-09 ; document Esri) : un moteur de jeu n'est pas dans ce champ. **Écarté** (DEC-332). Autre voie (**inférence**) : quantifier par bloc (minimum du bloc, bits nécessaires), le principe même de la plage par bloc de Jolt, puis une compression générique de la couche des fichiers (spec 017). La quantification par blocs est un principe général sans brevet connu : à faire relire par le conseil (019, section 2).

### 2.3 Les couches de matière du sol (Q-3)

**Le problème.** Chaque couche peinte coûte une lecture de poids et plusieurs lectures de matière par pixel. L'app de référence n'a pas de plafond de couches dans le code, mais son coût de pixel grandit avec elles (001, CL-4 et section 10).

**Ce que font les jeux** :
- Call of Duty (**source**, Advances 2023) : l'ancien système avait un masque alpha par couche, 32 couches au plus, « une énorme quantité de mémoire » et un coût de pixel imprévisible (aucune règle n'empêchait 32 couches sur un pixel). Black Ops Cold War a remplacé les masques par « une matière par sommet » (OMPV) : une carte d'indices (un octet par pixel) et une carte de couleur BC1 qui teinte la couche. Le terrain est ensuite fondu dans une texture virtuelle adaptative (AVT, Ubisoft, GDC 2015) : 10 pixels par cm, secteurs de 64 m, chaque secteur gérant une image virtuelle dont la taille suit la distance de la caméra.
- Far Cry 5 (**source**) : une carte de poids de 8 bits est en fait une carte d'**identifiants de matière** ; palette de 256 matières, environ 150 utilisées ; chaque matière pointe vers trois tableaux de textures PBR ; budget de 32 textures par biome. Le fondu lit **quatre** échantillons voisins et mélange par hauteur ; le résultat est mis en cache dans une texture virtuelle (échantillon final : 4 lectures de texture). Les falaises emploient une projection triplanaire où la projection Z est remplacée par la texture virtuelle. Les routes et décalques se composent dans la même texture virtuelle.
- Ghost of Tsushima (**source**) : par texel, 5 octets de fonds de textures (RGBA8 plus un octet), 1 octet de biome, 1,5 octet d'herbe, 1 octet d'humidité, 2 à 3 octets d'écoulement d'eau ; lecture de matière « depuis la texture virtuelle » pour le son et les effets.
- Unity 6 (documentation, **source**) : le shader « CHNOS array dither » fait 6 lectures pour 4 couches contre 13 pour le shader simple. Un test de tiers sur 6 couches (blog, 2024-07-29, **rapporté**, matériel : portable Radeon Pro 460, console PS4, Adreno 630) donne 5,186 ms contre 3,632 ms pour la passe opaque et 60 % de mémoire de texture en moins en matière compacte.

**Ce que cela prouve** (**inférence**) : trois grands studios (Ubisoft, Activision, Sucker Punch) convergent vers la même solution : **une carte d'indices + une texture virtuelle** qui compose le mélange une fois, au chargement de la tuile, et le met en cache. Le coût de pixel devient presque constant. Les masques par couche n'ont plus cours.

**Limite connue** : un indice par pixel donne une transition raide. La parade publiée est de lire plusieurs échantillons voisins avec mélange par hauteur (FC5) ou de stocker deux indices et un poids (indice A, indice B, poids ; blog d'un projet de tiers, 2024-10-05, **rapporté**). Un tableau d'indices sur 8 bits permet 256 matières ; passer à 16 bits lève la limite (**inférence**).

**Comment battre l'app de référence** : un coût de pixel indépendant du nombre de couches, une mémoire qui suit la carte d'indices et non quatre couches par texture, aucune permutation de shader selon les couches (EX-9). La texture virtuelle relève de la spec 031 : on n'y revient pas.

### 2.4 Le terrain, la lumière et les ombres (Q-4)

La spec 024 traite les ombres et le ciel ; la spec 022, la lumière indirecte. On ne refait pas leur étude. On relève seulement ce qui concerne le sol.

- **Le terrain entre dans la scène de rayons comme le reste.** Ghost of Yōtei (GDC 2026, diapositives d'E. Wohllaib, **source**) : le BVH contient tous les personnages, les tissus animés, le terrain et la plupart des éléments statiques ; seuls les niveaux de détail de plus de 20 m y entrent ; l'herbe n'y est pas : la couleur du sol sous l'herbe vient d'**images d'imposteur de l'herbe cuites dans la texture du terrain**. Assassin's Creed Shadows (SIGGRAPH 2025, **source**) : le terrain y est découpé en patchs avec ses propres atlas de textures dans l'espace du monde, mis à jour autour de la caméra à chaque image.
- **Ombres lointaines par champ de hauteur.** Horizon Forbidden West combine cartes d'ombre en cascade et ombres de carte de hauteur (article d'un magazine japonais, 2022-07-15, **rapporté**, un terme technique mal rendu : **non vérifié**). Horizon mapping : Timonen, 2010, horizon exact par azimut en temps linéaire, 23 images/s sur 1024² avec 64 directions et un GTX 280 (**source**). HPG 2025 : « Fast Planetary Shadows using Fourier-Compressed Horizon Maps » (DLR) : horizon par pixel codé en série de Fourier tronquée dans une pyramide multi-résolution, une texture 4 canaux 32 bits, ombres douces en une seule passe, plus précis qu'un horizon classique à mémoire égale (**source** : résumé et diapositives). Le dépôt Bevy de 2026 expose aussi des « ombres de champ de hauteur que les autres matières lisent » (**source**).
- **Brevet à éviter** : US 12,263,404 B2 (Take-Two, délivré 2025-04-01). Revendication 1 lue : une carte de texture qui garde la lumière réfléchie de la scène vue d'en haut (un triplet RVB par texel), une carte de profondeur de même résolution qui garde la hauteur du terrain, une lumière rebondie par pixel déterminée à partir du sol, et l'échantillonnage de cette carte. Les revendications 2 à 4 ajoutent la caméra au-dessus qui regarde vers le bas, un flou et la normale pliée vers le plan du sol. DEC-332 le retient déjà. **Autre voie** (**inférence**) : la lumière rebondie du sol vient du système de lumière indirecte de la spec 022, où le sol est une surface comme une autre ; jamais d'une carte du sol vue d'en haut qu'on relit par pixel.

**Comment battre l'app de référence** : l'app de référence dessine le terrain comme une géométrie classique ou comme un maillage cuit, et son terrain en grille fixe sert à cinq usages (TVG-F17). Nous gardons **une seule représentation** pour le rendu, les rayons, les ombres virtuelles et l'eau ; le sol lointain prend un champ de hauteur d'horizon quand les cartes d'ombre ne portent plus. Renvoi : 024 (T-RND-39), 022.

### 2.5 Terrain modifiable pendant le jeu (Q-11, Q-15)

**Ce que fait l'app de référence** : rien à l'exécution (TVG-F18, CL-14).

**Faits publiés.**
- **Collision.** Jolt expose `HeightFieldShape::GetHeights` et `SetHeights` pour changer un rectangle de hauteurs sans nouvelle allocation (hors allocateur temporaire) (commentaire de l'auteur, 2025-06-25, **source**). Contraintes lues dans l'en-tête et les tests (**source**) : la zone doit être alignée sur la taille de bloc ; les blocs voisins sont recompressés avec une petite perte de précision ; **les requêtes en parallèle créent une course de données**. Le conseil de l'auteur : cloner la forme et la remplacer par `SetShape` ; une requête en cours garde l'ancienne forme en vie. Après le changement, il faut prévenir le corps (`NotifyShapeChanged`) et réveiller les corps de la zone (**source** : test d'exemple du dépôt). Les versions récentes corrigent des erreurs d'arbre de plages quand le nombre de blocs n'est pas une puissance de deux (**source** : notes de version).
- **Cratères sans stocker de relief.** SBGames 2024 (Brésil, 2024-09-30) : on range chaque cratère comme quelques variables dans une **table de hachage sur GPU** ; la déformation se calcule par un compute shader à chaque chargement d'un bloc de hauteurs ; on déforme ainsi le terrain très loin sans charger de grandes cartes (**source** : résumé de l'article ; chiffres non lus).
- **Éditer sans toucher la source.** Microsoft Flight Simulator (Asobo, GDC 2022, diapositives lues, **source**) : « l'édition doit rester compatible avec les futures mises à jour du relief, donc on n'édite jamais les données d'origine » ; l'éditeur écrit des données vectorielles (points, rectangles, polygones avec hauteur et rayon d'influence), on en tire un champ de distance, puis une fusion finale avec le relief.
- **Traces et neige.** Ghost of Yōtei : tessellation et tampon de déplacement pour la neige profonde (blog PlayStation 2025-10-23 et entretien Digital Foundry 2025-10-29, **source**). Red Dead Redemption 2 : déformation de neige et de boue, traces qui persistent loin, flaques dans les creux (Digital Foundry 2018, **rapporté** : aucune source technique de l'éditeur trouvée). Un tampon torique (une fenêtre qui suit le joueur sans copie) est une pratique répandue (dépôts publics, **rapporté**).
- **Brevet à éviter** : US 11,534,688 B2 (Take-Two, délivré 2022-12-27 ; expiration annoncée 2039-04-02). Revendication 1 lue en entier : (1) une carte de niveau du monde qui relie chaque lieu à un **type de terrain dynamique** ; (2) la détermination du type d'un lieu ; (3) quand le lieu n'est **pas proche de la caméra**, le stockage d'un enregistrement des marques laissées par les personnages ; (4) quand le lieu devient proche, la mise à jour d'une **carte de traces** à partir de cet enregistrement et selon le type ; (5) le choix d'un **shader de surface** selon le type ; (6) le rendu avec un premier shader pour un premier type et un second shader pour un second type. Les revendications 2 à 5 fixent neige profonde (tessellation, 96 m, 2048²) et boue peu profonde (parallaxe, 48 m, 4096²).

**Combinaison recommandée** (**inférence**, appuyée par les sources) :
1. **Source de vérité** = relief de base inchangé + **deltas creux par tuile** (hauteur signée, masque de matière) rangés dans l'état du monde (DEC-299 (3)). C'est la voie d'Asobo. Un cratère ou un creusement est une entrée de commande datée (DEC-330 : déplacement direct seulement par commande datée).
2. **Rendu** : les deltas s'appliquent au relief au moment du chargement de la tuile et à chaque retouche, par un compute shader ; la tuile retouchée seule est refaite (EX-6).
3. **Collision** : `SetHeights` par blocs alignés, sur une copie clonée de la forme que l'on échange à la frontière du pas de physique (DEC-330 : un pas de retard d'affichage).
4. **Traces passagères** (pas, roues) : un tampon torique centré sur la caméra, **qui ne rejoue jamais un enregistrement de marques hors vue**. Ce qui doit durer devient un delta de l'étape 1.
5. **Voie différente du brevet** : (a) aucun enregistrement « marques hors vue » rejoué dans une carte de traces ; le delta est un état du monde, lu comme n'importe quelle tuile ; (b) un seul chemin de déformation, dont le type de sol ne fait varier que des **paramètres** (profondeur, viscosité), jamais le **choix d'un shader**. Chacun des deux points suffit à sortir du texte de la revendication 1 ; les deux sont retenus par précaution. Avis juridique : au conseil (019, section 2).

**Comment battre l'app de référence** : elle n'a ni cratère, ni creusement, ni trace (TVG-F18). Nous couvrons les trois, avec collision et herbe à jour (EX-25).

### 2.6 Routes et rivières par splines (Q-14)

- Bruneton et Neyret (Eurographics 2008, **source**) : des réseaux de splines décrivent routes, rivières et lacs ; on les **rastérise dans la texture de hauteurs et de couleur** par le quadtree ; tout se modifie en temps réel. La donnée reste vectorielle.
- Asobo (GDC 2022, **source**) : l'eau et les pistes viennent de données vectorielles ; un champ de distance généré à partir des données sert au rendu de l'eau ; les modifications du relief sont des données vectorielles aussi.
- L'app de référence (001, CL-15) : une rastérisation sur le processeur dans une couche d'édition réservée, refaite pour les composants touchés (un hachage par composant détecte les changements). Les splines sont gardées comme objets, mais l'effet est une retouche du relief.
- Trillion3D (013 à 016) : splines **gardées dans le document**, réappliquées dans une retouche dédiée (014, section 6.1).
- Pratique d'outil (tutoriel de tiers, 2026-11-25, **rapporté**) : carver à partir d'une copie du relief d'origine pour que le déplacement d'un nœud remplace la route au lieu de l'empiler. Même principe.

**Ce que cela prouve** (**inférence**) : deux références académique et industrielle gardent la spline comme **donnée**, et l'effet sur le relief se **recalcule par tuile**. C'est l'option « donnée du terrain » de Q-14. La rastérisation se fait sur GPU, par tuile touchée, depuis la copie d'origine ; les retouches manuelles restent des deltas à part (2.5).

Eau : l'eau est hors de cette spec (T-MON-12 : rivières par primitives).

### 2.7 Très grands mondes (Q-12, Q-13)

- Tailles réelles publiées : FC5 10 km sur 10 km ; Call of Duty jusqu'à 16,8 km sur 16,8 km ; Tsushima : la diapositive demande de surveiller la précision à 8 km. Microsoft Flight Simulator : plus de 2 pétaoctets servis par flux (résumé GDC Vault, **source**), 23 millions d'arbres générés dont 6,3 millions dans le champ de la caméra (diapositives GDC 2022, **source** ; matériel non indiqué).
- **Poids du relief.** Tsushima : 5,2 Go de terrain non compressé sur disque pour 1 214 tuiles (diapositive « disque », **source**), soit environ 4,3 Mo par tuile de 200 m et environ 107 Mo par km² (**inférence** : 1 214 tuiles de 0,04 km²). Ces octets portent hauteur, ambiance occluse, biome, mélanges, herbe, humidité et écoulement d'eau (liste en 2.3), pas des instances.
- **Plan du fichier** (**inférence**) : le monde garde la **source** (relief de base, vecteurs, règles, instances posées à la main, deltas) ; les tuiles cuites sont un **cache** reconstruit (T-MON-7, T-MON-10 ; banc `prep-monde-cook` à 100 km²).
- **Précision** : DEC-176 et DEC-330 la règlent (32 bits par cellule, 64 bits pour les cellules). Le dépôt Bevy de 2026 propose un « origine flottante » optionnel pour un terrain planétaire (**source**) : même famille.
- **Terrain planétaire** : un quadtree par face de cube est la voie courante (mémoire de master 2025, **source**) ; T-MON-11 l'a retenue en option.

**Chiffres de plafond publiés** (utiles pour Q-13) : voir le tableau de la partie 2 (018, section 5).

## 3. Récapitulatif : ce qui bat l'app de référence, côté terrain

| Point | App de référence (lue dans 001) | Ce que les sources permettent de viser | Preuve | Marque |
|---|---|---|---|---|
| Choix des tuiles | refait chaque image, sans occlusion | sur GPU, avec occlusion, rien si rien ne change | FC5 diapositives (0,1 ms) | source |
| Couches | un coût de pixel par couche | carte d'indices + texture virtuelle | FC5, CoD, Tsushima | source |
| Précision de hauteur | ±256 m fixe, 0,78 cm | 16 bits par tuile avec plage propre | FC5, Tsushima, Jolt | source ; calcul : inférence |
| Trous | seuils séparés (0,667 en collision) | un bit lu partout | CoD (1 bit par sommet), FC5 (1 bit d'alpha) | source |
| Modification en jeu | aucune | deltas creux + `SetHeights` par blocs | Jolt, Asobo, SBGames 2024 | source |
| Splines | rastérisées CPU dans une couche réservée | donnée + rastérisation GPU par tuile | Bruneton 2008, Asobo | source |
| Lumière du sol | cinq représentations | une seule représentation dans les rayons | Yōtei, AC Shadows | source |
| Ombres lointaines | cartes d'ombre seules | horizon en Fourier pour le lointain | HPG 2025 | source |
| Compression | non lue | blocs quantifiés (pas LERC : brevet) | Esri, Jolt | source ; choix : inférence |

Ce qui reste un **pari à mesurer** : la plage par tuile et les raccords de bord (essai EX-2) ; le coût d'un tri par tuile sur un GPU intégré (DEC-148) ; la comparaison clipmap contre quadtree ; l'horizon en Fourier sur la machine de mesure (Apple, Metal) ; le coût d'un delta appliqué par compute à chaque retouche.
