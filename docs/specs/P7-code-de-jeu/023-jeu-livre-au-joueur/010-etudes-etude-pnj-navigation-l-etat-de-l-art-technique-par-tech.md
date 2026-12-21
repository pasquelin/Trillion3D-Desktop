# Étude R&D : personnages non joueurs, navigation et foules — partie 2/3
Index : [etude-pnj-navigation.md](008-etudes-etude-pnj-navigation.md)

## 3. L'état de l'art, technique par technique

### 3.1 Décider : arbres, machines, planificateurs, utilité

**Ce que c'est, en mots simples.** Un PNJ doit répondre sans cesse à « que fais-je
maintenant ? ». Quatre familles : la *machine à états* (une case à la fois, des flèches), l'*arbre
de comportement* (une liste de choix et de séquences qu'on relit du haut), le *planificateur*
(on décrit des actions et un but, le programme trouve la suite : GOAP pour des actions à
conditions simples, HTN pour décomposer une tâche en sous-tâches) et l'*utilité* (chaque
possibilité reçoit un score, on prend le meilleur).

**Qui fait le mieux, et ce qui est publié.**

- **Combinaisons éprouvées.** FINAL FANTASY XV réunit arbre et machine à états dans un seul
  « graphe d'IA », avec outil de débogage intégré `[source : Game AI Pro 3, ch. 11, Miyake et
  al., 2017]`. Dragon Age: Inquisition choisit les capacités des alliés par un système de
  *scores d'utilité* `[source : Game AI Pro 3, ch. 31, Hanlon et Watts]`. Merrill montre comment
  mettre de l'utilité dans les sélecteurs d'un arbre existant `[source : Game AI Pro 1, ch. 10]`.
- **HTN en production.** Horizon Zero Dawn et Forbidden West décident par un planificateur HTN
  (décomposition d'une tâche abstraite en étapes concrètes), avec des « agents de groupe » qui
  répartissent des rôles dans un troupeau `[source : présentation « The AI of Horizon Zero
  Dawn », Guerrilla, et la page Guerrilla « HTN Planning in Decima » ; résumés lus, non les
  diapositives]`. Humphreys détaille les pièges (replanifier, plans prioritaires, plans
  partiels qui accélèrent) `[source : Game AI Pro 1, ch. 12]`.
- **GOAP** : F.E.A.R. en est l'origine ; plusieurs jeux sont passés ensuite au HTN `[source :
  Hoang, Lee-Urban, Muñoz-Avila, AIIDE 2005, via le résumé d'une recherche]`. Jacopin mesure
  que, dans les jeux, les plans sont **courts** et l'espace de recherche **petit** `[source :
  Game AI Pro 2, ch. 13, cité par Zubek, Game AI Pro 3, ch. 34]`.
- **Un contre-exemple instructif.** Project Highrise (1000 personnages à 60 images/s sur un
  ordinateur de bureau récent) a essayé un planificateur *propositionnel* (conditions en
  vecteurs de bits, plans mis en cache) puis l'a **abandonné pour des emplois du temps
  scriptés**, parce qu'il fallait écrire des journées entières, pas des étapes ; et a retiré les
  états internes cachés (faim, fatigue) qui rendaient les foules illisibles : « l'intérêt d'un
  personnage détaillé est inversement proportionnel à leur nombre » `[source : Game AI Pro 3, ch.
  34, Zubek]`. L'exécution y est *en boucle ouverte* : une file d'actions qui ne surveille le
  monde que par conditions d'échec, ce qui coûte presque rien `[même source]`.
- **Les pièges des arbres** (nombre de nœuds, réévaluation à chaque tick, lisibilité) :
  Game AI Pro 3, ch. 9, Francis `[source : titre et plan lus ; détails non repris]`.
- **Planification pilotée par données et hybrides** : un papier récent applique un arbre pour
  les réflexes et un modèle de langage seulement pour les interactions avec le joueur (CASCADE,
  arXiv 2604.03091, avril 2026) ; un autre cherche des comportements compacts et modifiables
  par recherche de programmes (arXiv 2609.24025, septembre 2026) `[source : résumés arXiv]`.

**Ce que nos documents prévoient.** Rien. Le moteur n'a aucun module de décision.

**Recommandation (pari à mesurer).** Une pile à trois étages, chacun un module (DEC-101) :
1. **Emplois du temps et scripts de routine** pour la masse (Highrise, Assassin's Creed Unity :
   « cerveau simplifié » pour les milliers de figurants `[source : GDC 2015, Cournoyer]`).
2. **Arbre de comportement plat + scores d'utilité** pour les PNJ proches, avec sélecteurs à
   utilité (DAI, FFXV). L'arbre est une **donnée** compilée en tableau plat, évaluée par
   événements et non par relecture complète `[inférence]`.
3. **Planificateur HTN** pour quelques PNJ « héros » qui ont des objectifs longs (rare, coûteux,
   déterminé par une graine) `[inférence, d'après Horizon]`. GOAP n'est pas retenu comme
   troisième moteur : même rôle que HTN avec moins de contrôle d'auteur `[inférence]`.
Tout est du Rust, sans langage de script (règles du dépôt) ; les arbres et les tables d'utilité
sont des données déclarées, réglables et pilotables (règles 3 et 4).

### 3.2 Percevoir : vue, ouïe, mémoire, discrétion

**Ce que c'est.** Ce que le PNJ « sait » du monde : il voit dans un cône, il entend des bruits,
il se souvient de la dernière position vue.

**Meilleur connu.**
- Splinter Cell Blacklist modélise quatre perceptions : vue, ouïe, environnement (pièces et
  goulets), social ; la vue lance des rayons vers **huit os** du joueur `[source : Game AI Pro 2,
  ch. 28, Walsh, 2015]`. L'ouïe passe par un *graphe de zones* reliées par des goulets, non par
  de la physique brute `[même source ; je n'ai lu que le plan et l'introduction]`. Ses critères :
  équité, cohérence, retour clair, intelligence `[même source]`.
- Réaction humaine : **0,2 à 0,4 s** pour un tir attendu, davantage s'il faut reconnaître `[source :
  Game AI Pro 2, ch. 5, Rabin]` : un PNJ qui réagit en une image paraît faux.
- Zones de vision et certitude d'identification (Rabin, GAP 2 ch. 4), chercher de façon
  réaliste (Welsh, GAP 2 ch. 27), pistes de cibles (Crytek, GAP 1 ch. 31) `[source : titres lus
  dans l'index du site Game AI Pro ; contenu non lu]`.

**Chiffre qui compte pour 120 Hz.** Aucun chiffre publié que j'aie lu pour le coût des rayons de
perception par PNJ `[non vérifié]`.

**Nos documents.** Les requêtes de scène (rayon, balayage, recouvrement) viennent de la physique
(P5, Jolt) ; la spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` existe, mais le lien « le bruit devient un événement de
perception » n'y est pas `[inférence]`.

**Recommandation.** Perception **en lots et à budget** : (a) un index spatial de cases donne les
candidats ; (b) seuls les candidats passent un test de cône peu coûteux ; (c) les rayons
partent en un lot unique vers la physique, avec un nombre maximal de rayons par pas, les PNJ
sans rayon ce pas gardant leur dernier verdict ; (d) l'ouïe est un *événement* (bruit, rayon,
type) diffusé dans un graphe de zones et par distance, jamais un rayon par oreille ; (e) la
mémoire est une petite table par PNJ « dernier vu, âge » qui décroît ; (f) un délai de réaction
réglable (défaut 0,3 s, réglable, d'après Rabin). L'audio (P6) et la perception partagent le
même graphe de zones `[inférence]`. Un PNJ en niveau de détail lointain n'a **aucune**
perception active (3.7).

### 3.3 Maillages de navigation et génération incrémentale

**Ce que c'est.** Le maillage de navigation (navmesh) est un ensemble de polygones « où l'on peut
marcher », avec leurs voisins : on y cherche un chemin comme dans un graphe. Recast le fabrique
à partir de la géométrie (voxels, régions, contours, polygones), Detour le lit et cherche les
chemins `[source : dépôt de Recast Navigation, licence Zlib]`.

**Meilleur connu.**
- **Recast et Detour** sont la référence ouverte ; licence **Zlib**, 8,2 mille étoiles, 1 184
  commits, une carte de route publiée ; Detour a un module de **tuiles** (« DetourTileCache »)
  pensé pour le *streaming* des grands mondes `[source : README du dépôt recastnavigation,
  lu 2026-11-18]`. C'est du C++ : utilisable comme **comparateur de banc**, pas comme
  dépendance (tout en Rust). Les pages que j'ai lues ne donnent pas la date de la dernière
  version `[non vérifié]`.
- **Port Rust : `rerecast` 1.0.0** (MIT OU Apache-2.0, mise à jour le 2026-11-15, 75 775
  téléchargements) `[source : crates.io, 2026-11-18]`. Son README annonce maillage polygonal,
  maillage de détail (pentes, escaliers), génération par tuiles, et, en feuille de route,
  `no_std` et déterminisme entre plateformes par la fonction `libm` `[source : dépôt
  janhohenheim/rerecast, résumé ; les cases cochées ne se lisaient pas bien]`. Autre
  génération Rust : `oxidized_navigation` 0.12.0 (MIT OU Apache-2.0, décembre 2024) mais liée à
  un autre moteur de jeu `[source : crates.io]`.
- **Voxels étendus** : Kirst étend un navmesh voxel aux espaces où l'on rampe ou s'accroupit
  (annotations qui font se contorsionner le PNJ) `[source : Game AI Pro 2, ch. 32]`.
- **Recherche récente.** SE(2) Navigation Mesh : un maillage qui tient compte de l'orientation,
  pour des robots, plus de 50 % de surface praticable en plus que les maillages classiques en
  simulation (arXiv 2607.01454, juillet 2026) ; validation de maillage par voxels et
  échantillonnage guidé (arXiv 2605.21397, mai 2026) `[source : résumés arXiv]`. Utiles comme
  *outil de contrôle* en CI, pas comme technique de base.
- **Grands mondes.** Un MMO a calculé **toutes** les routes côté serveur avec des **tables
  précalculées**, par tuiles de 32 × 32 m, sur des cartes d'environ 4 km² ; la plus grande table
  fait environ 4 Mo pour 1,5 km² de forêt `[source : Game AI Pro 1, ch. 20, Gravot et al.]`.
- **Comparaison.** Le moteur de comparaison divise le maillage en tuiles, avec trois modes
  (statique, dynamique, modificateurs seuls) et un guide « World Partition » `[source : page de
  documentation de son système de navigation, lue ; sans chiffre]`.

**Génération incrémentale.** L'idée de tout le monde : une tuile par case de monde, regénérée
seulement quand sa géométrie change, sur un travailleur de fond, puis publiée d'un bloc (rien ne
bloque une frame). Aucun chiffre de durée par tuile n'a été trouvé qui soit publié avec son
matériel `[non vérifié]`.

**Nos documents.** `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` dit que la navigation de l'app de référence garde les sommets en simple
précision *relativement au coin de la tuile* et la position en double `[source : docs/specs/000-etudes/006-monde/etude-reference.md,
§4.4 étape 5]` : c'est exactement la bonne forme pour notre `f64` canonique (ecs.md EX-24).
Rien n'est conçu.

**Recommandation.**
1. Générateur à nous, en Rust, **commencé par `rerecast` comme base de banc** : on mesure sa
   vitesse et son déterminisme, puis on garde, adapte ou réécrit (même méthode que DEC-134
   pour la physique). Recast C++ ne sert qu'à la comparaison.
2. **Une tuile = une case du monde** (P6) ou un sous-découpage ; clé de contenu (empreinte de la
   géométrie), comme le cuit (P4) : « rien n'est recalculé quand rien ne change ».
3. Tuiles **cuites** hors ligne pour le décor fixe, **regénérées en jeu** pour le décor qui
   change (portes détruites, bâtiments posés par le joueur), au niveau de la tuile.
4. Coordonnées locales `f32` à la tuile, tuile placée par le monde en `f64`.
5. **Brevet à relire avant tout code** : voir section 4 (brevet Disney sur la mise à jour d'un
   maillage quand un joueur déplace un obstacle).

### 3.4 Chemins : hiérarchiques, tables, champs de flux

**Ce que c'est.** Un *chemin* se cherche par A* sur le graphe de polygones. Pour un monde très
grand, on ajoute un niveau au-dessus (*hiérarchique*) : on cherche d'abord de tuile en tuile,
puis dans chaque tuile. Un *champ de flux* est une carte de flèches vers un but commun : mille
unités qui vont au même endroit lisent la flèche de leur case, sans qu'aucune cherche de chemin.

**Meilleur connu.**
- **Champs de flux par tuiles** : conçus pour des « centaines à milliers » d'unités sur des
  cartes énormes (Supreme Commander 2) ; trois champs (coût, intégration, flux), un cache de
  tuiles, des champs « îles » `[source : Game AI Pro 1, ch. 23, Emerson]`. Limite : la mémoire croît
  avec le nombre de cases × le nombre de buts distincts `[source : Game AI Pro 1, ch. 24,
  Pentheny, simulation de foule sur mobile]`.
- **Précalcul pour le serveur** : voir 3.3 (Gravot) ; vitesse de réponse très élevée, au prix
  d'un monde figé `[source : même chapitre]`.
- **Chemins à angles libres sur maillage** : `polyanya` 0.18.0 (MIT OU Apache-2.0, 2026-10-27,
  108 572 téléchargements), « chemin optimal à angle libre sur maillage de navigation » `[source :
  crates.io]` ; l'algorithme est celui de Cui, Harabor et Grastien (IJCAI 2017) `[non
  vérifié : de mémoire]`. Bon candidat pour des chemins plus droits sans lissage.
- **Autres accélérateurs** : A* à bornes de but, Dijkstra sur grilles uniformes, JPS+, graphes de
  sous-buts, Theta* `[source : Game AI Pro 2 et 3, titres lus]`, à ne considérer que pour
  les grilles (intérieurs, mini-cartes).
- **Papier récent.** « Recast multi-thread avec A* » : **1 000 agents** simultanés à plus de
  **350 images/s** dans dix scénarios de plus en plus durs ; matériel non donné dans le résumé
  (arXiv 2602.04130, février 2026) `[source : résumé arXiv]`. À traiter comme une
  indication d'ordre de grandeur, pas comme une mesure comparable `[inférence]`.
- **Pistes lourdes.** HPA* (Botea et al. 2004) est la base des chemins hiérarchiques `[non
  vérifié : de mémoire]`.

**Nos documents.** Rien.

**Recommandation.**
- **Deux niveaux** : un *graphe de tuiles* (arêtes entre tuiles voisines, coûts en cache) pour le
  long trajet, A* ou polyanya sur le maillage de la tuile pour le détail. Le graphe de tuiles est
  mis à jour quand une tuile est regénérée.
- **Requêtes asynchrones à budget** : un PNJ envoie une requête, il marche sur un chemin
  provisoire (ligne droite vers le premier portail) puis reçoit le vrai chemin ; jamais une
  attente dans une frame.
- **Champs de flux** pour les groupes (armée, foule vers une sortie) : un but → un champ partagé,
  mis en cache par tuile.
- **Partage des chemins** : même but et même zone de départ → même chemin `[inférence]`.
- Aucune recherche de chemin ne tourne sur le thread de rendu.

### 3.5 Évitement local : ORCA et successeurs

**Ce que c'est.** Une fois le chemin connu, chaque PNJ doit éviter ses voisins qui bougent.
*RVO / ORCA* (« évitement réciproque ») : chaque agent choisit, parmi les vitesses qui ne
provoquent pas de collision à court terme, celle qui s'écarte le moins de sa vitesse voulue,
sans parler aux autres.

**Meilleur connu.**
- ORCA est devenu *la* norme du jeu vidéo ; mais ses garanties sont constamment violées en
  pratique (agents qui oscillent, coin, côtés), d'où les réglages : pénalités de « côté »,
  progrès vers le but, bibliothèque d'algorithmes gardés vivants `[source : Game AI Pro 3, ch. 19,
  Sunshine-Hill]`. L'évitement *anticipatif* (Guy et Karamouzas) lisse les mouvements `[source :
  Game AI Pro 2, ch. 19]`.
- **RVO2** (UNC, C++98, **Apache-2.0**, utilise OpenMP, 2D) `[source : dépôt snape/RVO2]`.
  Rust : `dodgy_2d` 0.5.5 (MIT OU Apache-2.0, avril 2025, 37 701 téléchargements) `[source :
  crates.io]`.
- **Formes non rondes** : Horizon Zero Dawn utilise des obstacles de vitesse *rectangulaires*
  (les robots longs ne tiennent pas dans un cercle), sans tenir compte de la rotation pendant
  l'évitement : « assez bon » ; les obstacles sont choisis par *temps de collision*, non par
  distance `[source : Game AI Pro online 2021, Ros Martínez]`.
- **GPU** : ORCA sur GPU, solveur linéaire à nous et partition de l'espace : **plus de 100 000
  personnes à 60 images/s**, jusqu'à **30 fois plus vite** qu'un processeur multicœur ; le GPU et
  le processeur de comparaison ne sont pas nommés dans le résumé (Charlton, Montaña González,
  Maddock, Richmond, CGI 2019, arXiv 1908.10107) `[source : page arXiv]`. Une synthèse annexe
  parle d'environ 30 images/s pour 500 000 agents `[non vérifié : second résumé]`. Il date de
  2019 : à refaire sur des GPU actuels.
- **Brevet** sur le tri spatial sur GPU et le chemin global qui évite des objets triés : voir 4.

**Nos documents.** Rien.

**Recommandation.** Évitement à **trois niveaux** (section 3.7) : plein ORCA 3D/2,5D pour les PNJ
proches (formes en capsule ou rectangle, temps de collision), évitement simplifié (voisins des
cases) pour les PNJ moyens, **aucun** évitement pour les PNJ lointains. Un solveur écrit à nous en
Rust propre sur colonnes SoA (SIMD) ; `dodgy_2d` sert de comparateur de banc. Le chemin GPU est
**écrit** (DEC-142) et choisi par le banc seulement au-delà d'un nombre d'agents, car la
régularité de l'image prime sur la vitesse brute `[inférence]`.

### 3.6 Portes, ascenseurs, sauts, grimpe

**Ce que c'est.** Un maillage ne sait pas ouvrir une porte ni sauter. On ajoute des *liens* : une
arête spéciale entre deux endroits, avec une action à jouer.

**Meilleur connu.**
- Detour appelle ces liens « connexions hors maillage » `[non vérifié : de mémoire ; la page lue
  ne les listait pas]`. Insomniac (Fuse) place des **volumes** de traversée avec attributs
  (sauts, murs, échelles) et laisse l'IA décider en contexte lesquels utiliser ; les PNJ
  suivent les mêmes règles que le joueur `[source : Game AI Pro 2, ch. 21, Müller]`.
- Annoter le maillage pour l'accroupi, le rampant, le pas de côté (Kirst, ch. 32).
- Mise à jour d'un chemin sur un monde que le joueur modifie : un chapitre traite d'un cas de
  jeu à plateau, peu transposable `[source : Game AI Pro online 2021, Horneman]`.

**Nos documents.** Le contrôleur de personnage (P5) fixe la capsule, la pente, la marche ;
ces bornes décident ce que le maillage accepte `[inférence]`. La spec de Trillion3D donne ces
valeurs mais elles viennent d'un moteur tiers et ne se reprennent pas (DEC-057, T3D-9).

**Recommandation.**
- Un **lien est une donnée à état** : `{ départ, arrivée, type, coût, état, réservation }`.
  Une **porte** : état ouvert/fermé/verrouillé, coût plus élevé si fermée mais ouvrable. Un
  **ascenseur** : le lien est en réalité une petite machine (appel, attente, montée) avec une
  **réservation** pour que dix PNJ ne s'y battent pas ; état répliqué comme tout état de monde.
  Un **saut ou une grimpe** : un lien dont l'exécution est une *animation à cible* (3.8).
- L'état d'un lien change la tuile **sans** la regénérer (c'est un drapeau de coût), ce qui évite
  une régénération coûteuse (et une partie du risque de brevet, voir 4) `[inférence]`.
- Générer les liens automatiquement (échelles, bords) **avec** un contrôle de CI : l'outil de
  validation par voxels cité en 3.3.

### 3.7 Foules : milliers à centaines de milliers, niveaux de détail de l'IA

**Ce que c'est.** Une foule, c'est beaucoup de PNJ ; le coût doit rester borné. On donne à chaque
PNJ un *niveau de détail d'IA* : proche = tout, moyen = simplifié, lointain = presque rien.

**Meilleur connu (publié).**
- **Assassin's Creed Unity** : réserve de PNJ « recyclés » entre basse et haute résolution ;
  limite de **40 « vraies » IA** et **120 modèles haute résolution**, pour **10 000 figurants**
  à l'écran `[source : GDC 2015, Cournoyer, résumé de la page GDC Vault]`.
- **Kingdom Come: Deliverance II** : près de **2 400 PNJ** (environ quatre fois l'original),
  dont la moitié (**environ 1 200**) dans une seule ville ; niveaux de détail d'IA qui gardent
  les journées et les réactions « même quand le joueur est loin », sans que l'interface de
  script voie les niveaux `[source : GDC 2026, Smrček, Warhorse, page GDC Vault]`.
- **Le « LOD Trader »** (Sunshine-Hill) : au lieu de seuils de distance, un *marché* qui
  répartit un budget de calcul entre PNJ selon la probabilité que le joueur remarque un défaut
  (« rupture de réalisme ») ; la résolution se fait en quelques **dizaines de microsecondes**
  par image, le résultat est approximatif `[source : Game AI Pro 1, ch. 14]`.
- **Robustesse des foules** (carte de congestion, coûts de passage), foules mobiles à mémoire
  limitée, groupes hiérarchiques (flocs, formations, petits groupes sociaux) `[source : Game AI
  Pro 2, ch. 17 et 20 ; Game AI Pro 1, ch. 24]`.
- **Simulation à distance** (« proxy ») : très ancienne idée (Chenney 2001) de remplacer la
  simulation de ce qu'on ne voit pas par un modèle bon marché `[source : résumé d'une
  recherche ; non vérifié sur le texte]`.
- **Comparaison.** Le moteur de comparaison fournit une ECS de masse avec évitement « à force »
  et un débogueur ; sa page d'accueil ne donne aucun chiffre `[source : page de documentation lue]`.
  Des messages de forum parlent de chutes à moins de 10 images/s avec une centaine de PNJ conduits
  par le composant de mouvement classique (RTX 3090), mais ce sont des anecdotes `[source :
  forum, non vérifié ; ne sert qu'à dire que le chemin « acteur complet » ne passe pas à
  l'échelle]`.

**Nos documents.** Chemin foule GPU prévu en animation (`docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` EX-19) ; les niveaux de
détail d'animation « hors champ » (CL-16) ; rien pour l'IA.

**Recommandation : quatre niveaux, décidés par un budget.**

| Niveau | Contenu | Cadence de décision | Évitement | Animation |
|--------|---------|---------------------|-----------|-----------|
| 0 « héros » | PNJ proche ou important : arbre + utilité (+ HTN), perception, ORCA complet, liens | 10-20 Hz, étalé | ORCA formes réelles | mouvement apparié + IK (3.8) |
| 1 « proche » | PNJ visible : arbre léger, perception réduite | 5-10 Hz | voisins par cases | clips mélangés |
| 2 « foule » | figurant visible : champ de flux ou voie, aucun choix | 1-2 Hz | léger | clips GPU |
| 3 « lointain » | hors champ ou hors rayon : emploi du temps, position sur un graphe de voies, pas de collision | 0,1 Hz ou à l'événement | aucun | aucune |

- Un **marché de budget** à la manière du LOD Trader décide, à chaque pas, qui monte ou descend ;
  la décision est **à budget fixe**, jamais à seuil de distance seul `[inférence, d'après
  Sunshine-Hill]`.
- **Promotion/rétrogradation sans saut** : un PNJ de niveau 3 qui devient visible reçoit une
  position **cohérente** (où son emploi du temps le met) et une pose plausible ; un « pool »
  recycle les modèles (AC Unity).
- **Le script de jeu ne voit pas le niveau** (KCD II) : même interface, résultats équivalents.
- **Le coût d'un PNJ est donné par un compteur** : « temps IA par pas » visible, avec **plafond**
  réglable ; un dépassement rétrograde, il ne ralentit pas le pas.
- **Données** : colonnes compactes par famille (position, vitesse, but, état), hors hiérarchie
  d'entités attachées (leçon de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12).
- **Montée en charge** (DEC-141) : sur une machine puissante, plus de PNJ aux niveaux hauts ; sur
  une machine modeste, moins. Le plafond *monte* avec le nombre de cœurs lus au démarrage
  (DEC-105).

### 3.8 Animation pilotée par l'IA, et raccord avec le motion matching

**Ce que c'est.** L'IA dit « va là, à cette vitesse, regarde ça » ; l'animation fabrique le
mouvement. Le *motion matching* choisit, à chaque instant, dans une base de captures, le
morceau de mouvement qui colle le mieux à la trajectoire voulue.

**Meilleur connu.**
- **Séparation des préoccupations** : l'IA émet des *intentions* (vitesse, orientation,
  action) ; la couche d'animation, seule, connaît les clips `[source : Game AI Pro 2, ch. 12,
  Anguelov]`. Même idée dans Watch Dogs 2 (appariement de pose et coordination des IA)
  `[source : Game AI Pro online 2021, ch. 8, Dragert ; titre lu]`.
- **Learned Motion Matching** (Holden, Kanoun, Perepichka, Popa, SIGGRAPH 2020) : trois réseaux
  remplacent les étapes ; on ne garde plus que les poids, la mémoire reste petite quand les données
  grossissent `[source : page de l'auteur ; aucun chiffre de mémoire ni de vitesse sur la page]`.
  Un article du studio dit qu'il n'était pas encore dans un jeu livré `[non vérifié : second
  résumé]`.
- **Environment-aware Motion Matching** (Ponton, Andrews, Andújar, Pelechano, SIGGRAPH Asia
  2025, arXiv 2510.22632) : corrige poses et trajectoires pour éviter obstacles et autres
  agents ; le résumé ne donne pas de chiffres `[source : résumé arXiv]`. C'est précisément le
  raccord « ORCA ↔ mouvement » : l'évitement de la foule modifie la trajectoire que le
  mouvement apparié suit.
- **Glissement des pieds** : une vitesse qui change trop vite provoque du patinage ; on borne
  accélération et vitesse de virage `[inférence ; chapitre « A Unified Theory of Locomotion »,
  Game AI Pro 3, ch. 18, titre lu]`.

**Nos documents.** `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` prévoit des clips, un graphe, un chemin foule GPU (EX-19), un
continuum héros/foule (Q-10, ANI-F12). Rien sur la commande venue de l'IA.

**Recommandation.** Une interface **unique et stable** entre décision et animation : la
*commande de déplacement* `{ vitesse voulue, cap, posture, action en cours, cible de saut }`,
écrite dans des colonnes par l'IA, lue par l'animation. Aux niveaux 0 et 1 : le mouvement
apparié suit la trajectoire prédite ; aux niveaux 2-3 : clips GPU à phase déphasée (une foule qui
marche **au pas** est un défaut connu de Trillion3D `[source : trillion3d-sequenceur-et-navigation.md §8.1]`). Les
sauts et grimpes sont des *actions à cible* (pose d'appui, recalage de la racine), donc
l'animation doit les offrir en P6. La trajectoire du mouvement apparié est calculée *une fois*,
partagée avec l'évitement.

### 3.9 Dialogues, comportements émergents

**Ce que c'est.** Le PNJ parle, réagit, a des habitudes ; des comportements non écrits émergent.

**Meilleur connu.**
- **Aboiements et coordination** : Splinter Cell Blacklist fait que deux soldats se parlent
  pour se répartir la fouille (« je ne crois pas, dispersons-nous ») `[source : GAP 2, ch. 28]`.
- **Personnages à besoins** (Les Sims) : Highrise a abandonné ces états internes à grande échelle
  `[source : GAP 3, ch. 34]`.
- **Dialogues et quêtes** : hors du périmètre ici ; ils relèvent du code de jeu (P7) et de
  `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` (vague 4).
- **Émergence** : la meilleure émergence « à bas prix » vient de règles simples (utilité,
  routines, rôles de groupe) plutôt que d'un esprit général `[inférence, d'après Horizon, DAI,
  Highrise]`.

**Recommandation.** Donner au moteur trois *briques* de comportement partagé, toutes
déclaratives : (1) rôles et groupes (qui mène, qui flanque), (2) *objets intelligents* (un banc
dit « on peut s'y asseoir »), (3) un *bus de rumeurs* (un événement perçu se propage aux PNJ
voisins avec délai et déformation). Le dialogue écrit se branche sur le code de jeu, et le
dialogue généré par un modèle en 3.10.

### 3.10 PNJ pilotés par des modèles de langage

**Ce que c'est.** Un modèle de langage (LLM) produit les paroles, voire des décisions, d'un PNJ.

**Meilleur connu (récent, donc daté).**
- **PUBG Ally** (Krafton avec NVIDIA ACE, bêta publique du **17 juin 2026**, billet du 25 juin
  2026) : reconnaissance vocale → petit modèle de **2 milliards de paramètres**
  (Mistral-NeMo-Minitron-2B, quantifié) → synthèse vocale, tout **sur la carte graphique du
  joueur**, tenable avec **8 Go de mémoire vidéo au total**, une carte, un mode. L'architecture
  sépare un **« système 1 »** (un arbre de comportement fait les réflexes à la cadence du jeu,
  sans attendre le modèle) et un **« système 2 »** (le modèle comprend l'intention, coordonne,
  parle) ; le modèle lit l'état du jeu par des outils qui renvoient du texte ; instructions
  stables pour réutiliser le cache de clés-valeurs ; mémoire courte (la partie) et longue (entre
  parties). Aucun chiffre de latence ni de débit n'est donné `[source : blog technique NVIDIA,
  25 juin 2026]`.
- **Cartographie systématique** (Mian et al., arXiv 2611.05427, **2 novembre 2026**) : 377
  articles examinés, 42 analysés ; temps de réponse de **2,6 à 15 s** ; mémoire courte dans 60 %,
  ancrage dans l'état du monde dans 69 %, mémoire longue dans 31 %, réflexion dans 38 %,
  recherche augmentée dans 14 % ; six « barrières structurelles » à l'adoption commerciale
  `[source : résumé arXiv]`.
- **Effet sur le joueur** : une étude contrôlée à 130 joueurs trouve que des PNJ à modèle de
  langage **augmentent la charge cognitive** (p < 0,001) sans gain significatif d'expérience
  (p = 0,195) `[source : arXiv, avril 2026, résumé]`.
- **Agents génératifs** (Park et al., 2023) : 25 agents dans une ville type Les Sims, avec flux
  de mémoire, réflexion et planification ; chaque brique aide la crédibilité `[source : arXiv
  2304.03442]`. Coûteux par conception : appels multiples par agent.
- **Hybride** : un modèle de langage choisit des compétences apprises ; 46,4 % de victoires
  contre 51,5 % pour un arbre (p = 0,103), mais 60 % de 15 joueurs le jugent le plus humain
  (EA SEED et collaborateurs, arXiv 2606.20014) `[source : résumé arXiv ; auteurs non
  vérifiés]`.
- **Petits modèles de dialogue** (arXiv 2511.10277, novembre 2025) : DistilGPT-2,
  TinyLlama-1.1B et Mistral-7B affinés, mémoires interchangeables à l'exécution ; matériel
  « grand public », aucun chiffre dans le résumé `[source : résumé arXiv]`.
- **Fournisseurs** (NVIDIA ACE, Inworld, Convai) : produits à licence fermée `[source : résumés de
  recherche, non vérifiés ; la licence de ACE n'a pas été lue]`. **Écartés** (DEC-061).

**Ce qui tourne en local.** Moteurs d'inférence Rust : `candle-core` 0.11.1 (MIT OU Apache-2.0,
2026-10-31) et `mistralrs` 0.8.1 (MIT, 2026-04-02) `[source : crates.io]` ; l'étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/005-etudes-etude-modeles-ia.md`
recommande un **processus enfant sans réseau** pour tout modèle de l'éditeur : même principe ici.

**Pièges.**
- **Latence** : 2,6 à 15 s est trop lent pour décider, correct pour *parler* si l'on masque
  (animation d'attente, texte qui s'affiche) `[inférence]`.
- **Mémoire vidéo** : le modèle se bat avec le rendu pour la même mémoire ; PUBG Ally dit
  « 8 Go au total » et a limité le contenu pour tenir `[source : même billet]`.
- **Déterminisme** : un modèle de langage ne donne pas le même texte à bit près d'une machine à
  l'autre (calcul flottant, taille de lot) `[inférence]` ; le rejeu (DEC-136) doit donc
  enregistrer le **résultat** (texte, intention), pas relancer le modèle.
- **Sécurité et coût d'auteur** : sorties à filtrer ; l'article de cartographie parle de
  « couverture de sécurité » parmi ses axes `[source : résumé]`.

**Recommandation.** Un module **`pnj-langage`**, *éteint par défaut* et absent d'un jeu qui ne le
choisit pas (DEC-101), avec cette forme :
1. L'IA classique (3.1) **décide toujours** ; le modèle ne fait que *proposer* une intention ou
   une réplique, via une interface `source de répliques` que d'autres sources (écrites,
   tirées au sort) remplissent aussi. Le jeu reste jouable sans le modèle.
