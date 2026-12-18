# Étude de recherche : terrain et végétation — mise à jour du 2026-12-18, partie 2/3 : la végétation (herbe, arbres, vent, lointain, ombres, placement)

Index : [017 le terrain](017-etudes-etude-terrain-vegetation-mise-a-jour-du-2026-12-18.md) · [019 réponses, brevets, non vérifié](019-etudes-etude-terrain-vegetation-questions-brevets-et-non-verifie.md) · études existantes : [herbe](007-etudes-etude-herbe.md), [arbres](002-etudes-etude-arbres.md).

Date : 2026-12-18. Agent : recherche. Même code de marques que 017 : **source**, **rapporté**, **inférence**, **non prouvé**, **non vérifié**. Aucun chiffre n'est une mesure de notre moteur.

**Règle de non-doublon.** Les études 002 à 012 couvrent déjà : le brin sur GPU, le tri, le dessin indirect, la couverture constante, la transmission, les ombres, les profils, les arbres en assemblages, les voxels, le vent par os (Remedy), l'interaction en champ (ARK), les chiffres de HPG 2025 et 2026. Cette partie **ne les refait pas**. Elle ajoute ce qui est **neuf depuis le 2026-12-15 ou lu dans une source primaire cette fois**, et corrige ce qui doit l'être. Renvois : ombres, ciel, météo : spec 024 ; géométrie dense et niveaux de détail : spec 014 ; physique du vent et des corps : spec 027 ; chargement : spec 017 (assets).

## 1. Ce qui change depuis le 2026-12-15

