# etude-effets-visuels — 22. Transparence et rendu … 30. Questions pour le mainteneur
Index : [etude-effets-visuels.md](002-etudes-etude-effets-visuels.md)

> **Statut.** Mise à jour de recherche et développement du 2026-12-18 (DEC-140, DEC-313). Elle ne
> décide rien. Ni design, ni spec, ni code. Suite de 008 (méthode, brevets, jeux) et de 009
> (simulation, mémoire, grilles, fluides, caches). Marques : **source**, **inférence**,
> **non vérifié**. Aucun chiffre n'est une mesure de notre moteur.

## 22. Transparence des particules : ce que disent les diapositives d'AVBOIT

DEC-162 retient la transparence sans ordre à voxels adaptatifs (AVBOIT) en chemin principal, WBOIT en
repli, après le banc B7. 002 §3.4 n'avait pas pu lire les diapositives. Elles sont lues : voici les
chiffres. Les temps viennent des diapositives de Drobot (SIGGRAPH 2025, 136 pages, publiées le
2025-09-06 ; page de recherche d'Activision, 2026-05-13). Ce sont des mesures **d'Activision** sur
**ses** scènes. **source.**

### 22.1 Temps et mémoire

| Plateforme, scène | MBOIT | WBOIT | AVBOIT | AVBOIT + écart | Sans transparence sans ordre |
|-------------------|------:|------:|-------:|---------------:|-----------------------------:|
| PS5, 4K, total en ms | 5,705 | 5,908 | 5,667 | **4,967** | **4,4** |
| dont dessins en ms | 5,4 | 5,6 | 5,2 | 4,5 | 4,4 |
| PS4, 1080p, total en ms | 6,65 | 6,16 | 5,03 | n/a | 4,5 |
| GTX 1060, 1080p, scène « cinématique », total en ms | n/a | n/a | 12,2 (RGB) | n/a | 11,2 |

La diapositive précise que MBOIT et WBOIT sont mesurés sur une plateforme réglée pour un débit
maximal (effacements accélérés). Pour la ligne GTX 1060, la disposition des colonnes dans le texte
extrait est ambiguë : **lecture à confirmer**.

| Élément | Valeur |
|---------|--------|
| Tampons à 1440p, transparence en couleur | extinction scalaire 320×180×32 mots de 32 bits (4 × 8 bits) ; extinction RVB 320×180×128 mots (3 × 10 bits) ; extinction intégrée 320×180×128 en RGBA 8 bits ; **total 66,5 Mo** |
| Méthode exacte précédente (tampon de 9 couches) | 512 à 728 bits par pixel ; environ 530 à 754 Mo en 4K ; coût **plus de 2,5 fois** celui sans transparence sans ordre (Black Ops 4) |
| Dépôt des taches d'extinction, 17 millions de pixels de recouvrement en 1080p sur PS5 | mélange multiplicatif 0,75 ms ; entiers de 32 bits 0,91 ms ; entiers de 8 bits avec profondeur minimale de débordement 0,91 ms ; 3 × 10 bits 0,95 ms |
| Effacement et intégration | 0,353 ms pleins ; **0,05 ms** en sautant les zones vides (bits d'occupation) |
| Sortie anticipée « transmittance nulle » (4K avec cadence variable, grille RVB 480×270, PS5) | 1,98 ms (AVBOIT) → **1,742 ms**, contre 1,73 ms en mélange alpha classique ; pixels translucides dessinés 21,28 M → 18,92 M |

### 22.2 Ce que cela change

- Le coût d'AVBOIT avec écart est de **+0,57 ms** sur 4,4 ms (PS5, 4K) : **moins de 13 %** (calcul sur
  les chiffres de la table). MBOIT et WBOIT coûtent +1,3 et +1,5 ms. **inférence** à partir des
  chiffres.
- La qualité : Activision montre que MBOIT et WBOIT laissent voir à travers une fumée un objet qui
  devrait être caché ; AVBOIT le résout (diapositives 104, 105). **source.**
- La résolution de la transparence est **indépendante** de celle du dessin : les extinctions se
  rangent dans une grille basse (320×180 pour 1440p). C'est le levier pour une version légère sur
  mobile (**inférence**).
- L'app de référence : la même famille existe, **éteinte par défaut** pour les particules, modèle de
  shader 6 sur bureau seulement, pas de mobile (002 §3.4). Notre gain : activée par défaut, sur toutes
  les plateformes (DEC-162, DEC-142).

### 22.3 Sortie anticipée et brevet (voir 14)

La sortie anticipée d'AVBOIT calcule, **avant** le dessin, une profondeur à laquelle la transmittance
intégrée devient nulle (diapositives « Zero Transmittance Early Out » : passes « Spawn » 0,004 ms et « Depth Draw » 0,01 ms). Les dessins plus profonds
sont écartés. Il n'y a pas de seaux de briques rendus l'un après l'autre. Cela diffère de
US 10,580,198 (**inférence**). **À faire confirmer par le conseil.**

### 22.4 Sur Apple

- Une variante d'AVBOIT range les voxels de 8 bits dans un mot et gère le débordement par une boucle
  d'attente (« spinlock »). Une autre garde la **profondeur minimale de débordement** par un
  minimum atomique, sans attente (0,91 ms, comme l'entier de 32 bits). **Choisir la
  seconde** : l'attente active n'a pas de garantie de progression sur Apple (16.2).
- Les variantes sans attente n'emploient que l'ajout et le minimum atomiques sur des entiers de
  32 bits (diapositives « Extinction voxelization »). Leur disponibilité et leur coût sur Metal :
  **non vérifié ici**.

### 22.5 Mémoire de tuile d'Apple : atout et brevet

- Documentation d'Apple : depuis les GPU A11, les **blocs d'image** (imageblocks) et les **groupes
  d'ordre de raster** simplifient la transparence sans ordre ; « le mélange alpha se fait toujours en
  mémoire de tuile » (WWDC 2020) ; l'exemple officiel garde **4 couches** par pixel, insère par
  profondeur, **jette la plus lointaine** quand tout est plein. **source.**
- Cet exemple est proche de la revendication 1 de US 9,646,412 (14.1). **Ne pas en faire un chemin
  livré sans l'avis du conseil.** Le mélange en mémoire de tuile reste utile pour WBOIT (somme
  additive, pas de liste de fragments).

### 22.6 Autres voies publiées

- **LucidRaster** (arXiv 2405.13364, 2024-05-22) : rastérisation logicielle en calcul, tri en deux
  étapes, **transparence exacte** ; en moyenne plus rapide que les approximations de haute qualité,
  environ **3 fois plus lent** que le mélange matériel ; Vulkan ; code sur GitHub, licence **non
  lue**. **source** (résumé). Piste pour les nappes très denses et le film (« chemin B »).
- **Sprites rastérisés en calcul** (Activision, 2016) : la plupart des couches translucides venaient
  des particules ; les traiter en calcul permettait une transparence sans ordre pour le reste.
  Ancien, mais la logique tient. **source.**
- **Extensions annoncées** par Activision : réfraction et diffusion, profondeur de champ, flou de
  mouvement des transparences. Rien n'est livré : la **distorsion** reste une passe à part (003
  §3.13) et l'upscaler reçoit un masque de réactivité (spec 032).