2. Le modèle tourne **sur l'autorité** (le serveur ou l'hôte), jamais chez chaque client ; le
   résultat est une **commande** datée, rejouable (DEC-132, DEC-136).
3. Budget GPU explicite, déchargé à l'inactivité, **jamais** sur le chemin d'une frame.
4. Texte *grounded* : le modèle lit des faits fournis par des outils (comme PUBG Ally), pas le
   monde brut.
5. **Calendrier** : l'interface se conçoit en P6 (pour ne pas être refaite) ; la mise en œuvre
   attend l'infrastructure de modèles de P8 (DEC-135) `[inférence]`.
Un pari à mesurer : petit modèle local (≤ 4 milliards de paramètres) contre appel distant
facultatif ; le moteur ne dépend pas d'un service, un projet peut en brancher un par module.

### 3.11 IA en multijoueur : autorité, déterminisme, rejeu

**Ce que c'est.** Avec un serveur qui fait foi (DEC-136), l'IA tourne **là où est l'autorité**.
Les clients reçoivent des positions et des états, pas des décisions.

**Meilleur connu et recoupements.**
- **Rejeu exact** : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.11 vise le même monde à pas fixe sur le même binaire et la même
  plateforme `[source : docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md]`. `etude-multijoueur.md` §6 dit que le déterminisme
  « même machine, même binaire » est bon marché, le bit-à-bit entre plateformes cher `[source :
  docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md]`.