| Point | Avant | Maintenant | Marque |
|---|---|---|---|
| Brin de Ghost of Tsushima : « 15 sommets de près, 7 de loin », courbe de Bézier | **rapporté** (résumés de tiers) | **source** : diapositives de la conférence, texte extrait (« High LOD : 15 vertices ; Low LOD : 7 vertices », « évaluer la dérivée de la courbe de Bézier »). Le degré « cubique » n'est écrit que dans une transcription de tiers : **rapporté** | source / rapporté |
| Ghost of Tsushima : liste des attributs d'un brin | non lue | **source** : position (3 flottants), orientation (2), force du vent à la position, hachage par brin, type d'herbe, orientation de la touffe (2), couleur de touffe, hauteur, largeur, inclinaison, courbure, courbe latérale ; deux passes de calcul, arguments de dessin indirect calculés par la seconde | source |
| Ghost of Tsushima : mémoire des instances | non lue | **source** : un seul enregistrement de 24 à 32 bits par instance pour tous les niveaux et shaders ; 10 000 instances ≈ 0,3 contre 12 (unité non écrite, lue comme Mo : **inférence**) ; ≈ 10 pour tous les niveaux lointains du monde | source |
| Horizon Forbidden West : la texture déférée n'a pas été portée sur PC | **rapporté** | **source** : entretien Digital Foundry (2024-03-22) : « la seule fonction qui ne s'est pas bien traduite sur PC est la texturation déférée » (Nixxes) ; « surtout une optimisation de la PS4 pour le feuillage » (Guerrilla) | source |
| Van Antwerpen et coll., path tracing du feuillage massif : année non lue | « année non lue » | **source** : PACMCGIT 9(4), article 51, publié le 2026-06-29, DOI 10.1145/3820021 (page de l'éditeur ouverte) | source |
| AMD, HPG 2026 : « 25 000 plantes, 2,8 milliards » non retrouvés | non retrouvés | **rapporté** : Jon Peddie Research, 2026-10-20 : 25 000 plantes animées, ≈ 2,8 milliards de triangles au niveau plein, ≈ 500 millions après choix des niveaux, plus de 60 images/s en 1080p sur une RX 9070 XT, BVH 47 fois plus léger, mise à jour 90 fois plus rapide. La page d'AMD donne 585 millions ; l'écart (≈ 500 contre 585) n'est **pas expliqué** : **non vérifié** | rapporté / non vérifié |
| Saisons de l'herbe : EX-60 dit « aucun moteur lu ne l'offre en natif » | **non prouvé** | **source** : entretien Microsoft Flight Simulator 2024 (2024-11-29) : saisons sur les arbres, « nous avons fait pareil pour les champs de maïs, les plantes, l'herbe et les buissons » ; la couleur de l'herbe suit la saison. Assassin's Creed Shadows (SIGGRAPH 2025, diapositives lues) : 8 valeurs de saison, table de couleurs par saison, texture d'alpha à deux canaux (feuilles tombées / feuilles présentes). **EX-60 est donc faux tel qu'écrit** : à corriger dans la spec (019, section 4) | source |
| Le feuillage de la géométrie virtualisée de l'app de référence | expérimental, éteint par défaut | **inchangé en version 5.7** (documentation officielle, ouverte le 2026-12-18) : toujours « expérimental » ; version 5.8 : **non vérifié** (notes non lues) | source / non vérifié |
| Densité de l'occlusion de l'herbe de l'app de référence | « aucune occlusion par brin lue » | **précisée** : l'occlusion existe, **par grappe** (001, flux D, lu dans le source) ; l'étude 010 ligne 41 est corrigée | source |

## 2. Herbe

### 2.1 Ce que Sucker Punch a publié (sources primaires)

- **Ghost of Tsushima, GDC 2021** (diapositives « grass » et « streaming » : texte extrait, lu en partie ; les images et animations des diapositives « grass » sont des marques de place) : le calcul parcourt une **tuile** ; pour chaque voie, il fabrique une position sur la grille de la tuile avec un jitter, puis fait dans l'ordre : coupe par distance et champ de vision, lecture du type et de la hauteur d'herbe dans la texture, **abandon des voies sans herbe**, coupe par occlusion avec la profondeur de l'image précédente. Les touffes viennent d'un algorithme de Voronoï procédural. Une tuile se dessine par **un seul appel**, avec une version à forte et une à faible densité (**rapporté** : transcription de tiers de la conférence ; non lu dans les diapositives). Les niveaux lointains « tombent selon une distance maximale stochastique » ; les ombres de l'herbe sont **stochastiques** ; un « fondu de texture de repli » sur le terrain remplace l'herbe au-delà de la portée. (**source** : diapositives ; le détail « un brin sur quatre » et « 83 000 brins pour 2,5 ms » vient d'un résumé de tiers : **rapporté**, console de l'époque, matériel non nommé dans le résumé.)
- **Ghost of Yōtei** (blog PlayStation, 2025-10-23, **source**) : les sièges de la production ont **doublé** ce que le rendu en calcul peut produire ; plus d'un million d'arbres, rochers et buissons dans les montagnes lointaines sont ramenés à **environ 60 000** éléments dessinés ; les montagnes lointaines sont **cuites en textures** avec leurs matières ; une enchaînement de calculs (occlusion, allocation, remplissage des enregistrements de dessin) puis **une relecture CPU** pour assembler les listes de commandes ; les champs de fleurs générés à l'exécution passent par le même chemin ; un **tampon de coupe** reçoit les balayages d'arme, que les maillages « coupables » lisent pour naître en particules.
- **Yōtei, GDC 2026** (diapositives d'E. Wohllaib, **source**) : l'herbe n'est **pas** dans la structure de rayons ; sa contribution à la couleur du sol passe par les imposteurs d'herbe cuits dans le terrain ; ses ombres de loin sont des « imposteurs d'ombre » (les points sombres visibles sur le sol dans une diapositive).

### 2.2 Ce que cela change pour nos exigences (inférence)

1. **EX-31 (retour à la couleur du sol)** a maintenant deux preuves de production : le « fondu de texture de repli » de Tsushima et les imposteurs d'herbe cuits dans le terrain de Yōtei. EX-31 est **prouvé** ; la méthode de Yōtei (cuire la couleur de l'herbe dans la texture du sol) est la même famille que la texture virtuelle (spec 031).
2. **EX-33 (ombres)** : l'ombre de l'herbe lointaine comme **texture sur le sol** a une preuve (Yōtei). L'herbe proche garde l'ombre de brin ou de contact.
3. **L'abandon des voies sans herbe avant tout calcul de forme** est la bonne place du test de densité (déjà EX-28).
4. Yōtei relit encore ses résultats sur le processeur. **Notre cible (aucune relecture) est donc plus ambitieuse que ce que fait le meilleur jeu publié**. Gain à mesurer : B-herbe-1 de 011.

### 2.3 Le test de densité sans motif répété : la suite de Halton comme tri stable (Q-6, EX-30)

Microsoft Flight Simulator (diapositives GDC 2022, **source**) pose pour les **arbres** : échantillonnage de **Halton**, « toujours uniforme, quelle que soit la densité choisie », « la densité se règle au moment du dessin ». C'est exactement la propriété du **sous-ensemble stable emboîté** : prendre les N premiers points de la suite, c'est garder un sous-ensemble régulier. L'étude 008 notait que cette propriété n'avait « aucune publication d'herbe ». Elle a une publication **d'arbres** (une source, matériel non nommé). Elle reste **non prouvée pour l'herbe** : banc B-herbe-3.

**Source plus ancienne, plus proche de notre besoin** : Willmott (Maxis, Spore, SIGGRAPH Sketches 2007, texte ouvert) : suite de Halton **incrémentale, sans mémoire** (aucune table), **répétable** (on peut régénérer au lieu de stocker) ; densité par rejet « jeter l'échantillon i si D(H_i) < i/N », ce qui retire d'abord les derniers points de la suite ; **plusieurs espèces emboîtées** en les rangeant l'une après l'autre dans la suite. Limite écrite par l'auteur : le motif **se répète à l'intérieur d'une tuile**, et une suite de Halton « fenêtrée » (tous les points d'une zone donnée) n'a pas été possible dans leur budget. **Inférence** : c'est exactement ce qu'un **hachage par cellule** évite (accès par fenêtre, aucun motif de tuile) ; le seuil par brin tiré du même hachage donne la même propriété d'emboîtement que « i/N » (banc B-herbe-3). **Source récente** : « Stealthy Blue Noise » (ACM, 2026-11-09, DOI 10.1145/3842562, extrait lu) : un ensemble de points précalculé est bruit bleu à **toute** densité, la densité locale étant choisie à l'échantillonnage par un seuil par point contre un champ d'importance ; limite : le nombre total de points est fixé avant l'optimisation et la suite ne s'étend pas. Piste, jamais retenue sans banc : tuile de bruit bleu progressive + décalage par hachage pour l'herbe proche, contre le hachage seul.

