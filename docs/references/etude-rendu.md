# Étude du rendu : lumière, géométrie, ciel (état de l'art au 18 novembre 2026)

Étude de recherche et développement (DEC-138 point 4, DEC-140), écrite avant P2. Elle réunit
trois rapports : la lumière (indirecte, ombres, occlusion, reflets, HDR), la géométrie
(niveaux de détail, HLOD, géométrie virtualisée, végétation) et le ciel (atmosphère, nuages,
brouillard, météo). Elle dit ce que P1, P2 et P3 doivent prévoir dès maintenant, et elle sert
d'entrée à P3c, P4, P6c et P10.

## Comment lire ce document

Chaque affirmation porte une marque :

- **source** : lue dans une page, un article, une présentation ou un fichier du dépôt, dont le
  lien ou le titre est donné ;
- **inférence** : mon raisonnement à partir de sources, pour notre moteur ; à confirmer par un
  banc ;
- **non vérifié** : lu dans un résumé, connu de mémoire, page inaccessible, ou introuvable.
  À traiter comme une piste, jamais comme un fait. Un « non vérifié » reste « non vérifié »
  même quand il paraît plausible.

Règle sur les chiffres : **aucun chiffre ci-dessous n'a été mesuré sur notre moteur, ni sur le
M2 Max.** Les chiffres publiés viennent d'autres machines, nommées chaque fois. Les chiffres
du moteur web (Trillion3D) sont ceux de ce moteur, sous WebGPU : ils servent d'indice, pas de
budget. Tout chiffre à nous viendra d'un banc de `bench/`, avec la machine, la commande et le
commit. Unreal n'est nommé que pour comparer : rien de son code, de ses noms ni de ses
valeurs n'entre dans une recommandation (DEC-071).

Date de la recherche : 2026-11-18. Ce qui est récent et ce qui est dépassé est dit au fil du
texte.

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

### 1.1 Les décisions qui cadrent l'étude