## 23. Dessiner moins de pixels

### 23.1 Résolution réduite, choisie par l'aire estimée

- Principe ancien et sûr : dessiner les particules dans une cible plus petite, avec une profondeur
  réduite, puis remonter à la pleine résolution par un filtre qui compare les profondeurs (GPU Gems 3,
  chapitre 23, 2007 ; exemple NVIDIA GameWorks). **source (ancienne).**
- Un petit moteur ouvert documente un choix **adaptatif** : pleine résolution sous un écran
  d'aire estimée, demi-résolution de un à moins de huit écrans, quart de résolution au-delà ; la
  somme des aires se compte par recouvrement (dix cartes couvrant 20 % valent deux écrans) ; pour
  les particules du GPU, l'aire est estimée **sans relecture** à partir des courbes et de l'historique
  d'émetteur. Les couches réduites **n'écrivent pas de vecteurs de mouvement**. **source** (page de
  documentation, date non lue ; pratique d'un petit moteur, pas d'un jeu livré).
- Activision combine une grille d'extinction basse résolution avec un dessin en cadence variable
  (VRS) en 4K (22.1). **source.**
- **Pour nous (inférence).** Le niveau « demi-résolution » de DEC-202 se choisit par **aire estimée
  en écrans**, pas par distance seule. Le masque de réactivité et les vecteurs de mouvement des
  couches réduites vont à la spec 032 (déjà demandés en 003 §3.4).
