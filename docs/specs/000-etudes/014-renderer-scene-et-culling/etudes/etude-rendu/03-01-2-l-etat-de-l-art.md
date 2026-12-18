# etude-rendu — 2. L'état de l'art … 2.1 La lumière
Index : [etude-rendu.md](../etude-rendu.md)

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
   **inférence** pour la conséquence (la spec de l'app de référence du dépôt, EX-7, arrive à la même).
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

- l'app de référence : décrit par `docs/specs/000-etudes/022-illumination-globale/etude-reference.md`. **source** (fichier). Epic dit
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
  (`docs/specs/000-etudes/015-renderer-shading-et-eclairage/etudes/trillion3d-lumiere-et-reflets.md` §1, §4, §10). **Mesures du moteur web,
  pas du nôtre.** Son architecture vient de la filiation avec l'app de référence et ne se reprend pas.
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
- Dans l'app de référence, le lancer matériel sur Mac exige le niveau de shader le plus récent (M2 ou plus,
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