| Décision | Ce qu'elle impose à cette étude |
|----------|---------------------------------|
| DEC-069 | Le moteur rend plus d'images par seconde qu'Unreal, pour une image plus belle. Ce qu'Unreal atteint est le minimum. |
| DEC-071 | Rien n'est repris d'Unreal ni de ce que Trillion3D tient d'Unreal. Les simplificateurs, les valeurs et les noms sont à nous. |
| DEC-130 | Tout gain lisible compte, il n'y a pas de seuil de 10 %. Les candidats se départagent par un banc, au-delà du bruit. |
| DEC-138 (1) | P3c conçoit une lumière indirecte dynamique **sans rayons matériels** (sondes, passes à l'écran), l'occlusion ambiante et les reflets. C'est le chemin principal de la machine de référence. P10 garde le niveau à rayons et dit ce qu'il remplace. Le précalcul reste une option pour les appareils modestes et le web. |
| DEC-138 (2) | Niveaux de détail classiques et simplificateur à nous, au cook (P4). Niveaux de détail pour ce que la géométrie virtualisée ne prend pas (personnages animés, transparence, feuillage). P10 dit comment la géométrie virtualisée traite feuillage, objets animés et relief ajouté. |
| DEC-138 (3) | Un moteur de ciel (`ciel-et-atmosphere.md`, P3c) qui fait au moins tout ce que fait Trillion3D, en plus puissant et moins cher, avec des options de réalisme poussé, chacune un réglage par niveau de rendu (T-REG-2). Rien n'est recalculé quand le ciel ne change pas (D16). |
| DEC-139 | Terrain, végétation (P6c) et particules (P6b) ont leur chantier. |
| DEC-141 | La machine de référence est un **plancher, jamais un plafond**. Chaque design dit comment son système monte avec la machine. Il y a un niveau sans plafond. Le niveau des rayons (P10) est le chemin principal là où le matériel les accélère. Ce qui ne s'exécute pas ici s'écrit « conçu sans être mesuré ». |

### 1.2 La question

> Pour la lumière, la géométrie et le ciel, quelle combinaison de techniques, sur la machine de
> référence (MacBook Pro M2 Max, Metal), bat Unreal en vitesse et en beauté, laisse la porte
> ouverte aux machines bien plus puissantes, et qu'est-ce que P1, P2 et P3 doivent prévoir
> pour que ce choix ne soit pas fermé par erreur avant d'être mesuré ?

La réponse en une phrase : **un chemin principal sans rayons matériels, qui ne refait rien
quand rien ne change, bâti sur une seule représentation de la scène (des paquets de 128
triangles) ; des mesures sur le M2 Max avant de figer les formats ; et pour chaque système une
règle de montée vers les machines de pointe.**

---

## 2. L'état de l'art

### 2.0 Ce que sait faire la machine de référence

Ces faits sont communs aux trois sujets. Ils sont réunis ici une fois.

Source principale : les tables des capacités de Metal d'Apple
(https://developer.apple.com/metal/capabilities/, consultées en octobre 2026 pour la
géométrie ; vues par une recherche pour la lumière, à relire directement avant chaque design).
Le M2 est de la famille « Apple8 » ; le M3 et le M4 sont de la famille « Apple9 ». **source**

| Capacité | À partir de | M2 Max ? |
|---|---|---|
| Mesh shaders (un programme qui décide quels paquets de triangles garder, un autre qui les fabrique) | Apple7 | oui **source** |
| Dessin de mesh lancé par le GPU (arguments indirects, tampons de commandes indirects contenant des dessins mesh) | Apple9 | **non** **source** |
| Dessin et calcul indirects ordinaires | Apple3 | oui **source** |
| Atomiques 64 bits, minimum/maximum, tampons et textures | Apple8, **macOS seulement** | oui, sur Mac **source** |
| Toutes les atomiques 64 bits | Apple9 | non **source** |
| Atomiques sur textures 32 bits | Apple6 | oui **source** |
| Entiers 64 bits en calcul | Apple3 | oui **source** |
| Textures et tampons « épars » (pour le streaming) | Apple6 ; placement en Apple8 | oui **source** |
| Rayons dans le calcul (l'API de rayons de Metal, sur les unités ordinaires) | Apple6 | oui **source** |
| Unité de rayons dédiée | Apple9 (M3 et après) | **non** : **source** pour le communiqué d'Apple du 30 octobre 2023 qui l'annonce comme nouveauté du M3 ; que le M2 n'ait aucune aide, **inférence** forte (aucune page lue ne le dit en toutes lettres) |
| Accès direct au stockage matériel des résultats d'intersection | Apple9 | non **source** |
| Garantie de progression entre groupes de threads | Apple11 | non **source** |
| Metal 4 (tables d'arguments, barrières de commandes, tenseurs) | Apple7 | oui **source** |

Conséquences, communes aux trois sujets :

1. **Le dessin par mesh shader ne peut pas être « décidé par le GPU » sur M2 Max.** Le GPU
   peut éliminer des paquets dans le premier programme (l'object shader), mais le nombre et la
   forme des dessins sont fixés par le processeur, ou on retombe sur calcul + dessin indirect
   classique. **inférence** tirée du tableau.
2. **La rastérisation « à la main » (en calcul), avec écriture atomique 64 bits
   « profondeur + identifiant, on garde le plus proche », est possible sur M2 Max sous macOS.**
   Elle ne l'est pas sur iPad ou iPhone de cette génération. **inférence** tirée du tableau ;
   la vitesse n'est pas donnée par Apple.
3. **Pas de threads persistants.** Tout algorithme où un groupe de threads attend qu'un autre
   ait fini peut se bloquer sur Apple. La traversée d'une hiérarchie se fait par **niveaux**
   (un lancement par niveau) ou par files à compteurs. **source** pour la limite ;
   **inférence** pour la conséquence (la spec d'Unreal du dépôt, EX-7, arrive à la même).
4. **Rayons et mesh shaders ne se combinent pas dans une même passe de dessin** (note 6 du
   tableau d'Apple). **source** Les passes sont séparées.
5. **Pas d'unité de rayons avant M3.** Des rayons dans l'API de Metal tournent sur les unités
   ordinaires : plus lents que sur M3 et après, ou que sur NVIDIA, avec un coût dominé par la
   divergence (rayons qui partent dans toutes les directions). **inférence**
6. **Le GPU d'Apple est « à tuiles » : il découpe l'écran en tuiles et garde le travail de
   chaque tuile sur la puce.** **source** (documentation Apple, généralités). Écrire un numéro
   de triangle par pixel (visibility buffer) y est naturel ; l'atomique 64 bits en calcul
   passe en revanche par la mémoire principale. **inférence**
7. **Aucun coût publié sur M2 Max** pour les mesh shaders, la rastérisation logicielle, les
   sondes de lumière, les nuages. Tout vient de nos bancs. **non vérifié** (rien trouvé).

### 2.1 La lumière

#### 2.1.1 Vocabulaire minimal

- **Lumière indirecte, ou illumination globale (GI)** : la lumière qui a rebondi avant
  d'arriver. Elle éclaire l'ombre d'un mur, teinte un sol blanc près d'un mur rouge.
- **Rayon** : une ligne droite lancée depuis un point pour savoir ce qu'elle touche.
- **Bruit et débruiteur** : avec peu de rayons par pixel l'image est granuleuse ; le
  débruiteur combine les images précédentes et les pixels voisins pour lisser.
- **Sonde** : un point de mesure de la lumière placé dans la scène (ou sur l'écran) ; les pixels
  voisins interpolent les sondes pour obtenir leur lumière à bas prix.
- **Fuite de lumière** : de la lumière qui traverse un mur parce qu'une sonde de l'autre côté
  est lue par erreur. Le défaut classique des sondes.
- **Espace écran** : ne se sert que de ce que l'écran montre déjà. Rapide, aveugle à ce qui
  est hors champ ou caché.
- **Champ de distance signée (SDF)** : une grille 3D qui dit, en chaque point, la distance à
  la surface la plus proche ; un rayon peut avancer par grands pas sûrs.
- **ReSTIR** : pour chaque pixel, on garde quelques bons candidats de lumière tirés au hasard
  et on les échange avec les voisins et l'image précédente.
- **Chemin tracé (path tracing)** : on simule toute la lumière par rayons, sans astuce. C'est
  la référence de vérité, trop chère pour l'image de jeu sur notre machine.

#### 2.1.2 Sondes en grille (DDGI, volumes d'irradiance)

On remplit l'espace de sondes en grille. Chaque sonde garde la lumière reçue dans toutes les
directions, plus un petit tableau de distances pour la visibilité. À chaque image une partie
des sondes lance quelques rayons et met à jour sa mémoire. Un pixel lit les sondes autour de
lui.

- Référence : Majercik, Guertin, Nowrouzezahrai, McGuire, « Dynamic Diffuse Global
  Illumination with Ray-Traced Irradiance Fields », JCGT 2019 : ajoute une visibilité
  dynamique pour limiter les fuites. **source** (NVIDIA Research, résumé)
- Les fuites restent le défaut connu : « DDGI Resampling » (2021) note qu'une scène difficile
  garde des fuites visibles malgré les corrections ; la documentation des volumes de sondes
  d'Unity recommande des murs plus épais et des volumes d'ajustement manuels sans tout
  régler. **source**
- L'implémentation de NVIDIA (RTXGI) est sous la « NVIDIA RTX SDKs License » : pas une
  licence de notre liste blanche. **source** On réécrit la technique à partir du papier, sans
  reprendre le code. **inférence** sur la marche à suivre.
- Qualité : lumière douce à grande échelle, pas de détails fins (contacts, coins). **inférence**
- Coût : indépendant de la résolution d'écran (on paie les sondes et la lecture par pixel).
  Aucun chiffre trouvé. **non vérifié**
- Stabilité près d'objets mobiles : bonne, les sondes vivent dans le monde. **inférence**
- Sur GPU Apple : très adapté (passes de calcul simples, mémoire sur puce) ; les rayons de mise
  à jour se lancent dans un champ de distance ou une structure logicielle. **inférence**

#### 2.1.3 GI à l'écran et cascades de radiance

- **GI à l'écran (SSGI)** : de courts rayons dans le tampon de profondeur. Bon marché,
  excellent pour les contacts, mais la lumière qui sort du cadre fait disparaître l'éclairage
  indirect qu'elle donnait. **inférence/non vérifié** (connaissance générale). Complément
  local, pas base.
- **Cascades de radiance** (Alexander Sannikov) : des sondes à plusieurs échelles, serrées et
  regardant peu loin dans beaucoup de directions fines, éloignées et regardant loin dans peu
  de directions grossières, puis fusion. Lumière précise, sans bruit aléatoire. Chiffres
  publiés, tous **hors 3D temps réel** : 0,3 ms sur GTX 970 pour la démonstration d'origine
  (presse technique 80.lv, sans dire si c'est en 2D) ; 1,85 ms en 512×512 et 7,67 ms en
  1024×1024 sur un portable RTX 3080, **en 2D** (« Holographic Radiance Cascades »).
  **source** (citées avec réserve). Une version 3D existe (« Split Radiance Cascades »,
  Freeman et Sannikov, arXiv 2505.02041) : **source**, chiffres non lus. Une thèse de
  Chalmers la combine avec une GI à l'écran : **source**, sans millisecondes.
  Conclusion : prometteuse pour la stabilité ; son coût en 3D à 1440p/4K n'est **pas établi**
  (**non vérifié**). Candidate à mesurer en P3c/P10, pas choix initial.

#### 2.1.4 Surfels

On sème sur les surfaces visibles de petits disques qui accumulent la lumière dans le temps ;
on les crée et supprime selon la caméra pour garder une densité à peu près constante.

- Référence : Halén, Hayward, Brinck, Bei, « Global Illumination Based on Surfels », EA SEED,
  SIGGRAPH 2021 : rayons matériels + surfels, aucun précalcul, pas de UV spéciales ; traite
  personnages animés et transparence. **source** Coûts : **non vérifié**.
- Atouts : sans UV, sans précalcul ; naturel pour partager un cache entre GI diffuse, reflets
  rugueux et lumières nombreuses. **inférence**
- Défaut : un mouvement de caméra rapide laisse un temps d'accumulation ; il faut un recyclage
  rigoureux. **inférence**
- Sur Apple : possible avec des rayons de mise à jour logiciels. **inférence**

#### 2.1.5 Cône voxel

On convertit la scène en petits cubes avec lumière puis on trace des cônes dans la grille
(Crassin et al., 2011). Mémoire importante, fuites à travers les murs fins, coût qui monte
avec la résolution ; abandonné au profit des sondes ou des SDF. **non vérifié** (connaissance
générale). **Non retenu.**

#### 2.1.6 Champs de distance et cache de surface (la voie du Lumen « logiciel »)

Un rayon avance dans une grille de distances (par objet, puis une grille globale en couches
emboîtées autour de la caméra, de plus en plus grossières) ; au point touché, on lit la
lumière d'un cache de surfaces éclairées.

- Unreal : décrit par `docs/specs/illumination-globale.md`. **source** (fichier). Epic dit
  s'être donné 4 ms pour GI et reflets ensemble sur console à 60 images par seconde et avoir
  choisi le lancer logiciel pour ce budget. **source** (blog technique Fortnite, Epic)
- Godot : SDFGI, GI par SDF en cascades, présentée comme indépendante de la taille du monde ;
  des utilisateurs la disent faible en scènes mixtes intérieur/extérieur. **source** pour la
  doc ; **non vérifié** pour les plaintes.
- **AMD FidelityFX Brixelizer GI** : GI par SDF, **licence MIT**, HLSL (modèle 6.6), GI diffuse
  et spéculaire débruitée depuis le G-buffer ; présentation GDC 2024. **source** (GPUOpen).
  Référence à lire, pas à porter telle quelle.
- Le moteur web fait déjà cette voie (SDF par maillage, clipmaps, cache de surface, sondes
  monde, sondes écran, occlusion courte portée). Ses mesures : sondes écran 2,29 à 5,16 ms,
  réflexions 0,01 à 5,08 ms, sur M2 Max, à l'échelle 0,5 de 4112×2294, en WebGPU. **source**
  (`docs/references/trillion3d-lumiere-et-reflets.md` §1, §4, §10). **Mesures du moteur web,
  pas du nôtre.** Son architecture vient de la filiation avec Unreal et ne se reprend pas.
- Qualité : bon en grande scène, sensible aux murs minces (le champ est une approximation) ;
  fuites réelles que Lumen combat par des biais « qui se compensent » (spec, CL-1, CL-2).
  **source**
- Sur Apple : possible, atomiques 64 bits sur M2 sous macOS (spec). **source**

#### 2.1.7 Caches de radiance par hachage (SHaRC, NRC)

La lumière est gardée dans une table de hachage indexée par position et direction : la
mémoire ne sert que là où l'on regarde, et un chemin de rayon s'arrête dès qu'il trouve une
entrée.

- RTXGI 2.0 de NVIDIA ajoute **SHaRC** (hachage spatial) et **NRC** (cache neuronal).
  **source** NRC est dit expérimental, exige du matériel NVIDIA (tenseurs, **inférence**),
  inutilisable sur M2 Max, licence propriétaire. **source**
- SHaRC est reproductible en calcul sur Apple sans rayon matériel (**inférence**) ; sa licence
  exacte est **non vérifiée**, à lire avant de regarder son code.
- Défauts : collisions de hachage et quantification donnent du bruit structuré si mal réglés.
  **non vérifié**

#### 2.1.8 Tableau récapitulatif (jugements, pas des mesures)

| Technique | Qualité | Fuites | Près d'objets mobiles | Mémoire | Fit M2 Max |
|---|---|---|---|---|---|
| Sondes en grille | douce, sans détail fin | moyennes à fortes (**source**) | bonne (**inférence**) | faible | très bon (**inférence**) |
| GI à l'écran | locale, excellente aux contacts | pas de fuite, trous hors écran | bonne | nulle | bon en complément (**inférence**) |
| Cascades de radiance | très propre en théorie | faibles (**inférence**) | très bonne (**inférence**) | moyenne | à mesurer |
| Surfels | bonne, sans UV | faibles à moyennes | moyenne (recyclage) | moyenne | bon (**inférence**) |
| Cône voxel | moyenne | fortes (**non vérifié**) | moyenne | forte | non retenu |
| SDF + cache de surface | bonne en grande scène | réelles (**source**) | difficile, traînées (**source**, difficultés D-26/D-27 du moteur web) | forte | bon mais lourd à maintenir |
| Cache par hachage | bonne si convergé | faibles | bonne | proportionnelle | reproductible (**inférence**) |

#### 2.1.9 Rayons matériels ou en calcul, ReSTIR, chemin tracé

- Sur M2 Max, des rayons dans une structure d'accélération Metal passent par les unités
  ordinaires. En petit nombre (reflets de miroir, ombres dures, vérifications de visibilité),
  oui ; pour un chemin tracé complet à 1440p, non. **inférence**
- Dans Unreal, le lancer matériel sur Mac exige le niveau de shader le plus récent (M2 ou plus,
  macOS 15) et son backend Metal ne déclare ni construction asynchrone ni table persistante.
  **source** (spec, LUM-F9)
- **ReSTIR DI** (Bitterli et al., 2020) : lumière directe avec très nombreuses lumières par
  rééchantillonnage. **non vérifié** (connu mais pas relu). RTXDI, la bibliothèque de NVIDIA,
  est sous licence NVIDIA. **source**
- **ReSTIR GI** (Ouyang, Liu, Kettunen, Pharr, Pantaleoni, HPG 2021) : lumière indirecte
  multi-rebonds ; erreur réduite de 9,3× à 166× par rapport au chemin tracé simple à un
  échantillon par pixel. **source** (NVIDIA Research). **Les brevets sont une question
  ouverte** (un forum NVIDIA la pose ; la réponse n'a pas été lue) : **non vérifié**. Voir
  « Questions pour le mainteneur ».
- **ReSTIR PT** (Lin, Kettunen, Bitterli, Pantaleoni, Yuksel, Wyman, SIGGRAPH 2022, fondé sur
  « GRIS ») ; version améliorée dans ACM TOG en 2026. **source** (NVIDIA Research)
- Coût sur M2 Max : **non vérifié**. **inférence** : la méthode lit et écrit beaucoup de mémoire
  par pixel et tire beaucoup de rayons ; hors de portée à 1440p/60+ images par seconde sans
  matériel de rayons.
- **Cyberpunk 2077 « Overdrive »** : lumière directe par ReSTIR DI, indirecte par ReSTIR GI
  « entièrement tracée par chemins », remplace reflets écran, occlusion écran et anciennes GI
  par un seul algorithme (NVIDIA, GDC 2024, session GDC1002). **source** (titre et résumé).
  Performance rapportée : moins de 20 images par seconde en 2160p sur RTX 4090, environ 100
  avec DLSS 3. **source** (presse, à prendre avec réserve). Alan Wake 2 : rien trouvé.
  **non vérifié**
- **Leçon** : le chemin tracé en temps réel demande un GPU très haut de gamme à matériel de
  rayons et un débruiteur appris. Il fixe la **référence de qualité** à viser, pas un chemin
  exécutable sur M2 Max. **inférence**

#### 2.1.10 Débruitage

- SVGF, ReBLUR/ReLAX (NVIDIA), DLSS Ray Reconstruction : le débruiteur appris de NVIDIA remplace
  plusieurs filtres à la main et réduit les traînées (**source** pour Cyberpunk) ; détails
  techniques **non vérifié**. DLSS est du matériel NVIDIA : « conçu sans être mesuré ».
- **MetalFX en Metal 4** : une API d'upscaler « avec débruitage » intègre le débruitage au
  sur-échantillonnage pour réduire les rayons nécessaires (WWDC25, session 211 « Go further
  with Metal 4 games »). **source** Metal 4 demande un M1/A14 et plus. **source** Reste
  **non vérifié** : qu'il tourne sur M2 Max, son coût, ses entrées (profondeur, vecteurs,
  albédo, normale, rugosité). Une note mentionnait un « masque de force de débruitage » dans
  un index marqué WWDC 2026, non rattaché à WWDC25 : **non vérifié**.
- **Contrat pour tout débruiteur, le nôtre compris** : un tampon de données (albédo, normales,
  rugosité, profondeur, vecteurs de mouvement) **séparé de la lumière bruitée**. **inférence**

#### 2.1.11 Occlusion ambiante (AO)

L'AO assombrit les creux et les coins ; elle compense ce que la GI à faible résolution ne voit
pas.

- **GTAO** (Jimenez et al., 2016, « Practical Realtime Strategies for Accurate Indirect
  Occlusion ») : plus proche du vrai que l'ancien SSAO. **source** (via la page XeGTAO)
- **XeGTAO** (Intel GameTechDev), HLSL, **licence MIT**, dépôt archivé. Mesures publiées par
  Intel, préréglage « high », pleine résolution : environ 1,4 ms en 3840×2160 sur RTX 3070 ;
  environ 0,56 ms en 1920×1080 sur RTX 2060 ; environ 2,39 ms en 1920×1080 sur GPU intégré
  Intel de 11e génération ; l'option de normales courbées ajoute environ 25 %. **source**
  Rien à 1440p ; extrapoler donne environ 1 ms sur la 2060 (calcul grossier, **inférence**).
- L'AO par rayons est plus juste et plus chère ; Overdrive la remplace par la GI complète.
  **source** L'occlusion courte portée dans les sondes (moteur web) existe aussi. **source**
- **Recommandation** : GTAO avec normales courbées comme AO de base de P3c ; à demi-résolution
  avec filtre de montée si le banc le permet. Écrite à notre manière (nos noms, notre graphe
  de rendu). **inférence**

#### 2.1.12 Reflets

- **SSR** (reflets à l'écran) : un rayon marche dans la profondeur. Net, bon marché, limité à
  l'écran. **non vérifié** (connaissance générale)
- **SSR stochastique** (Stachowiak et Uludag, SIGGRAPH 2015, Frostbite) : directions selon le
  lobe du matériau, demi-résolution ou moins, réutilisation des rayons voisins, filtrage dans
  l'espace puis le temps ; employé dans Mirror's Edge Catalyst. **source**
- **Chaîne hybride** : écran, puis rayons dans le champ de distance ou la structure
  d'accélération, puis sondes, puis environnement. C'est la forme de la chaîne du moteur web
  (7 étages avec rugosité et seuils) **source**, et de Lumen (spec §4.1.8) **source**.
- **Reflets rugueux** : le coût monte avec la rugosité. Le moteur web a mesuré que la limite
  pratique du tracé est vers 0,4 de rugosité, au-delà de quoi les sondes diffuses suffisent.
  **source** (`trillion3d-lumiere-et-reflets.md` §5). Ses difficultés D-19 à D-27 sont des cas
  de test (miroir sous une voiture, grain sur route mouillée, traînée derrière une roue).
  **source**
- **Débruitage** : l'historique doit être lu à l'endroit où le reflet « se trouvait »
  (reprojection du point virtuel), pas où est la surface. **source** (D-23 du moteur web)

#### 2.1.13 Précalcul, appareils modestes et web

- **Cartes de lumière** (lightmaps) : la lumière cuite dans une texture ; précise, gratuite à
  l'exécution, statique, exige des UV sans recouvrement. **non vérifié** (connaissance
  générale)
- **Sondes cuites** : irradiance cuite en grille (Unity APV) ; fuites et réglages manuels
  documentés. **source**
- Raisons de le garder : le web et les appareils modestes (cible d'export, AGENTS.md), un niveau
  de rendu bas, une base de référence.
- **Recommandation** : pas de second système. **Une interface « lumière indirecte » avec deux
  fournisseurs** : sondes mises à jour dans le temps et sondes lues depuis un fichier. Une sonde
  cuite est une sonde dont la mise à jour est coupée. **inférence**

#### 2.1.14 Ombres, matériaux, nombreuses lumières

- **Ombres de contact** : un rayon court à l'écran vers chaque lumière ; le moteur web a une
  version (8 pas, bruit de gradient entrelacé). **source** Elles comblent les petites échelles
  que les cartes d'ombre manquent.
- **Un seul calcul d'ombre, partagé** : la GI lit l'éclairage direct déjà calculé ; Lumen
  recalcule ses propres ombres pour la surface cache (LUM-F13). **source** (spec) À éviter.
  **inférence**
- **Ombre du ciel** : sans elle, un intérieur éclairé par le ciel seul paraît trop clair ; le
  moteur web la fait par SDF. **source**
- **Matériaux** : le cache stocke l'**irradiance** (lumière reçue), pas la couleur finale, pour
  que l'albédo et la rugosité changent sans refaire le cache. **inférence** Le moteur web a des
  cas de test utiles (anneaux dans un reflet net par précision du sinus, D-2). **source**
- **Nombreuses lumières** : éclairage par grappes (l'écran et la profondeur sont découpés en
  cellules qui gardent la liste des lumières qui les touchent ; le moteur web : cellules de 64
  pixels, 32 tranches, 64 lumières par cellule). **source** C'est T-RND-4 (MUST en P3).
  ReSTIR DI donne un coût presque indépendant du nombre de lumières (principe cité par la spec,
  §13 ; détails **non vérifié**). Essai du moteur web : 39,9 → 17,9 ms avec 32 lumières
  échantillonnées, sur la scène Emerald en caméra mobile, module désactivé par défaut.
  **source** (**mesure du moteur web**). Sur M2 Max, un ReSTIR DI dont la visibilité vient de
  cartes d'ombre (pas de rayons) est possible ; gain à mesurer. **inférence**

#### 2.1.15 Sortie HDR sur Apple

- Pour afficher au-delà du blanc standard : couche Metal avec espace de couleur linéaire
  étendu, format flottant 16 bits (RGBA16Float) et le drapeau `wantsExtendedDynamicRangeContent`
  sur la couche ; sans le drapeau, les valeurs étendues sont écrêtées ; pour du 10 bits PQ :
  espace `itur_2100_PQ` avec le même drapeau. **source** (documentation Apple « Performing your
  own tone mapping » ; forum Apple)
- Un fil du forum se demande si `CALayer.preferredDynamicRange` remplace le drapeau ; le
  drapeau n'est pas déprécié ; la question reste ouverte. **source** L'application ne contrôle
  pas la luminance globale de l'écran intégré. **source** (ingénieur Apple, forum)
- La crête de l'écran du MacBook Pro (de l'ordre de 1000 à 1600 nits) : **non vérifié** ; elle
  se lit à l'exécution par `maximumExtendedDynamicRangeColorComponentValue` (existence de la
  propriété : **source**).
- **Recommandation** : chaîne en lumière linéaire flottante jusqu'au dernier étage ; la
  tonalité est un module qui sait sortir SDR ou EDR ; blanc de référence et crête viennent de la
  machine à l'exécution, jamais de constantes (règle n° 4). **inférence**

#### 2.1.16 Les faiblesses de Lumen à battre (spec `illumination-globale.md`, §§ 9, 11, 12)

| Faiblesse | Ce que nous faisons à la place |
|---|---|
| Coût de fond constant sur scène immobile : une fraction fixe de l'atlas réécrite à chaque image (LUM-F1), sondes écran retracées à chaque image (LUM-F2) | arrêt par convergence (§ 2.1.17) |
| Gestion de la scène pilotée par le CPU avec retours GPU en retard (LUM-F3) | tout décidé par le GPU, file de demandes sans attente |
| Permutations de shaders par matériau (LUM-F4) | aucune capture de carte par matériau ; compilation avant le chargement (C-3) |
| Trois ou quatre représentations qui doivent concorder (LUM-F5) | une seule représentation pour les rayons |
| Reconstruction totale sur changement de format, taille d'atlas ou pré-exposition (LUM-F6, F11) | réglages applicables à chaud (EX-12), éclairage indépendant de l'exposition |
| Scène de rayons reconstruite à chaque image (LUM-F7) | mise à jour différentielle, avec budget |
| Retard de l'éclairage non borné de façon lisible (LUM-F14) | un seul étage temporel lisible, avec indicateur de progression exposé en commande |
| Surface de réglage énorme (LUM-F15) | peu de réglages déclarés, par niveau |
| Fuites, traînées, auto-ombres (CL-1, CL-10, CL-11) | tests de non-régression dérivés des difficultés D-12, D-26, D-28, D-29 du moteur web |
| Monde ouvert limité par des clipmaps (LUM-F12, CL-4) | cache par hachage ou cascade qui suit la caméra sans plafond dur |

Ce que Lumen fait bien et que nous gardons : priorisation par âge et distance, hiérarchie de
rayons (écran, proche, lointain, cache), sondes mutualisées avec échantillonnage d'importance,
cache monde réutilisé. **source** (spec § 13)

#### 2.1.17 L'image immobile à coût quasi nul

C'est la zone où nous battons Lumen par conception. Le moteur web a déjà une image « tenue »
après convergence (motifs `held`, `taaConverging`, `screenProbes` ; une scène sans mouvement
redessine zéro page d'ombre). **source** C'est une notion du mainteneur à reprendre comme
exigence, avec son test. Exigences proposées (**inférence**) :

1. une **notion de convergence** mesurable par pixel et par sonde (variation sous un seuil
   pendant N images) ; tout convergé, la passe est sautée et l'image précédente est
   représentée telle quelle ;
2. une **invalidation par événement** : un objet bouge, une lumière change, le soleil bouge, le
   matériau change : le système sait quelles sondes sont périmées, et seulement celles-là
   (EX-1, EX-2, EX-15 de la spec) ;
3. un **éclairage stocké indépendant de l'exposition**, ou à échelle explicite ;
4. un **cache sauvegardable** : un projet fige l'éclairage d'une scène au repos dans un
   fichier, sans temps de convergence visible au chargement ;
5. un banc `scene-immobile-gpu` (C-5) avec GI active.

Une caméra qui bouge dans une scène fixe ne peut pas être gratuite, mais ne doit payer que les
nouvelles sondes visibles. **inférence**

#### 2.1.18 Comment la lumière monte sur une machine plus puissante (DEC-141)

- **Rayons matériels (M3 et après, NVIDIA, AMD)** : le niveau de P10 devient le **chemin
  principal** là où le matériel les accélère. Rayons réels pour la GI diffuse, les reflets
  nets, les ombres difficiles et la lumière des émetteurs ; les sondes de P3c deviennent des
  caches de radiance qui alimentent les rayons (c'est ce que P10 doit écrire dans « ce qu'il
  remplace »). **inférence**
- **Plus de calcul** (plus de cœurs GPU, plus de mémoire) : plus de sondes, des cascades plus
  fines, plus de rayons par image, résolution pleine des passes à l'écran, plus de lumières
  avec ombres, historique plus long. Aucun plafond écrit : chaque budget est un réglage dont le
  défaut vient des faits de la machine (DEC-141). **inférence**
- **ReSTIR et débruiteur appris** : candidats du niveau sans plafond, **après** la question des
  brevets ; sur NVIDIA, DLSS Ray Reconstruction est « conçu sans être mesuré ». **inférence**
- **Chemin tracé** : toujours le rendu de référence hors temps réel (T-RND-18), et, sur une
  machine de pointe, un mode image par image de très haute qualité. **inférence**
- **Écrans** : plus de pixels et plus de cadence demandent de réduire le coût par pixel : la GI
  reste indépendante de la résolution (sondes), seul le débruitage et les passes à l'écran
  montent. **inférence**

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

## 3. Ce qui fera de nous les meilleurs

### 3.1 La combinaison d'ensemble

Une seule architecture de rendu, trois idées qui la tiennent :

1. **Rien ne se refait quand rien ne change.** Sondes de lumière qui convergent puis s'arrêtent,
   visibilité de la géométrie gardée quand ni caméra ni scène ne bougent, tables du ciel
   rafraîchies seulement quand le soleil a bougé de plus qu'un seuil, nuages et brouillard à
   historique stable. C'est notre avantage structurel sur Unreal : il paie un coût de fond constant
   sur scène immobile (LUM-F1, F2, NAN-F4). **source** (specs) pour ces défauts ; **inférence** pour
   le gain, à prouver par `scene-immobile-gpu` (C-5).
2. **Une seule représentation de la scène, celle qu'on dessine.** Des paquets de 128 triangles
   servent à rastériser, à choisir les niveaux de détail, à lancer des rayons (logiciels ou
   matériels), et à calculer la lumière des sondes. Lumen en tient trois ou quatre qui doivent
   concorder (LUM-F5). **inférence**
3. **Un chemin principal par machine, et la même interface au-dessus.** Sur M2 Max : mesh shaders
   ou calcul + dessin indirect, visibility buffer 64 bits, sondes mises à jour dans le temps,
   passes à l'écran, reflets à repli, ciel par petites tables. Sur machine de pointe : mêmes
   interfaces, avec rayons matériels et niveau sans plafond. Le chemin n'est jamais écrit en dur ;
   il est choisi sur les faits de la machine (DEC-141).

Chaîne retenue, étage par étage (**inférence** ; chaque étage a un banc en § 6) :

| Étage | M2 Max, P3c / P3 / P4 | Machine de pointe, P10 |
|---|---|---|
| Géométrie | meshlets de 128 triangles, deux voies mesurées, élimination à deux passes, visibility buffer 64 bits, binning de matériaux | mêmes paquets, dessin de mesh lancé par le GPU (Apple9), géométrie virtualisée avec rastérisation logicielle |
| Niveaux de détail | LOD classiques (personnages, translucide, feuillage lointain), HLOD par simplification, impostors | idem, plus la géométrie virtualisée pour ce qu'elle gère bien |
| Lumière directe | cartes d'ombre, ombres de contact, éclairage par grappes | ombres virtuelles ; ReSTIR DI si les brevets le permettent |
| Lumière indirecte | sondes à mise à jour dans le temps + hachage ou cascades, GI à l'écran, un seul calcul d'ombre partagé | rayons matériels comme chemin principal, sondes devenues caches de radiance |
| Occlusion | GTAO à normales courbées | occlusion par rayons |
| Reflets | SSR stochastique, repli sur sondes, repli sur environnement | rayons pour les miroirs, débruiteur appris |
| Débruitage | filtre temporel et spatial maison, MetalFX débruitant à évaluer | débruiteur appris (conçu sans être mesuré sur NVIDIA) |
| Ciel | petites tables à la demande, ozone, nuages à carte de météo et historique rejeté, froxels, un seul cadre de volumes | spectral complet, nuages à résolution pleine, rayons |
| Sortie | chaîne flottante linéaire, EDR 16 bits | idem, crête de l'écran lue à l'exécution |

**Ce qui bat ce qui existe, et pourquoi** : (a) l'arrêt par convergence et l'invalidation par
événement, que ni Lumen ni les moteurs à nuages à motif fixe n'ont ; (b) l'unification géométrie
rastérisée et géométrie tracée ; (c) un moteur de ciel qui a des réglages de nuage par niveau (le
moteur web n'en a aucun) et un seul cadre pour air, nuages et brouillard ; (d) les défauts
connus de Nanite (feuillage découpé, squelette, vent) traités par construction : pièces instanciées,
enveloppes à couverture conservée, vent par os, personnages en classique tant que la déformation
n'est pas bornée.

**Ce qui reste un pari, à mesurer avant de figer** :

- le coût réel, sur M2 Max, des mesh shaders, de la rastérisation logicielle 64 bits, des sondes,
  des nuages (aucun chiffre public) ;
- le gagnant des quatre candidats de lumière indirecte (sondes en grille, cascades 3D, surfels,
  hachage) et la structure de scène pour les rayons (champ de distance ou structure d'accélération
  de Metal) ;
- MetalFX débruitant sur M2 Max ;
- l'effet de l'ordre des triangles contre le recouvrement sur GPU à tuiles ;
- la qualité de notre simplificateur sur murs fins, feuillage et personnages ;
- les valeurs de la grille de niveaux du ciel.

### 3.2 Les dix recommandations les plus importantes, tous sujets confondus

| N° | Recommandation | Sujet | Chantier |
|---|---|---|---|
| 1 | **Chemin principal de lumière indirecte sans rayons matériels** : sondes mises à jour dans le temps (cache monde en cascades ou hachage) + passes à l'écran ; les quatre candidats se départagent par banc. | lumière | P3c |
| 2 | **Rien ne se recalcule quand rien ne change** : convergence mesurable, invalidation par événement, éclairage sans exposition, cache sauvegardable, visibilité gardée, tables du ciel à seuil. | tous | P1, P3, P3c |
| 3 | **Une seule représentation de la scène** : mêmes paquets de 128 triangles pour dessiner, choisir les niveaux et lancer les rayons ; format de meshlet figé tôt avec erreur, niveau, groupe et page déjà dans l'en-tête. | géométrie, lumière | P3, P4 |
| 4 | **Deux voies de dessin derrière une même interface** (mesh shaders avec object shader, calcul + dessin indirect) et **visibility buffer 64 bits dès P3** (macOS), traversée par niveaux. | géométrie | P3 |
| 5 | **Au cook** : indexation, cache de sommets, quantification, codecs meshoptimizer ; LOD classiques par un simplificateur à nous (règles d'aire, de couverture, de murs fins) ; **HLOD par simplification**, bascule par erreur projetée. | géométrie | P4, P6 |
| 6 | **Végétation sans les défauts de Nanite** : feuillage proche en pièces instanciées, moyen en enveloppe à couverture conservée, lointain en impostor, vent par os ou champ de vent ; personnages en classique tant que la déformation n'est pas bornée. | géométrie | P6b, P6c, P10 |
| 7 | **Ciel en petites tables rafraîchies à la demande** (famille Hillaire 2020, ozone), spectral aux niveaux hauts, **un seul cadre** air + nuages + brouillard, nuages à carte de météo avec historique rejeté et ombre de Beer, **réglages de nuage par niveau**. | ciel | P3c |
| 8 | **Un état de météo unique, une horloge du monde, un vent unique**, et une capture du ciel asynchrone avec nuages, mise à jour sous seuil, sans jamais bloquer l'image. | ciel | P1, P3c, P6 |
| 9 | **Débruitage, exposition et HDR dès P3** : tampon de données de débruitage séparé, vecteurs de mouvement exacts, pré-exposition explicite (ou lumière sans exposition), chaîne flottante 16 bits en EDR, crête lue à l'exécution ; MetalFX débruitant à évaluer. | lumière | P2, P3 |
| 10 | **Mesurer sur M2 Max avant de figer, et déclarer les capacités** : les bancs de § 6 avant P2/P3 ; chaque chemin déclare ses capacités (rayons, mesh indirect, atomiques 64 bits, MetalFX) et sa règle de montée ; aucun plafond en dur (DEC-141). | tous | P2 |

### 3.3 Techniques à la mode qui ne conviennent pas, et pourquoi

- **Chemin tracé en temps réel** : demande un GPU à matériel de rayons et un débruiteur appris ;
  nous le gardons pour la référence et le niveau sans plafond. **inférence**
- **Cône voxel** : mémoire, fuites, abandonné ailleurs. **non vérifié** (connaissance générale)
- **Cache de radiance neuronal (NRC)** : propriétaire, matériel NVIDIA. **source**
- **Rayons dans le ciel sur M2 Max** : divergence, pas d'unité dédiée. **inférence**
- **Mesh shaders comme voie unique** : mauvaises performances rapportées sur M1, pas de dessin
  décidé par le GPU sur M2. **source** faible

---

## 4. Ce que les designs déjà écrits doivent prévoir dès maintenant

Une seule liste, pour P1, P2 et P3. Les designs de P1 existent dans `docs/design/` ; ceux de P2 et
P3 ne sont pas encore écrits. Pour un design déjà validé, la prévision passe par un **amendement**
(section 15 du design) ; pour un design à écrire, par la section « Architecture » (§ 3) ou
« Écarts, risques, questions ouvertes » (§ 13). La section de chaque design est donnée à titre de
point de départ : l'architecte la précise.

### 4.1 P1 (cœur)

| Besoin | Design et section | Sujet |
|---|---|---|
| **Marqueurs de changement** : un compteur de version (ou drapeau « sale ») par objet, par lumière, par matériau, lisible par le GPU, pour que lumière, géométrie et ciel sachent ce qui a changé sans parcourir la scène (EX-2) | `ecs.md` § 3 (composants de transformation, lumière, matériau) | lumière, géométrie |
| **Identité stable** : handles générationnels lisibles par le GPU, **identifiant d'instance et de matériau tenant sur 32 bits** (écriture de visibilité) | `ecs.md` § 3, `scene.md` | lumière, géométrie |
| **Réglages déclarés par niveau de rendu**, avec défauts, appliqués à chaud : famille GI (budgets de rayons, vitesse de mise à jour, seuil de convergence, rugosité limite des reflets), famille géométrie (taille de paquet, seuil d'erreur en pixels, seuil logiciel/matériel, vues d'impostor, durée du fondu, hystérésis), famille `ciel` (§ 2.3.9) | `reglages.md` § 3 | tous |
| **Seuils de changement déclarés** : un module dit « je ne me refais que si cette valeur a bougé de plus que ce seuil » ; sans cela D16 est inapplicable | `reglages.md` § 3 | ciel, lumière |
| **Horloge du monde** distincte du temps réel et du temps de jeu (date, heure, lieu, vitesse), écrite par commande | `frame.md` § 3 (temps), `scene.md` | ciel |
| **État de météo** comme ressource de monde, avec ses réglages et ses commandes | `scene.md` ; `reglages.md` § 3 | ciel |
| **Précision** : soleil et lune en double précision, le reste en simple précision relative à la caméra (monde ouvert) | `core.md` § 3 (maths), `ecs.md` | ciel |
| **Tampons de travail extensibles avec compteur de débordement lisible**, pour ne pas répéter NAN-F6 | `core.md`, `frame.md` § 6 (mémoire) | géométrie |
| **File d'E/S asynchrone avec priorité** et **budget de mémoire GPU lu sur la machine** (le streaming de pages en dépend) | `core.md`, `ordonnanceur.md` § 3 ; P4 `io-et-streaming.md` | géométrie |
| **Commandes** (règle 3) : lire/écrire les budgets, figer et vider les caches, lire l'état de convergence et le nombre de sondes actives, déclencher une mise à jour complète, lire le nombre de paquets visibles, forcer un niveau, afficher les paquets, désactiver chaque élimination, avancer l'horloge, changer la météo | `commandes.md` § 9 | tous |
| **Module à choisir** (DEC-101) : GI, nuages, géométrie virtualisée, météo sont des modules qui, éteints, ne coûtent rien | `workspace.md`, `reglages.md` | tous |

### 4.2 P2 (GPU, graphe de rendu, présentation)

| Besoin | Design et section | Sujet |
|---|---|---|
| **Capacités déclarées à l'initialisation, choix du chemin d'après elles (jamais d'après un nom de machine), chemin forçable par commande et par réglage, fonction bloquée visible avec sa raison (DEC-142)** : rayons en calcul (Apple6), accélération matérielle (Apple9), mesh shaders (Apple7), dessin de mesh indirect (Apple9), atomiques 64 bits (Apple8 macOS), MetalFX débruitant ; **chaque chemin a un repli** ; limites des mesh shaders interrogées sur l'appareil, jamais supposées | `gpu.md` § 3 | tous |
| **Passes de calcul asynchrones** et ressources transitoires dans le graphe : mise à jour des sondes et capture du ciel en parallèle de la passe graphique (le backend Metal d'Unreal n'avait pas l'asynchrone pour le matériel, LUM-F9 : à tester chez nous) | `render-graph.md` § 3 | lumière, ciel |
| **Ressources persistantes entre images** (historiques, caches, tables du ciel, historiques de nuages et de brouillard avec la matrice de caméra précédente) gérées par le graphe, avec détection d'une taille qui change **sans reconstruction totale** (EX-4) | `render-graph.md` § 3 | tous |
| **Séparation des passes de rayons et de mesh shaders** (note 6 d'Apple) | `render-graph.md` § 3 | géométrie, lumière |
| **Lectures GPU vers CPU sans attente** : file de retours bornée (EX-10) ; lire l'exposition ou le ciel avec quelques images de retard | `gpu.md` § 3 | tous |
| **Formats** : flottant 16 bits, cibles assez larges pour la lumière (Q-8), textures 3D et tableaux de textures (froxels, tables du ciel) avec échantillonnage filtré, **texture 64 bits pour la visibilité** (`RG32Uint` vue en `ulong`) | `gpu.md` § 3 | tous |
| **Espace de couleur étendu sur la couche d'affichage** (format flottant 16 bits, drapeau EDR, lecture de la crête) | `presentation.md` § 3 | lumière |
| **Barrières déclarées par le graphe** (D8), **zéro allocation par frame** (D4), **compilation de shaders hors ligne et par module** sans permutation de matériau pour la GI (C-3) | `render-graph.md`, `shaders-et-pipelines.md` | tous |
| **Compteurs GPU par passe**, pour que chaque coût soit publié | `gpu.md`, `render-graph.md` | tous |

### 4.3 P3 (renderer)

| Besoin | Design et section | Sujet |
|---|---|---|
| **Interface de dessin à deux voies** (mesh shaders avec élimination par object shader, calcul + dessin indirect) avec arguments de dessin écrits dans un tampon, pour que la voie indirecte M3+ (écrite, DEC-142) lise les mêmes arguments | `renderer.md` § 3 | géométrie |
| **Format de meshlet figé tôt** : positions quantifiées par paquet, index 8 bits, bornes (sphère, cône), niveau, erreur propre et erreur du parent **déjà dans l'en-tête** même si le DAG n'existe qu'en P10, identifiants de groupe et de page réservés ; **le même format sert aux rayons** (EX-6) ; pas de maillage de repli différent | `renderer.md` § 3 ; P4 `assets.md` | géométrie, lumière |
| **Visibility buffer 64 bits dès P3** (macOS), pas 32 ; **binning de matériaux** ; table de matériaux et identifiant de matériau par triangle assez haut (battre la limite de 64 par maillage d'Unreal) | `renderer.md` § 3, `eclairage.md` § 3 | géométrie |
| **Visibility buffer riche** : relire en un accès normale, albédo, rugosité, métal, émission, vitesse, profondeur après la passe de matière (T-RND-3) | `renderer.md`, `eclairage.md` | lumière |
| **Traversée par niveaux** dès la forme des passes (pas de threads persistants) | `renderer.md` § 3 | géométrie |
| **Champ « déformé après coup » et borne de déplacement** sur les paquets déformables, même vides au début | `renderer.md` § 3 | géométrie |
| **Mécanisme de transition de niveau** (fondu tramé réglable) dans le matériau et la passe de dessin, même non utilisé tout de suite ; **pas de MSAA** : lissage temporel et masque de réactivité pour les transitions | `renderer.md`, `upscaling.md` § 3 | géométrie |
| **Tampon de données de débruitage** (albédo, normales, rugosité, profondeur, vecteurs) séparé de la lumière bruitée ; upscaler conçu pour recevoir un débruiteur joint (T-RND-19) | `upscaling.md` § 3 | lumière |
| **Vecteurs de mouvement exacts**, y compris pour les objets déformés (personnages), et vitesse apparente du ciel pour la reconstruction temporelle | `upscaling.md`, `renderer.md` | lumière, ciel |
| **Pré-exposition explicite** : toute lumière écrite est multipliée par une valeur connue du CPU, historiques recalés quand elle change (D-33 du moteur web) ; **à décider : lumière stockée sans exposition (préférable)** | `eclairage.md` § 3 | lumière, ciel |
| **Deux niveaux de jitter** : la GI lit au pixel d'origine, pas au pixel décalé (D-25 du moteur web) | `upscaling.md`, `eclairage.md` | lumière |
| **Éclairage par grappes** qui fournit une liste de lumières lisible aussi par la GI ; **un seul point d'entrée « lumière du ciel »** avec indicateur de version, entrée « ciel » séparée de l'entrée « soleil » pour les sondes | `eclairage.md` § 3 | lumière, ciel |
| **Place du ciel et du brouillard dans la frame** : nuages et brouillard lisent la profondeur (après les opaques), sont composés avant la transparence ; la perspective aérienne s'applique aux opaques en une lecture ; deux tampons d'historique de nuages et de brouillard ; place réservée pour une carte d'ombre légère de nuages et une carte « dessus » (abri sous toit) | `renderer.md` § 3 | ciel |
| **Niveaux de rendu** : la GI comme groupe de réglages à part, une famille `ciel`, un niveau sans plafond, ce qui est réduit à l'export web déclaré | `niveaux-de-rendu.md` § 3 | tous |
| **Surface éclairable** : un identifiant stable de carte ou de région par objet seulement si le cache de surface est retenu | `eclairage.md` | lumière |

---

## 5. Où le reste se range dans le plan, chantier par chantier

| Chantier | Ce que l'étude lui range |
|---|---|
| **P1** | § 4.1. |
| **P2** | § 4.2 ; **les bancs de préparation de § 6** (géométrie sur M2 Max, avant de figer les designs). |
| **P3** | § 4.3. Culling à deux passes avec HZB, visibility buffer, binning, éclairage par grappes, niveaux de rendu, upscaler. Rien de la GI ne s'y écrit. Chaque design tient sa table de chemins (§ 2.4, DEC-142). |
| **P3c** | `lumiere-indirecte.md` (sondes mises à jour dans le temps, convergence et arrêt, interface commune avec le précalcul, AO GTAO, reflets de base, commandes : nombre de sondes actives, état de convergence, budget de rayons, figer, vider, vue de diagnostic) ; `ciel-et-atmosphere.md` (§ 2.3 ; le banc `bench/image-complete` mesure le coût de chaque passe quand rien ne change, d'une heure du jour qui avance, d'un changement de couverture, par niveau) ; `ombres.md` (un seul calcul d'ombre partagé avec la GI, ombres de contact) ; `image-finale.md` (HDR, exposition, tonalité). C-11 sur scènes d'extérieur (ciel clair, crépuscule, couvert, brouillard) comparées à un tracé de chemin de référence. |
| **P3b** | Panneaux météo, horloge et carte du ciel. |
| **P4** | `assets.md` : indexation, cache de sommets, ordre, quantification, codecs, **LOD classiques par simplificateur à nous**, HLOD par cellule à clé de contenu et par simplification, impostors, **mémoire de pointe de construction bornée** (NAN-F11). `io-et-streaming.md` : streaming par pages avec priorité, éviction des pages racines. |
| **P6** | HLOD par cellule (bascule par erreur projetée), état de météo, cycle jour/nuit lié à l'horloge du monde, vent partagé avec la physique et l'audio, zones de météo, pluie et surfaces mouillées dans les matières du monde. |
| **P6b** | Personnages animés en LOD classique (3 à 5 LOD, LOD de morphs, simplification qui protège les zones de déformation) ; particules : pluie et neige éclairées avec ombres. |
| **P6c** | `terrain.md` : jointures sans fissure (bords verrouillés), atmosphère de grande distance, brouillard de vallée, ombre des nuages sur le terrain. `vegetation.md` : pièces instanciées, enveloppes à couverture conservée, impostors, LOD d'herbe par densité, vent par os ou par champ de vent, neige et humidité sur la végétation. |
| **P8b** | Export web : atmosphère, soleil, nuages et brouillard par paramètres nommés (`trillion3d-export-web.md` l.146, EX-11) ; chaque option avancée déclare son repli web ; précalcul de lumière comme fournisseur de sondes cuites. |
| **P10** | Géométrie virtualisée (DAG à bords verrouillés, erreur cumulée en 32 bits, rastérisation logicielle sous un seuil de taille, streaming par pages, traversée par niveaux, objets animés en classique tant que la déformation n'est pas bornée, feuillage et relief ajouté) ; rayons matériels (étage optionnel sur M2 Max, chemin principal sur Apple9 et NVIDIA/AMD, « ce que P10 remplace ») ; ReSTIR (après avis sur les brevets) ; débruitage (MetalFX ou le nôtre) ; chemin tracé de référence hors temps réel (T-RND-18) ; nuages de niveau cinématique et sans plafond, ciel éclairé par rayons, grande échelle. |

---

## 6. Les bancs de préparation à écrire avant de choisir (machine de référence)

Une seule liste. Chaque banc mesure sur le M2 Max, publie la machine, la commande et le commit,
et ne tourne jamais en même temps qu'un autre. Chaque banc dit ce que sa mesure décide. Aucun
chiffre ci-dessous n'est une mesure : ce sont des questions.

| N° | Banc | Ce qu'il mesure | Ce qu'il décide | Pour |
|---|---|---|---|---|
| B1 | **Mesh shaders ou calcul + dessin indirect** | mêmes données, même élimination, temps GPU de chaque voie, pour 1, 10 et 100 millions de triangles ; limites réelles des mesh shaders interrogées sur l'appareil (groupes max, taille de la charge utile, sommets/triangles par groupe) | l'interface à deux voies, quelle voie par défaut | P3 |
| B2 | **Rastérisation logicielle 64 bits** | maximum atomique 64 bits en texture et en tampon, triangles de 1 à 64 pixels, comparé au circuit matériel ; contention sur pixels très recouverts | le seuil logiciel/matériel, la forme du plan B 32 bits | P3, P10 |
| B3 | **Taille de paquet** | 64/64, 64/126, 128/256 avec cône, à 1 et 10 millions de triangles | le format de meshlet figé en P3 | P3, P4 |
| B4 | **Écriture et remise à zéro du visibility buffer 64 bits** | coût de la remise à zéro (maison contre commande générique), de l'écriture en mémoire de tuile contre mémoire principale | le format de visibilité | P3 |
| B5 | **Traversée par niveaux** | un lancement par niveau contre files à compteurs, sans threads persistants | la forme des passes d'élimination | P3, P10 |
| B6 | **Décodage des codecs de meshoptimizer** | vitesse sur processeur (cœurs de performance et d'efficacité) et mémoire du M2 Max, pages de 32 Ko | le format de page, l'emplacement du décodage | P4 |
| B7 | **Ordre des triangles contre recouvrement** | `optimizeOverdraw` et cache de sommets, avec et sans visibility buffer, sur GPU à tuiles | si l'étape de recouvrement vaut sa place au cook | P4 |
| B8 | **HLOD : fusion ou simplification** | une même cellule : nombre de triangles par niveau et ms | le constructeur par défaut | P6 |
| B9 | **Transition de niveau** | fondu tramé contre saut caché par lissage, sur arbres et personnages ; qualité vue et écart à la référence C-11 | le mécanisme de transition | P3, P6c |
| B10 | **Qualité du simplificateur** | notre simplificateur contre `meshopt_simplify` sur murs fins, feuillage, personnages déformés, couture ; erreur à l'écran ; conservation de la couverture des cimes à chaque niveau | s'appuyer sur meshoptimizer ou écrire tout (DEC-071) | P4 |
| B11 | **Candidats de lumière indirecte** | sondes en grille, cascades de radiance en 3D, surfels, cache par hachage : écart à la référence (chemin tracé hors temps réel) et ms à 1440p sur trois scènes (intérieur, extérieur, mixte) | le candidat de P3c (DEC-130 : le plus rapide au-delà du bruit) | P3c |
| B12 | **Structure de scène pour les rayons** | champ de distance global en cascades contre structure d'accélération Metal (rayons de l'API sur unités ordinaires), sur les mêmes trois scènes ; construction, mise à jour différentielle, coût d'un petit nombre de rayons (miroirs, ombres dures, visibilité) | la structure unique (EX-6, question Q-1 de la spec) | P3c, P10 |
| B13 | **AO et reflets** | GTAO à normales courbées (pleine et demi-résolution) et SSR stochastique avec repli, ms à 1440p | la base de P3c | P3c |
| B14 | **MetalFX débruitant** | disponibilité sur M2 Max, coût, entrées exigées, qualité contre notre débruiteur | débruiteur MetalFX ou maison | P3, P10 |
| B15 | **Scène immobile avec GI et ciel actifs** | `scene-immobile-gpu` (C-5) : coût de fond à l'arrêt, temps jusqu'à la convergence, coût d'un événement qui invalide | la preuve du gain D16, le seuil de convergence | P3c |
| B16 | **Ciel** | coût des tables, des nuages (1/16 à 1/2 des pixels, pas de marche, octaves), des froxels (16 px × 64 à 4 px × 128) ; coût quand rien ne change, quand l'heure avance, quand la couverture change ; par niveau de rendu | les valeurs de la grille § 2.3.9 | P3c |
| B17 | **Nuages : réutilisation temporelle** | motif fixe de 16 images contre résolution réduite avec historique rejeté, sur nuages rapides et caméra qui tourne | la méthode de réutilisation | P3c |
| B19 | **Sélection des chemins** | tests de sélection avec profils de capacités simulés (M2, M3, M4, GPU à rayons, GPU sans mesh shader) ; compilation des shaders pour chaque famille ; comparaison pixel à pixel d'un chemin de repli forcé et du chemin principal | le contrat de DEC-142 (aucun chemin absent, tous validés) | P2, P3 |
| B18 | **HDR sur écran** | lecture de la crête (`maximumExtendedDynamicRangeColorComponentValue`), comportement du drapeau et de `preferredDynamicRange`, chaîne flottante de bout en bout sans écrêtage | la chaîne de sortie | P2, P3c |

---

## 7. Ce qui n'est pas vérifié

- **Aucun coût en ms sur Apple Silicon** pour les sondes, cascades, surfels, GTAO, SSR, mesh
  shaders, rastérisation logicielle, décodage de codecs, nuages, tables du ciel, froxels. Tous les
  chiffres cités viennent d'autres machines (GTX 1080 et 1060, RTX 2060, 3050, 3070, 3080 portable,
  4090, GPU intégré Intel, PS4, iPhone 6s, Ryzen 7950X) ou du moteur web.
- **L'absence d'aide matérielle aux rayons sur M2 Max** : déduite du communiqué du M3 et des tables
  de capacités ; aucune page lue ne l'écrit.
- **Disponibilité, coût et entrées du MetalFX débruitant sur M2 Max** ; l'index « WWDC 2026 » non
  rattaché.
- **Détails de ReSTIR DI, brevets de ReSTIR GI/PT, licence de SHaRC/NRC.** Alan Wake 2.
- **Cascades de radiance en 3D** à 1440p/4K. **Cône voxel** et **GI à l'écran** : connaissance
  générale seulement. **Fuites de SDFGI de Godot** : rapportées.
- **Valeurs de crête de l'écran** du MacBook Pro et comportement exact de `preferredDynamicRange`.
- **Limites numériques des mesh shaders sur Apple8** : seulement des témoignages.
- **Billet d'Epic sur Nanite dans Fortnite et documentation de Nanite** : 403 ou résumés ; faits sur
  le feuillage de seconde main. **Diapositives de Karis 2021** : retrouvées en lien, non lues ; le
  seuil de 32 px et le gain « ×3 » viennent d'un résumé secondaire.
- **Micro-maillages déplacés de NVIDIA**, licence exacte de Bevy et de METIS, licence et vitesses
  de Draco, existence d'un décodeur GPU des codecs de meshoptimizer, présence de `meshopt` en
  crate Rust conforme à `deny.toml`.
- **Articles de Garland et Heckbert (quadrique), de Hoppe (maillages progressifs), travaux de
  Wihlidal** : cités de mémoire, non lus.
- **Effet de `optimizeOverdraw` sur GPU à tuiles Apple** ; **comportement des atomiques 64 bits en
  texture sous charge** (Apple dit « permis », pas « rapide »).
- **Metal 4 au-delà du tableau** : descripteurs de pipeline mesh vus par leurs titres seulement.
- **Texte complet de Hillaire 2020** (accès refusé) : tailles de tables d'un résumé tiers ; coûts
  ambigus. **Nubis³, Nubis Evolved, Bauer (RDR2), Frostbite 2016** : de seconde main.
  **Flight Simulator 2024** : aucune source.
- **Licences** : dépôt de Bruneton (probablement BSD), catalogues Hipparcos et Yale, Stellarium
  (GPL de mémoire) ; **Gaia : CC BY-SA 3.0 IGO confirmé**, compatibilité avec la distribution du
  moteur non tranchée.
- **Foudre, arc-en-ciel, halos, neige, flaques** : décrits d'après la pratique ; aucune
  présentation de studio lue. **Conservation de la couverture** : non publiée comme pratique.
  **Garantie de progression** : Apple11 d'après le tableau, comportement réel non testé.
- **Valeurs de la grille de niveaux du ciel** (§ 2.3.9) : points de départ proposés, aucun mesuré.
- **Nuages et atmosphère du moteur web** : code non relu (`trillion3d-lumiere-et-reflets.md` les
  signale « [à vérifier] non lus »).
- **Plusieurs GPU** : non étudié.

---

## Questions pour le mainteneur

Chaque question est posée par questionnaire (DEC-088), avec ma recommandation en premier. Rien
ne les bloque avant P3c, sauf la dernière (autres plateformes) qui touche P3.

1. **Brevets de ReSTIR (ReSTIR GI et PT, et peut-être DI).** NVIDIA a publié ces méthodes ; un
   forum NVIDIA pose la question des brevets, sans réponse lue. Une implémentation par nous
   serait un risque juridique. **Recommandation** : ne rien écrire de ReSTIR avant un avis lu (la
   page de licence des publications, ou un avis juridique), le garder dans le niveau sans plafond
   de P10, et en attendant utiliser les sondes, les surfels ou le cache par hachage, qui n'en
   dépendent pas. Aucune perte en P3c.

2. **Carte de la Voie lactée (Gaia, ESA) sous licence CC BY-SA 3.0 IGO.** Le partage dans les
   mêmes conditions oblige à redistribuer sous cette licence une image livrée avec le moteur ;
   notre liste blanche exclut les licences à réciprocité pour le code, et le cas d'une image est à
   part. **Recommandation** : ne pas livrer la carte de Gaia ; fabriquer notre carte de la Voie
   lactée nous-mêmes à partir de données brutes dont la licence est lue et admise, ou la générer par
   un procédé à nous ; livrer en attendant l'étoilé par catalogue seul. Le moteur règle la source
   par un réglage (le projet peut apporter la sienne).

3. **Catalogues d'étoiles (Hipparcos, Yale).** Conditions de réutilisation non vérifiées.
   **Recommandation** : lire les conditions avant de les inclure ; sinon partir d'un catalogue
   dont la licence est claire, ou d'un petit jeu à nous. Décision sans enjeu avant P3c.

4. **Simplificateur : meshoptimizer en dépendance ou écrit entièrement par nous.** DEC-138 dit
   « simplificateur à nous » ; meshoptimizer est sous licence MIT (admise), mais c'est du code C
   appelé par une liaison Rust, ce qui touche la règle sur `unsafe` (DEC-083, DEC-086) :
   l'`unsafe` de la liaison vivrait dans une dépendance, pas dans nos crates, mais la question
   mérite ta décision. **Recommandation** : écrire le nôtre pour le simplificateur (nos règles
   d'aire, de couverture, de murs fins), utiliser meshoptimizer **comme comparaison dans le banc B10**
   et pour les codecs seulement si une liaison Rust sans `unsafe` à nous est acceptée ; sinon
   chercher d'abord (DEC-083) un équivalent en Rust pur, et à défaut écrire les codecs. À trancher
   après B10.

5. **METIS (partitionnement des paquets).** Licence Apache 2.0 de mémoire, non vérifiée ;
   bibliothèque en C. **Recommandation** : lire la licence, vérifier `deny.toml`, et écrire notre
   partitionneur si une liaison est requise (la même règle que la question 4).

6. **Sortie sur appareils mobiles ou iPad.** L'atomique 64 bits n'y existe pas (Apple8 : macOS
   seulement). Selon DEC-142, le plan B à deux écritures 32 bits est **écrit** et choisi au
   démarrage d'après les capacités ; la question ne porte donc plus sur son absence. **Recommandation** :
   écrire le plan B avec le reste (il sert aussi de repli), le valider par compilation et profils
   simulés, et ne le mesurer que si un appareil qui en a besoin existe.

7. **Faut-il garder une carte de lumière classique (lightmaps) en plus des sondes cuites ?**
   **Recommandation** : non en premier ; sondes cuites seulement (une même interface, deux
   fournisseurs), les cartes de lumière sont à revoir si le web (P8b) les exige.

8. **MetalFX débruitant : accepter une dépendance à un composant fermé d'Apple pour un chemin
   principal ?** **Recommandation** : oui comme **option** à côté de notre débruiteur, jamais comme
   seul chemin ; le chemin sans MetalFX reste complet, pour les autres plateformes.

9. **Niveau sans plafond (DEC-141) : nommer et séparer des cinq niveaux existants.**
   **Recommandation** : un niveau au-delà de `cinematic` dont chaque valeur se lit sur les faits de
   la machine (mémoire, cœurs, rayons matériels) et qui se désactive tout seul sur une machine
   modeste ; ne pas le fixer avant les bancs B11 à B16.

---

## Sources principales

Apple
- Metal feature set tables : https://developer.apple.com/metal/capabilities/ (octobre 2026)
- Communiqué M3, 30 octobre 2023 ; WWDC22 « Transform your geometry with Metal mesh shaders »
  (https://developer.apple.com/videos/play/wwdc2022/10162) ; WWDC25 session 211 « Go further with
  Metal 4 games » ; documentation « Performing your own tone mapping » et « Using color spaces to
  display HDR content » ; forum développeurs (EDR ; mesh shaders : fils 722047 et 724525).
- Metal by Example, mesh shaders et élimination : https://metalbyexample.com/mesh-shaders/

Lumière
- Majercik et al., DDGI (JCGT 2019) ; « DDGI Resampling » (2021) ; NVIDIA RTXGI 2.0 (SHaRC, NRC).
- Ouyang et al., ReSTIR GI (HPG 2021) ; Lin et al., GRIS / ReSTIR PT (SIGGRAPH 2022) ; version
  améliorée (ACM TOG, 2026).
- Halén et al., Surfel GI, EA SEED (SIGGRAPH 2021) ; Sannikov, Radiance Cascades ; Freeman et
  Sannikov, Split Radiance Cascades (arXiv 2505.02041) ; thèses de Chalmers.
- Intel GameTechDev, XeGTAO (MIT) ; Jimenez et al., GTAO (2016).
- AMD GPUOpen, FidelityFX Brixelizer GI (MIT) et présentation GDC 2024.
- Stachowiak et Uludag, Stochastic Screen-Space Reflections (SIGGRAPH 2015).
- NVIDIA et CD Projekt RED, « RT: Overdrive in Cyberpunk 2077 » (GDC 2024).
- Epic, blog technique Fortnite Chapitre 4 ; Wright et al., Lumen (SIGGRAPH 2022) : consulté par
  titre seulement. Godot (SDFGI) ; Unity (Adaptive Probe Volumes).

Géométrie
- meshoptimizer (MIT) : https://github.com/zeux/meshoptimizer ; clusterlod :
  https://github.com/zeux/meshoptimizer/tree/master/demo (fichier `clusterlod`) ; billet :
  https://zeux.io/2025/09/30/billions-of-triangles-in-minutes/
- Bevy virtual geometry : https://jms55.github.io/posts/2024-06-09-virtual-geometry-bevy-0-14 ;
  https://jms55.github.io/posts/2024-11-14-virtual-geometry-bevy-0-15 ;
  https://jms55.github.io/posts/2025-03-27-virtual-geometry-bevy-0-16
- Karis, Stubbe, Wihlidal, SIGGRAPH 2021 :
  https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf
- Burns, Hunt, The Visibility Buffer (JCGT 2013) : https://jcgt.org/published/0002/02/04/paper.pdf ;
  The Forge v1.57 : https://github.com/ConfettiFX/The-Forge/releases/tag/v1.57
- Tellusim : https://tellusim.com/compute-raster/
- NVIDIA RTX Mega Geometry : https://developer.nvidia.com/blog/nvidia-rtx-mega-geometry-now-available-with-new-vulkan-samples
- Epic, Nanite Foliage : https://dev.epicgames.com/documentation/unreal-engine/nanite-foliage ;
  Impostor Baker : https://dev.epicgames.com/documentation/unreal-engine/impostor-baker-plugin-in-unreal-engine ;
  Fortnite : https://www.unrealengine.com/tech-blog/bringing-nanite-to-fortnite-battle-royale-in-chapter-4
- Arm, Mori to Nanite : https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/mori-to-nanite-billions-of-triangles-on-mobile
- Cesium, transitions de LOD tramées : https://cesium.com/blog/2022/10/20/smoother-lod-transitions-in-cesium-for-unreal/

Ciel
- Hillaire 2020 : https://diglib.eg.org/handle/10.1111/cgf14050 ; diapositives
  https://blog.selfshadow.com/publications/s2020-shading-course/hillaire/s2020_pbs_hillaire_slides.pdf
- Bruneton 2017 : https://ebruneton.github.io/precomputed_atmospheric_scattering/
- Frostbite 2016 :
  https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016_pbs_frostbite_sky_clouds.pdf ;
  2015 : https://www.frostbite.com/2015/08/physically-based-unified-volumetric-rendering-in-frostbite/
- Nubis : https://www.guerrilla-games.com/read/the-real-time-volumetric-cloudscapes-of-horizon-zero-dawn ;
  https://www.guerrilla-games.com/read/nubis-evolved ; https://www.guerrilla-games.com/read/nubis-cubed ;
  https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf
- Wrenninge et al., Oz : https://history.siggraph.org/learning/art-directable-multiple-volumetric-scattering-by-wrenninge
- Nuages temps réel : https://arxiv.org/pdf/1609.05344.pdf ; HPG 2023 :
  https://diglib.eg.org/handle/10.2312/hpg20231138
- Last of Us Part II : https://history.siggraph.org/learning/volumetric-effects-of-the-last-of-us-part-two-by-kovalovs
- Tatarchuk, pluie : https://advances.realtimerendering.com/s2006/Tatarchuk-Rain.pdf
- Hosek-Wilkie : https://cgg.mff.cuni.cz/projects/SkylightModelling/HosekWilkie_SkylightModel_SIGGRAPH2012_Preprint.pdf
- Gaia : https://www.cosmos.esa.int/en/web/gaia/milky-way
- Bibliothèques Rust (Meeus) : https://docs.rs/crate/astro/1.0.4 ; https://lib.rs/crates/meealgi
- Réimplémentation tierce de Hillaire : https://www.github.com/AirGuanZ/AtmosphereRenderer

Dépôt
- `docs/plan/decisions.md` (DEC-069, 071, 130, 138, 139, 140, 141), `docs/plan/P3c-image-complete.md`,
  `P10-rendu-avance.md`, `P4-assets.md`, `P6c-terrain-vegetation.md`, `docs/regles/08-machine-de-reference.md`,
  `docs/regles/03-techniques-de-pointe.md`, `docs/regles/05-criteres-chiffres.md`,
  `docs/references/trillion3d-lumiere-et-reflets.md`, `trillion3d-geometrie-et-lod.md`,
  `trillion3d-niveaux-de-rendu.md`, `trillion3d-particules.md`, `trillion3d-export-web.md`,
  `docs/specs/illumination-globale.md`, `docs/specs/geometrie-virtualisee.md`.