Piège connu (**source**, 001, TVG-F24) : l'app de référence cumule l'indice de départ de Halton par variété, ce qui déplace toute l'herbe quand on change une variété. Nous partons d'un hachage de la position, jamais d'un indice cumulé (EX-64).

## 3. Arbres et versions lointaines (Q-8)

### 3.1 Le feuillage de la géométrie virtualisée de l'app de référence, état en version 5.7 (publiée le 2025-11-12)

Documentation officielle et notes de version, ouvertes le 2026-12-18 (**source**) :
- **Statut** : « expérimental », case à cocher dans les réglages du projet, éteinte par défaut ; la documentation générale dit que le feuillage en géométrie virtualisée « est en bêta » et que les cartes de feuillage découpées peuvent être **plus lentes** qu'en dehors de cette géométrie.
- **Assemblages** : des pièces instanciées dans une même maille (jusqu'à 65 000 pièces) ; réduit disque et mémoire de diffusion en continu, avec un petit coût au tri des grappes.
- **Voxels** : des briques de 4×4×4, au plus 128 par grappe ; le passage des triangles aux voxels se fait quand l'erreur de simplification en voxels est plus faible que celle des triangles.
- **Vent par os** : les arbres sont des maillages à squelette ; un greffon de vent dynamique anime les os ; la déformation de sommets par la matière (le vent classique) est écartée car elle gêne les bornes de grappes. L'arbre d'exemple a 41 millions de triangles, 12 pièces uniques, 2 160 instances de pièces et 850 os. L'éditeur de l'app de référence annonce que l'ensemble tient dans un budget de 60 images/s sur le matériel de la génération actuelle (annonce, **non mesuré par nous**).
- **Limites lues chez des tiers** (**rapporté**) : le vent dynamique n'anime que des maillages à squelette **instanciés** (documentation de l'éditeur d'un outil d'arbres) ; un artiste note que les maillages à squelette « coûtent beaucoup plus cher à évaluer » en grande population (billet, 2026-06-09) ; les sommets des pièces d'un assemblage à squelette ne sont pas habillés (ils bougent de façon rigide).
- Un éditeur de végétation procédurale (graphe de nœuds) est livré avec la version 5.7, qui exporte vers ces assemblages.