- Sur Apple, le mélange alpha se fait en mémoire de tuile : la **bande passante** du recouvrement coûte
  peu, mais le coût de **calcul des fragments** reste (**inférence** d'après la documentation d'Apple).
  La demi-résolution sert donc surtout l'unité de calcul sur Apple, et le mélange sur les autres GPU.

### 23.2 Rastériser en calcul les particules minuscules

- Une page de 2020 mesure, pour des particules **d'un pixel** à mélange additif, un rendu en calcul
  par ajouts atomiques sur les pixels : **31 % à 350 % plus rapide** que la rastérisation matérielle,
  sur des GPU NVIDIA et AMD (modèles non extraits). Elle évite le rangement par tuiles et ses
  déséquilibres. **source** (blog, 2020-02-11). **Ancien, non vérifié sur Apple.**
- Une page de 2026-06-24 empaquette profondeur de 16 bits et couleur de 16 bits dans un mot de 32 bits et
  fait un `atomicMax` dans un tampon : « le plus proche gagne », sans mélange ni ordre, 420 000
  particules en 60 images par seconde (WebGPU). **Anecdotique** ; matériel non extrait.
- **Pour nous (inférence).** Étincelles, braises, poussière fine : chemin en calcul à ajouts
  atomiques, résultat indépendant de l'ordre. Un entier d'ajout est associatif : même résultat à
  chaque exécution (DEC-201). Banc requis avant toute promesse.

### 23.3 Volumes de particules par intervalles

- **Interval Shading** (Tricard, HPG 2024, ACM PACMCGIT 7(3), DOI 10.1145/3675380) : des
  tétraèdres rastérisés par shader de maillage donnent au fragment **deux profondeurs** (face avant et
  arrière) ; le fragment calcule l'ombrage sur l'intervalle ; transparence exacte en un passage, sans
  ordre. Lapin de 61 042 tétraèdres en **3,30 ms** (GPU non extrait). Code MIT ; exige des shaders de
  maillage. **source.**