- **Un moteur de génération de maillage** (`rerecast`) annonce un mode déterministe entre
  plateformes par `libm` `[source : README rerecast]`.
- **Ordre de calcul** : un parcours parallèle donne des résultats qui dépendent de l'ordre des
  threads si l'on ne prend pas garde ; la solution est d'écrire dans des tampons doubles et
  d'appliquer dans l'ordre des identifiants `[inférence]`.
- **MMO** : toutes les routes côté serveur, tables précalculées (3.3) ; cas qui montre que l'IA
  *autoritaire* de masse est faisable et que le client ne calcule rien d'important `[source :
  GAP 1, ch. 20]`.

**Recommandation.**
- **L'IA des PNJ est un système d'autorité**, non un client qui envoie des commandes : sinon
  100 000 décisions par seconde passeraient par l'enveloppe de commandes `[inférence]`. Elle
  écrit l'état directement (c'est « de l'autorité »), tandis que les *ordres* (donner un ordre à
  un groupe, scénario, test IA de DEC-132) sont des commandes.
- **Graine par entité** : chaque aléa vient de `(graine du monde, identifiant, pas)` ; aucun
  tirage global partagé (sinon l'ordre des appels change le résultat) `[inférence]`.
- **État IA compact et dans la photo du monde** : le niveau 3 coûte presque rien à copier, le
  niveau 0 un peu plus ; sous l'option `rollback`, un PNJ « prédit » seulement s'il est proche
  d'un joueur `[inférence]`.
- **Réplication** : seuls les PNJ de niveau 0-1 près d'un joueur sont répliqués un par un ; la
  foule ambiante des niveaux 2-3 est répliquée *par graine et par zone* (clients et serveur
  tirent le même groupe de figurants, sans effet de jeu), et ne passe individuellement que si
  quelqu'un l'interagit `[inférence ; à confirmer par le banc réseau]`.
- Les PNJ à modèle de langage (3.10) : résultat enregistré, donc rejouable.

### 3.12 Outils de débogage de l'IA

**Meilleur connu.**
- **Enregistreur de jeu avec défilement** : on enregistre à chaque pas le strict nécessaire pour
  *redessiner* l'état, dans un anneau de mémoire fixe (les plus vieux pas sont libérés), puis on
  remonte le temps, avec les infos de débogage `[source : Game AI Pro 3, ch. 6, Young, Treyarch]`.
  Il note qu'ajouter le déterminisme à un moteur qui ne l'a pas est difficile, et que
  l'enregistreur évite d'en avoir besoin `[même source]`.
- **Visualisation de journaux** (FINAL FANTASY XV) : tous les choix de l'IA journalisés et
  rejouables visuellement `[source : Game AI Pro 3, ch. 3]`. **Tests automatiques de l'IA**
  `[source : Game AI Pro online 2021, ch. 1, Skarupke]`.
- Le moteur de comparaison offre un débogueur pour sa foule de masse `[source : page de
  documentation, lue]` ; je n'ai pas lu son contenu.

**Notre atout.** La photo du monde et le retour en arrière de DEC-136 donnent le défilement
*sans second mécanisme* `[inférence]` ; et DEC-132 (une IA qui joue pour tester) donne des tests
d'IA de bout en bout.

**Recommandation.** (1) **Trace de décision** par PNJ : pourquoi ce choix ? (scores d'utilité,
chemin dans l'arbre, plan HTN), dans un anneau borné, activée par commande ; (2) **superpositions
d'éditeur** (maillage, chemins, cônes de vue, évitement, niveau d'IA) comme panneaux (P3/P8) ;
(3) **commandes** `pnj.explique`, `pnj.pourquoi`, `nav.test_chemin` accessibles par terminal, MCP
et UTCP (règle 3) ; (4) **banc de scénarios** déterministes en CI (un PNJ doit contourner un
mur : critère D8 de l'audit de Trillion3D `[source : trillion3d-sequenceur-et-navigation.md §8.2]`) ;
(5) **compteurs** par niveau d'IA, par coût et par file de requêtes de chemin.

## 4. Brevets

Ce n'est pas un avis juridique : un résumé de textes publics. Les pages de Google Patents
donnent un état « actif » qu'elles disent être *une hypothèse, pas une conclusion juridique*.
Les revendications n'ont pas toutes pu être lues (page tronquée).

| Brevet | Titulaire | Sujet | État et date | Risque pour nous |
|--------|-----------|-------|--------------|------------------|
| **US 10,702,778 B2** | Disney Enterprises | mettre à jour **en cours de jeu** la carte de navigation quand un joueur déplace un obstacle (recalculer zones bloquées, praticables et leurs liaisons) puis y faire naviguer un PNJ | déposé le 2013-03-21 ; « actif » ; expiration estimée 2038-04-27 `[source : Google Patents]` | **moyen** : toute regénération de tuile après un déplacement d'obstacle y ressemble. Antériorité possible : l'outil de tuiles de Detour est ouvert et ancien, mais sa date n'est pas vérifiée `[non vérifié]` |
| **US 8,810,590 B2** | AMD | trier des points en cases sur GPU et planifier un chemin global qui évite les objets triés | déposé le 2009-07-10, accordé le 2014-08-19 ; expiration estimée 2032-09-23 `[source : Google Patents ; revendications non lues]` | **à lire** : un chemin de foule sur GPU avec cases spatiales est proche |
| **US 12,403,402 B1** | Bitpart AI | outil d'écriture de « transcriptions » converties en réseau hiérarchique de tâches ; un « directeur » met en œuvre des plans pour coordonner des PNJ | déposé le 2025-03-14 ; « actif » ; expiration 2045-03-14 `[source : Google Patents ; résumé seul, revendications non lues]` | **moyen** : proche de HTN + directeur ; ne pas bâtir exactement « transcription → réseau de tâches → directeur » |
| US 9,460,540 B2 | InterDigital / Thomson | évitement par RVO ou autre selon le temps de collision, avec informations de « traces » dans la cellule | **expiré** le 2024-11-11 pour défaut de paiement `[source : Google Patents]` | aucun |

**Ce que je n'ai pas trouvé** (recherches faites, résultats vides) : brevet sur les champs de
flux, ORCA lui-même, l'arbre de comportement, ou les PNJ à modèle de langage `[non vérifié :
absence de résultat ne vaut pas absence de brevet]`. Les recherches de brevets passent mal par un
moteur généraliste.

**Recommandation.** Même méthode que DEC-149 et DEC-161 : un **conseil en brevets** relit ces
quatre fiches avant le design de P6, plus une recherche par un professionnel sur les champs de flux,
l'évitement, l'IA à niveaux de détail et les PNJ à modèle de langage. En attendant :
(1) l'état d'un lien (porte, ascenseur) est un drapeau de coût, pas une regénération (3.6) ;
(2) pas de pipeline « transcriptions vers réseau de tâches » ; (3) le chemin GPU de foule est écrit
mais son déclenchement attend la relecture.