**Ce que cela dit pour nous** (**inférence**) : le meilleur choix de l'app de référence pour les arbres est encore **expérimental** et son vent coûte du squelette. DEC-298 (4) retient déjà « volume » parmi les cinq versions lointaines : la voie des voxels est bonne, mais **un brevet n'a pas été cherché** sur les voxels de feuillage de l'éditeur de l'app de référence (019, section 2) : **non vérifié**.

### 3.2 Les autres moteurs

- **NVIDIA, path tracing d'un feuillage massif** (PACMCGIT 9(4), article 51, 2026-06-29, **source**) : 60 millions de plantes à partir de 230 modèles uniques, squelettes de quelques dizaines à plus de 1 000 os, 10 000 à 20 millions de triangles par plante ; **60 images/s en 1440p reconstruit en 2160p** sur une **RTX 4090** (légende de la figure 1). Structure d'accélération partitionnée, niveaux de détail en grappes, micro-cartes d'opacité pour les détails fins ; la plante passe du maillage animé par squelette à des **proxys avec animation simplifiée**, l'erreur étant bornée en pixels. Lu dans le texte de l'article (**source**, page de l'éditeur, sections 7 à 10) : forêt de 5 km sur 5 km (25 km²), processeur i9-14900K, 1 échantillon par pixel, deux rebonds, un rayon d'ombre par impact, débruiteur ; **60 images/s avec seulement 3 millions d'instances, contre près de 4 milliards pour dessiner chaque plante en plein détail** ; la structure partitionnée de haut niveau (PTLAS) réduit le temps d'image de 40 % face à la structure classique ; le partage de grappes entre niveaux et le remplacement par micro-cartes d'opacité réduisent la mémoire des niveaux 1 et plus d'un facteur 46 ; le calcul des niveaux de 230 modèles prend environ 70 s hors ligne. Trois idées **neuves pour nous** (section 8, « végétation lointaine ») : (1) **une distance d'arrêt d'animation** au-delà de laquelle chaque plante devient une instance rigide, déduite des bornes d'erreur de mouvement ; (2) la végétation basse lointaine est **« estampillée » dans la géométrie du terrain** : une carte par couche de taille de plante stocke, par texel, matière, UV et normale de la plus haute plante ; composition par OU exclusif (commutative : l'ordre ne compte pas) ; (3) les arbres les plus lointains sont **fusionnés en une géométrie agrégée** par groupe, plus légère qu'une instance par arbre. Limite écrite par les auteurs : la méthode vise la mémoire, pas une simplification progressive ; la complexité par pixel peut même croître au loin ; un débruiteur masque ce bruit. Animation de rigide uniquement (« hero trees » hors sujet). Données complémentaires (**rapporté**, Jon Peddie Research 2026-10-20) : mêmes chiffres.
- **AMD, cages tétraédriques** (HPG 2026) : voir le tableau du début de cette partie.
- **HPG 2025, arbres par graphes de travail** (Kuth et coll., 3,13 ms sur RX 7900 XTX) : déjà dans 008.
- **Assassin's Creed Shadows** (SIGGRAPH 2025, **source**) : dans la scène de rayons, la végétation n'a pas d'animation de sommets ; la couleur vient d'une table par saison ; le terrain est en patchs ; on coupe les instances plus petites qu'un angle solide seuil, par tranches de temps (le tour complet en moins d'une seconde).
- **Microsoft Flight Simulator** (GDC 2022, **source**) : arbres lointains en **imposteurs 3D** : un appel de dessin par espèce et par tuile, un sommet par arbre ; masques d'arbres par tuile précalculés dans le nuage par apprentissage ; la couleur de l'arbre est **prise dans l'image aérienne**, « pour que les arbres se fondent naturellement dans le sol ». Édition 2024 : sol en 3D par photogrammétrie, détail du sol généré à la demande à partir d'un classement de 28 000 tuiles balisées à la main et de 26 types de surface (Rock Paper Shotgun, 2024-11-19, **rapporté** d'une interview ; matériel non nommé).

### 3.3 Comment battre l'app de référence (arbres)

1. **Un seul représentant lointain par arbre**, choisi par erreur d'écran, jamais un fondu entre deux (EX-16).
2. **Pas de coût de squelette pour les arbres lointains** : vent hiérarchique par pivots tant que la plante est petite à l'écran (voir 4.2).
3. **Plus de plantes par image** : la barre de l'app de référence est un arbre de 41 millions de triangles sous un budget annoncé ; nos chiffres se fixent au banc (B-arbre-*, 005), pas par l'annonce.

## 4. Vent (Q-7)

### 4.1 Ce que Sucker Punch a publié

Ghost of Tsushima, « Blowing from the West » (GDC 2021, diapositives lues, **source**) : modèle de vent = **un vecteur + du bruit + des « vorticles »** (+ un déplacement près des reliefs), sur PS4, avec comme règle « du volume avant la précision ». Détails (billet de presse, 2021-07-23, **source** ; transcription de tiers, **rapporté**) : le vecteur principal a une direction constante ; sa force varie dans l'espace par un bruit de Perlin qui dépend du temps ; les **vorticles** sont des particules invisibles (position, orientation, rayon, vecteur de vent) que les autres particules lisent ; herbe, feuillage et particules lisent aussi des perturbations locales (pas des personnages) ; les particules lisent la carte de hauteur pour s'élever au-dessus des reliefs. Les arbres tournent chaque branche autour de son origine, avec un balancement dont la phase vient d'un hachage de la position (**rapporté**). Quelque 100 000 particules tournent sur GPU.

Yōtei : des vecteurs de courant modulés par du bruit de Perlin, avec des systèmes de particules par-dessus (article de presse, 2025-10-02, **rapporté**).

### 4.2 Les options, avec preuves

| Option | Qui | Preuve | Verdict |
|---|---|---|---|
| Vecteur + bruit + vorticles, lu par tout | Tsushima, Yōtei | source (diapositives) | **retenue**, déjà fixée par T-MON-13 |
| Champ volumétrique de forces (textures 3D) | ARK (GDC 2024, déjà 008) | source (résumé) | en complément pour l'interaction |
| Vent par os | l'app de référence 5.7, Remedy | source ; coût de squelette rapporté | pour les arbres proches seulement |
| Vent par plante simulé (champ + cages) | AMD, NVIDIA (rayons) | source (résumés) | pour le cinéma |
| Source de vent qui n'agit que sur un format d'arbre | l'app de référence (001, TVG-F7) | source | **à ne pas faire** |

**Combinaison recommandée** (**inférence**) : T-MON-13 est confirmé : **un seul champ** (grille de cellules + vorticles), déterministe (graine et temps daté), lu par la végétation (GPU), les particules, le son et la physique (copie CPU à basse cadence). Pour battre l'app de référence : (1) la même valeur de vent sert l'herbe, les arbres, les tissus, les particules et le son (elle n'a rien de tel) ; (2) le vent **cesse de déformer** dans les niveaux lointains des ombres (la parade de 001, CL-6, qu'elle fait déjà) **et** quand sa force est nulle ; (3) l'inclinaison de base par espèce et la raideur viennent de l'espèce, pas du champ (EX-37).

## 5. Chiffres publiés, avec matériel et limites

Un chiffre ne prouve que ce que sa ligne dit. Aucun n'est comparable aux autres.

| Source | Matériel | Chiffre | Ce que cela prouve | Ce que cela ne prouve pas | Marque |
|---|---|---|---|---|---|
| FC5 (GDC 2018) | non nommé | terrain plein écran ≈ 2 ms ; sélection GPU ≈ 0,1 ms | une cible de studio | une mesure sur une machine | source |
| Tsushima (GDC 2021) | console de la génération précédente (déduit) | ≈ 83 000 brins, ≈ 2,5 ms | l'ordre de grandeur de l'époque | une mesure vérifiée | rapporté |
| Yōtei (blog 2025-10-23) | PS5 | > 1 million d'éléments lointains → ≈ 60 000 dessinés ; herbe et éléments du rendu en calcul × 2 | l'élagage à la source | un temps | source |
| MSFS (GDC 2022) | PC, non nommé | 23 millions d'arbres générés, 6,3 millions dans le champ | l'échelle des imposteurs | un temps | source |
| NVIDIA 2026 | RTX 4090, i9-14900K | 60 millions de plantes, 1440p → 2160p, 60 images/s | le path tracing du feuillage | l'herbe, une console | source / rapporté |
| AMD HPG 2026 | RX 9070 XT | > 60 images/s, ≈ 500 à 585 millions de triangles animés, 1080p | des cages bornent la mémoire de BVH | un jeu livré | rapporté |
| HPG 2025 (Kuth) | RX 7900 XTX | 3,13 ms, arbres générés et dessinés | génération sans mémoire | autre matériel que AMD | source |
| App de référence 5.7 | non nommé | arbre de 41 M de triangles, 850 os ; « 60 images/s » annoncé | l'objectif de l'éditeur | une mesure | source (annonce) |
| Oasis (VISIGRAPP 2025) | CUDA, matériel non lu | érosion et végétation, 2 048² cases, 2 millions de plantes, temps réel | un ordre de grandeur de simulation | une portabilité (CUDA) | source (résumé) |
| Blog laboratoire inconnu (2025-10-20) | RTX 4070, WebGPU | LOD de terrain 0,4 ms | — | **écarté** (auteur, méthode inconnus) | non vérifié |

## 6. Placement procédural (Q-10)

- **Horizon, 2017** (déjà 001 et 009) : placement sur GPU, environ 250 µs de charge GPU moyenne pour le décor naturel.
- **Far Cry 5** : monde généré par des outils de règles (billet PlayStation, 2018-03-22, **source** : titre et résumé ; détail non lu). Le relief et les masques sont cuits ; le niveau lourd est fait à l'outil.
- **MSFS** (diapositives 2022) : masques d'arbres **précalculés dans le nuage par apprentissage**, placement **Halton** au chargement, hauteur lue au processeur (« les arbres ne volent pas »), couleur prise à l'image aérienne.
- **GPU et grandes cartes** : un article de SBGames 2018 propose une distribution de végétation sur GPU pour grands terrains, avec types de plantes, écosystèmes et couches par taille (**source** : résumé). Oasis (2025) simule érosion, eau et végétation avec compétition entre espèces par matrice, à 2 048² cases (CUDA, code ouvert ; licence **non lue**).
- **Forêt simulée orientée données** (Staffordshire, CGVC 2024-08-28, **source** : résumé) : compétition entre plantes par hachage spatial, des centaines de milliers d'arbres en temps réel sur un PC de bureau (matériel non lu).
- **L'app de référence** : deux systèmes (feuillage procédural par tuiles de 100 m, dix tuiles uniques, graine 42 ; et un graphe de génération à l'exécution) ; le deuxième tourne aussi sur GPU en bêta (étude 009).