- Un mémoire de master de 2025-08 l'étend aux **particules volumétriques éclairées** : tri arrière-avant,
  ombres par une clipmap d'épaisseur optique, **aucun fantôme temporel**. Une version sans tétraèdres
  (sphères) est évoquée. **source** (mémoire d'étudiant, non publié en revue).
- **Pour nous (inférence).** Pari pour un palier « nuages de particules épais ». L'appui de Metal aux
  shaders de maillage n'est pas vérifié ici. À banc après AVBOIT, pas avant.

## 24. Lumière des particules

L'éclairage commun est dans la spec 015 ; le brouillard dans la spec 024. Ici : ce que les particules
lui demandent, et ce que d'autres ont mesuré. DEC-202 retient déjà la grille de lumières partagée.

### 24.1 Grille de lumières en cascades du monde

DOOM: The Dark Ages (diapositives de Sousa, 2025-08-14) donne un cas livré : 16×16×16 cellules,
8 cascades de distribution exponentielle, première cascade de 32 m, **64 identifiants au plus par
cellule**, trois types d'objets (lumières, sondes, décalques), environ **30 Mo** ; les particules et le
verre l'utilisent. Les décalques autour de la caméra, plafonnés à 30 000, en prennent l'essentiel. **source.**
L'app de référence : deux cascades de 64³ cellules, finies à 1 500 puis 5 000 unités (001 CL-17).
**Gain visé** : pas de coupure nette ; une borne de lumières par cellule signalée.

### 24.2 Ambiance : un volume déjà calculé

Le même jeu stocke l'irradiance du brouillard en **harmoniques sphériques à 2 bandes** dans un volume
de froxels : 50 Mo (25 Mo sur configurations basses), lu par les particules et le verre. **source.**
Pour nous : l'ambiance d'une particule est **une lecture** dans un volume que le brouillard calcule
déjà (spec 024) ; aucun calcul propre aux particules (**inférence**).

### 24.3 Lumière à cadence propre, tuiles d'éclairage

DOOM (2016) éclaire chaque sprite **dans une tuile d'un atlas de 4k**, à résolution variable
selon la distance et la qualité (Courrèges, 2016-09-09). Un artiste de la même équipe dit en 2017 :
« découpler l'éclairage du dessin » est un des remèdes au coût (80.lv, 2017-05-25). **source
(anciens).** **Pour nous (inférence)** : l'éclairage d'un sprite lointain ou lent se met à jour à une
cadence plus basse que le dessin, avec hystérésis (DEC-202). Le gain est mesuré par
`prep-lumiere-particules-grille` (section 28).

### 24.4 Planches à six directions

Unity (2023-01-20) décrit l'éclairage « six directions » des planches de fumée : six cartes de lumière
cuites, mélangées selon la direction de chaque lumière (la plus représentative pour les lumières de
surface). **source.** C'est le palier bas de 003 §3.6. La variante par réseau de neurones
(arXiv 2604.03748) reste une piste de recherche hors chemin principal (002 §3.7).

### 24.5 Auto-ombrage de la fumée sans lancer de rayon

SEED (Vaporwave, 2025) propose une **occlusion volumétrique** : l'épaisseur optique autour d'un point
est approchée par une **fonction linéaire de la direction** ; la visibilité devient une gaussienne
sphérique ; son produit avec l'éclairage d'ambiance en harmoniques sphériques et avec la fonction de
phase (Henyey-Greenstein ajustée par une gaussienne sphérique) s'**intègre en forme fermée**. La
convolution se fait sur la hiérarchie de densité (clipmap). La diffusion multiple se règle par
une extinction « effective » colorée (théorie de Kubelka-Munk). Elle sert à atténuer lumière directe et
lumière d'ambiance, et se branche sur l'éclairage global de l'app de référence. **source.**

**Pour nous (inférence).** La même idée vaut pour la **fumée en sprites** : écrire la densité des
particules dans une clipmap, lire par particule les deux coefficients (un scalaire et un vecteur),
puis assombrir. Résultat : fumée épaisse auto-ombrée **sans marche de rayon**, avec le coût d'une
lecture par sprite. Brevet : aucun relevé (**non vérifié**). Banc : `prep-lumiere-particules-grille`.

### 24.6 Ce qui bat l'app de référence

| Défaut de l'app de référence | Réponse |
|------------------------------|---------|
| lumière de particule sans diffusion si l'intensité est nulle ; coupure à 5 000 unités (001 CL-16, CL-17) | grille en cascades exponentielles ; ambiance lue dans le volume de brouillard ; plafond de lumières par cellule signalé |
| une lumière **simple** par particule, sans ombre, coût croissant avec le rayon (001 CL-16) | lumières de particules fusionnées par grappes au-delà d'un plafond (003 §3.12) ; ombre par occlusion volumétrique pour la fumée |
| ombres de translucides cassées avec les ombres virtuelles (002 §5.1) | ombre portée par densité écrite dans le volume ; auto-ombrage par occlusion volumétrique |

## 25. Budgets : compléments

3.16 reste valable. Trois ajouts sourcés.

- **Recouvrement mesuré en écrans** : critère de niveau de détail (section 23.1) plus fin que la distance.
- **Recouvrement sur file asynchrone** : DOOM recouvre simulation de particules, éclairage global et mise
  à jour des structures de rayons sur plusieurs files, et gagne surtout sur le recouvrement du
  post-traitement et de la remise à l'échelle avec l'image suivante (GDC 2026). **source.** Cela
  s'accorde avec DEC-173.
- **Simulation seulement si visible** : une option de hanabi (« toujours » ou « seulement visible »)
  existe ; l'app de référence n'a aucun type d'effet par défaut (001 PTC-F6). 001 EX-10 demande un
  type d'effet par défaut chez nous ; l'option « visible seulement » dépend de l'aire (EX-9).

## 26. Comment battre l'app de référence : le tableau

Chaque gain est une **cible à mesurer**, jamais une promesse. « Barre » = ce que l'app de référence
fait (001) ou ce que la meilleure source publie.

| # | Axe | Barre à dépasser | Technique | Gain visé | Source | Statut |
|---|-----|------------------|-----------|-----------|--------|--------|
| 1 | Particules par image et mémoire | 2 à 3 tampons de champs de 4 octets (128 à 192 o) ; plafond de 1 million sur processeur | état de 32 à 40 octets, un tampon, mouvement déduit, courbes à l'âge | 3 à 6 fois moins de mémoire ; objectif de JangaFX : plus de 500 M de particules sur 24 Go | 16.3 | inférence ; banc `prep-particules-memoire` |
| 2 | Effets déterministes | ordre des survivantes laissé au hasard ; déterminisme éteint (001 CL-14) | compactage stable ; additions entières associatives | même image à chaque exécution (DEC-201) | 16.1, 19 | inférence ; banc `prep-compactage-stable` |
| 3 | Pipelines et démarrage | un programme par émetteur (PTC-F10) ; 6 787 pipelines et 30 minutes pour un jeu livré | noyaux par famille, expressions en données | centaines de pipelines | 17 | pari ; banc `prep-effets-pipelines` |
| 4 | Tri GPU | tri éteint par défaut ; bitonique puis par chiffres | tri de paires sans attente active, seulement si demandé | portable sur Apple ; moins de tri | 16.2 | banc `prep-tri-gpu-apple` |
| 5 | Transparence | AVBOIT éteinte par défaut ; shader 6 bureau ; pas de mobile | AVBOIT par défaut, grille basse, sortie anticipée | +0,57 ms sur 4,4 ms en 4K sur PS5 (Activision) | 22 | source Activision ; banc B7 |
| 6 | Fumée et feu | grille dense, plafonds fixes ; fluides 3D « cinéma » | clipmaps emboîtées, briques écrites par le GPU, combustion à 4 grandeurs | 1 ms pour 0,39 M de voxels (SEED) ; 26 à 32 o par voxel actif (EmberGen 2) | 18 | source éditeur ; banc `prep-fumee-clipmap-briques` |
| 7 | Lumière des particules | 2 cascades de 64³ jusqu'à 5 000 unités | grille en 8 cascades, ambiance dans le volume de brouillard, occlusion volumétrique | pas de coupure ; fumée auto-ombrée sans rayon | 24 | source DOOM, SEED ; banc `prep-lumiere-particules-grille` |
| 8 | Cache de simulation | blocs bruts ; texture creuse de 12 fois | format maison : briques, delta temporel, entropie | plus de 12 fois ; saut direct | 20 | inférence ; banc `prep-cache-volume` |
| 9 | Pixels dessinés | rien d'adaptatif par défaut | résolution par aire estimée en écrans ; calcul à atomiques pour l'infime | à mesurer | 23 | source de petit moteur ; banc `prep-rendu-adaptatif` |

## 27. Ce que les designs doivent prévoir en plus (complète 004)

| Design ou spec | À prévoir | Section |
|----------------|-----------|---------|
| Couche GPU (P2) | atomiques entiers de 32 bits (ajout, minimum) ; **aucune attente active entre blocs** ; passes fusionnables ; tri de paires | 16.2, 22.4 |
| Ordonnanceur, frame | effets sur la file asynchrone, recouvrement avec l'image suivante | 25 |
| Rendu (P3, spec 015) | tampons d'extinction de 66 Mo à 1440p ; grille de lumières en cascades lisible par les effets ; volume d'irradiance du brouillard lisible ; masque de réactivité et vecteurs de mouvement des couches réduites (spec 032) | 22, 24 |
| Ciel et météo (spec 024) | les particules lisent vent, humidité, brouillard ; elles ne les calculent pas (DEC-334) | 15 |
| Cuiseur d'assets (P4) | import VDB dans le cuiseur ; format de cache de volume | 20 |
| Spec 026 | langage d'effet en tables de données ; compactage stable ; bornes calculées ; état de 32 à 40 octets ; trois voies de grille ; quatre niveaux de détail choisis par aire | 16 à 18, 23 |
| Conseil (DEC-199) | liste de brevets de 14.1 ; avis sur AVBOIT et son arrêt anticipé | 14, 22.3 |

## 28. Où le reste se range, et bancs ajoutés

Sans changement par rapport à 002 §7. Ajouts : import VDB et cache de volume en **P4** (cuiseur) ; clipmaps
de fumée et grille de lumières en cascades en **P3** (spec 015) ; tri de paires et atomiques en **P2**.

Bancs ajoutés par cette partie (ceux de 009 §21 s'y ajoutent) :

| Banc | Question | Mesure |
|------|----------|--------|
| `prep-oit-particules` | AVBOIT avec et sans sortie anticipée, WBOIT, chemin en calcul exact ; variantes d'atomiques sans attente | ms, Mo, erreur FLIP-image sur une nappe de fumée ; reprise de B7 |
| `prep-lumiere-particules-grille` | lecture dans la grille en cascades, éclairage à cadence propre, occlusion volumétrique par clipmap | ms, bruit, erreur contre une marche de rayon |
| `prep-rendu-adaptatif` | résolution choisie par aire estimée, rastérisation en calcul des particules d'un pixel | ms, surdessin, erreur FLIP-image |

## 29. Ce qui n'est pas vérifié

- **Brevets.** Revendication 1 de US 12,651,098 lue en extrait **coupé** ; celles de US 6,989,840,
  US 9,646,412, US 8,633,948 viennent d'extraits de recherche. Aucune revendication dépendante n'est
  lue, aucun suivi d'état juridique (paiements, procédures). **Aucun avis juridique.** Brevet
  d'AVBOIT, de WBOIT, de MBOIT : recherches sans résultat, **pas une preuve**. Brevet de
  l'occlusion volumétrique de SEED : non cherché.
- **Chiffres d'éditeur** : EmberGen 2, ZibraVDB, JangaFX (objectifs, estimations). **Aucun** n'est repris
  comme mesure.
- **Chiffres d'un seul auteur** : bancs MPM, forge-sort, tri de GSeurat. Matériel donné quand il existe ;
  aucun n'est sur nos plateformes cibles hors Apple M4 Pro pour le tri.
- **GTA 6** : aucune source technique sur les effets ; le feu en sprites vient d'un commentaire de
  seconde main.
- **Non cherché** (budget non épuisé, contexte limité) : GPU Apple et Metal 4 (atomiques flottants,
  shaders de maillage, ressources creuses) ; éclairs et distorsion de chaleur (003 §3.12, 3.13 restent des
  inférences) ; réseau (3.17) ; décalques sur maillage animé 2024-2026 ; particules sur processeur en
  SIMD (bibliothèques Rust, licences) ; « Gotta Be Less Than 2ms » et « Realtime Fluid Simulation:
  Projection » de JangaFX ; diapositives de Frostbite (003 §3.1) ; Wicked Engine 2017 ; HPG et EGSR 2026
  (programmes non parcourus) ; GDC 2026 des effets de Ghost of Yōtei (résumé seul).
- **Licences non lues** : dépôts MPM, LucidRaster, Interval Shading (MIT annoncé par la page),
  PlayCanvas, vdb et openvdb-rs (annoncées MIT et Apache-2.0 par leurs pages).
- **Dates** : GPU Gems 3 (2007), WWDC 2020, DOOM 2016 sont anciens ; les autres sources vont de 2024
  à 2026-12.

## 30. Questions pour le mainteneur

Format : question simple ; **A** (recommandé) ; **B**. Aucune ne reprend une décision déjà prise.

1. **Q — Quelle forme de grille creuse pour DEC-200 ?** A (recommandé) : clipmaps emboîtées comme base,
   briques creuses écrites par le GPU pour les grands panaches, grille dense réduite pour le processeur —
   pire cas borné et accès constant, hors de la revendication 1 de US 9,940,689 (lue), 1 ms pour environ
   0,39 M de voxels chez SEED. B : briques creuses seules (mémoire proportionnelle à la matière, mais
   indirection et plafond de tuiles).
2. **Q — Ajouter à la liste du conseil (DEC-199) les brevets US 12,651,098, US 2026/0397691, US 9,646,412 et
   la demande de transparence par pointillé ?** A (recommandé) : oui, avant tout code de FLIP, de MPM
   sur arbre ou de mémoire de tuile à k couches — le brevet FLIP creux est accordé depuis 2026-06-09.
   B : attendre le début de P6.
3. **Q — Le langage d'effet de DEC-297 : un programme par effet, ou des noyaux par famille avec des
   expressions en données ?** A (recommandé) : noyaux par famille et tables de données — évite l'explosion
   vue chez Enshrouded (6 787 pipelines, 30 minutes de compilation). B : un programme par effet avec cache
   de pipelines.
4. **Q — Cible de mémoire par particule (001 Q-16) : 32 à 40 octets, un tampon, mouvement déduit ?**
   A (recommandé) : oui — 3 à 6 fois moins que l'app de référence, au niveau de l'objectif de JangaFX
   (environ 48 o). B : 64 octets de confort, mouvement stocké.
5. **Q — Format du cache de simulation : format à nous (briques, delta temporel, entropie) ou
   réseau de neurones (NeuralVDB) ?** A (recommandé) : format à nous, sans réseau — même logique que
   DEC-332 pour les textures ; barre à passer : 12 fois (10,6 Go → 879 Mo). B : NeuralVDB (140,9 fois
   publié sur des densités, mais entraînement par image).

## Sources de cette partie

Diapositives : Drobot, AVBOIT, SIGGRAPH 2025 ; Sousa, « Fast as Hell », SIGGRAPH 2025 ; Lewin, Vaporwave,
GPC 2025 ; Feller, GPC 2025 ; Hammer et Lazarek, GDC 2026. Documentation : Apple (blocs d'image,
transparence sans ordre, WWDC 2020, spécification du langage Metal 2026-06-04) ; GPU Gems 3 ch. 23.
Articles : LucidRaster (arXiv 2405.13364) ; Interval Shading (PACMCGIT 2024) ; NeuralVDB (ACM TOG 2024).
Autres : Unity (2023-01-20) ; Courrèges (2016) ; 80.lv (2017) ; blogs sur le rendu en calcul (2020, 2026).