**Ce que cela prouve** (**inférence**) : la répartition « lourd au cook, léger sur GPU » de T-MON-7 est la pratique de trois grands jeux. L'écosystème à compétition coûte cher et reste un travail d'éditeur (simulation à l'outil, résultat cuit) : il ne se rejoue pas à l'exécution sans banc.

## 7. Comment battre l'app de référence : les cinq gains végétation

1. **Herbe sans mémoire par brin et sans relecture CPU**, avec tri par brin et occlusion : la meilleure référence publiée relit encore des résultats (Yōtei) ; l'app de référence a des composants créés par le processeur et une occlusion par grappe (001).
2. **Amincissement stable par suite de Halton** (arbres : preuve MSFS ; herbe : à mesurer) : la densité devient un réglage de dessin sans déplacer un brin.
3. **Un champ de vent unique**, lu par tout (herbe, arbres, particules, son, physique), qui ne déforme ni au loin dans les ombres ni quand il est nul.
4. **Couleur et ombre lointaines portées par le sol** (Tsushima, Yōtei, MSFS) : portée de fait illimitée à presque aucun coût (EX-31, EX-33).
5. **Un représentant lointain par arbre, choisi par erreur d'écran** (volume, simplification, instance ou fusion : DEC-298 (4)), sans coût de squelette au loin.

## 8. Rockstar, Far Cry, Horizon : ce qui est publié et ce qui ne l'est pas

- **GTA VI** (sorti en novembre 2026 d'après la presse lue) : **aucune source technique primaire sur la végétation ou le terrain** n'a été trouvée. Ce qui existe : des entretiens d'artistes (« le balancement subtil des arbres », herbe inégale, détails placés à la main : **rapporté**, 2026-11-25 et 2026-11-28), des messages de programmeurs sur le ciel, la météo locale et persistante, l'eau, les caustiques (**rapporté** : billet de presse du 2026-11-23, qui cite des messages publics des programmeurs), et une **estimation d'un tiers** du pipeline (billet du 2026-11-28 : « Rockstar n'a pas publié comment il fait ») : la tessellation proche et la parallaxe viennent des réglages de RDR2. Tout cela reste **non vérifié** pour la végétation. Un ancien artiste terrain de l'éditeur dit (entretien 2025-07-27, **rapporté**) que les routes et pistes étaient passées d'un raccord à la main à « une approche par projection » et que le mélange par hauteur est arrivé tard dans GTA V puis RDR2.
- **Red Dead Redemption 2** : déformation de neige et de boue qui persiste loin, flaques dans les creux, tiges qui plient au passage des personnages (Digital Foundry 2018, **rapporté** : analyse visuelle, aucune source de l'éditeur). Non vérifié techniquement.
- **Far Cry 5** : terrain (diapositives lues), génération du monde par règles (billet PlayStation du 2018-03-22 : titre et résumé seulement). Les arbres, l'herbe et les rochers lisent les données du terrain sur GPU (dernière section des diapositives : plan lu, détail non relu).
- **Horizon Forbidden West** : voir le tableau du début. Le placement sur GPU de Horizon Zero Dawn (GDC 2017) est déjà dans 001. La conférence de 2018 sur la végétation de Zero Dawn existe (diapositives en ligne, **source** : page ouverte, contenu non lu) : **non vérifié**.

Ce que cela veut dire (**inférence**) : pour battre Rockstar il n'y a pas de barre technique publiée à dépasser. La barre visible est l'effet (traces persistantes, détail posé, météo locale) : voir 017 (terrain modifiable) et la décision DEC-334 (météo).

## 9. À reporter dans les autres documents

Je n'écris que dans les études. Le texte exact est proposé ici :

- **Étude herbe 010, ligne 41** : corrigée dans ce lot (occlusion existante, par grappe).
- **Étude herbe 008, section 2.20** : « année non lue » → 2026-06-29 (corrigée dans ce lot) ; « 25 000 plantes, 2,8 milliards non retrouvés » → rapportés par une page de presse spécialisée (corrigée dans ce lot).
- **Spec 001, EX-60** (à reporter par l'agent qui conduit) : remplacer « aucun moteur lu ne l'offre en natif » par « présent dans Microsoft Flight Simulator 2024 (interview) et, pour la couleur et l'alpha des feuilles, dans Assassin's Creed Shadows (SIGGRAPH 2025) ; absent de l'app de référence en natif ».
- **Spec 001, EX-27 à EX-33** : EX-31 devient **prouvé** (Tsushima, Yōtei).
