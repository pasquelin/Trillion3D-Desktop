# Étude — Mondes ouverts, très grands mondes et planètes

Étude de recherche et développement (DEC-150, vague 4), écrite le 2026-11-18 par l'agent de
recherche. Elle sert la spec `docs/specs/monde.md`, le chantier P6 (monde), P6c (terrain,
végétation, eau), et touche P1, P4, P5, P6d, P8, P9, P9b, P11.

Marques : **source** (page, publication ou dépôt nommé), **inférence** (mon raisonnement ou mon
calcul pour notre moteur), **non vérifié** (résumé de recherche, page inaccessible, mémoire).
Aucun chiffre ici n'est une mesure de notre moteur.

**Ce que la recherche a pu lire.** Environ 46 requêtes web et une quinzaine de pages lues
directement. Aucune requête n'a été refusée. Trois fichiers de diapositives étaient trop gros
pour l'outil (plus de 10 Mo) : celui du placement procédural de Horizon Zero Dawn (GDC 2017),
celui du rendu d'un monde ouvert de Far Cry 5 (Advances 2018) et celui du système de terrain
de Microsoft Flight Simulator (Asobo). Leur contenu n'est donc connu que par les résumés et les
pages de présentation ; je le dis à chaque emploi. Les chiffres des diapositives restent à lire
par un humain ou par une seconde passe.

---

## 1. Ce qui est décidé, et la question que cette étude tranche

**Décidé.** Positions `f64` absolues, monde de ±2⁴² unités, pas d'origine mobile (DEC-154,
`design/ecs.md`, qui calcule un pas d'au plus 2⁻¹⁰ unité sur toute la plage). Tout est
multijoueur par défaut, avec un serveur qui fait foi (DEC-136) ; une infrastructure de serveurs
est un chantier à part (DEC-137, P9b). Les cellules du monde portent l'origine locale de la
physique et l'arbre statique (T-PHY-3), les tuiles de navigation (T-IA-4), la texture virtuelle
de terrain et les HLOD par un même producteur (T-IO-9). Océan par FFT en cascades (T-RND-26).
Un niveau se charge dans une paire de mondes en pause ; le chargement daté vient plus tard,
avec P6 et P9 (DEC-169). Chaque fonction est un module (DEC-101). La machine du mainteneur n'est
pas une référence (DEC-148) ; aucune fonction n'est absente faute de matériel (DEC-142).

**But posé.** La meilleure solution connue pour des mondes immenses, vivants et réalistes, à
120 images par seconde sans à-coup, soit 8,33 ms par image (calcul : 1 000 ms ÷ 120).

**La question.** Quelle combinaison de techniques (découpage, chargement, précision, génération,
terrain, eau, météo, population, sauvegarde, réseau, édition, données réelles) tient 120 images
par seconde sur un monde de centaines de km² ou une planète, et qu'est-ce que chaque chantier doit
déjà prévoir ? La réponse courte : **découper en cellules à clé entière sur des positions `f64`,
ne charger que ce qu'une prédiction par vitesse rend nécessaire dans un budget en millisecondes,
séparer ce qui fait foi (autorité) de ce qui n'est que vu (présentation), générer au cook ce
qui est lourd et à l'exécution seulement ce qui est léger et se refait de la même façon, et ne
sauver que l'écart avec ce que la graine redonne.**

**Limite déjà connue (P1).** Un monde qui charge ses cellules par le nœud S4 de la scène fait
monter le plancher du retour en arrière à chaque cellule (`design/scene.md`, limite de P1 :
chaque paquet appliqué est un lot d'origine `Service { owner: scene }`). Sur un monde ouvert,
le joueur traverse des cellules sans cesse : le plancher monterait sans cesse et le retour en
arrière, nécessaire à la prédiction réseau (DEC-136), ne remonterait plus qu'à la dernière
cellule chargée. **Inférence** : c'est le point le plus important de cette étude pour P1/P6 ;
la section 7 propose une voie.

---

## 2. État de l'art, technique par technique

### 2.1 Découper le monde : grilles, cellules, couches

**Ce que c'est.** Le monde est coupé en morceaux (cellules) qu'on charge et décharge ; des
couches de données (jour/nuit, quête, variante) se superposent ; des niveaux de détail lointains
(HLOD) remplacent un groupe de cellules par une version simple.

**Qui le fait.**
- *World Partition d'Unreal* : grille régulière, un fichier par acteur pour l'édition, HLOD
  construits au cook, activation sur le fil de jeu **source** (spec `monde.md`, §14). Barre à
  dépasser, pas modèle.
- *Minecraft* : régions de 32 × 32 morceaux, table d'adresses en tête, secteurs de 4 Kio,
  compression et date par morceau ; un morceau se réécrit sans réécrire la région **source**
  (Minecraft Wiki, « Region file format »). Utile pour la sauvegarde (2.10).
- *Horizon Zero Dawn* : placement des objets piloté par les données, déterministe, localement
  stable, avec des cartes de données du monde (humidité, température, distance à la rivière) que
  shaders, placement et son interrogent **source** (GDC 2017, entretien 80.lv). Son streaming
  est décrit par Guerrilla (GDC 2023, 21 mars 2023) ; page sans chiffre, diapositives non lues :
  **non vérifié**.
- *Spider-Man* : présentations GDC 2019 (Ruskin : streaming et tenue sur Blu-ray ; Santiago :
  Manhattan procédural) **source** (titres et résumés) ; contenu **non vérifié**.
- *3D Tiles 1.1* (OGC, approuvé 2022-12-17, publié 2023-01-12) : tuilage « implicite » en
  quadtree ou octree, glTF direct, métadonnées par tuile, libre de redevance **source** (OGC).

**À retenir (inférence).**
1. Une **clé de cellule entière** hiérarchique (niveau, x, y, z) vaut mieux qu'une position
   flottante : tri stable, adressable. Calcul : pour la Terre (rayon 6,4·10⁶ m, moins de 2²³),
   des cellules de 2⁸ m donnent moins de ±2¹⁵ cellules par axe : 48 bits en 3D, 8 de plus pour le
   niveau, donc 64 bits. Pour toute la plage de ±2⁴² unités, deux axes à 35 bits dépassent 64
   bits : clé de 128 bits. Le choix se fait à la compilation du jeu.
2. Un même arbre porte les cellules chargées, les HLOD et les tuiles de terrain, de navigation
   et de physique (T-IO-9, T-IA-4 demandent déjà un producteur unique).
3. Le **descripteur léger** de chaque cellule (limites, couches, empreinte, dépendances) existe
   sans charger la cellule (EX-2), dans un index en mémoire projetée.
4. Une couche est un ensemble de cellules activé par commande (EX-13) ; répliquée, elle se décrit
   par sa clé et son état, pas par ses objets.

**Pièges.** Un objet à cheval sur deux cellules (bâtiment, rivière, route) : cellule de son
pivot, plus un lien dans les voisines (EX-3). Taille de cellule : un réglage par partition,
jamais en dur.

### 2.2 Charger sans à-coup : prédire, prioriser, borner

**Ce que c'est.** Charger avant que le joueur arrive ; ce qui n'est pas prêt se dégrade
doucement, jamais ne gèle l'image.

**État de l'art.**
- *Prédiction par vitesse* : un rayon de chargement qui grandit avec la vitesse (deux morceaux
  d'avance à pied, quatre en courant) et une file qui annule les demandes d'un morceau quitté
  **source** (Cinevva, « Open world browser, part 04 », 2026-02-25 ; blog secondaire, illustration
  du principe seulement).
- *Pas de raffinement tant que les enfants chargent* : on ne divise pas un nœud de planète avant
  que ses enfants soient sur le GPU, d'où un chargement entièrement asynchrone sans trou
  **source** (Ralith, `planetmap`, « Planetary terrain »).
- *Console* : Insomniac dit avoir mis plus de densité par coin grâce à son architecture de
  streaming et au SSD ; la version PC de Rift Apart ajoute DirectStorage 1.2 avec décompression
  par le GPU et un streaming qui mesure la bande passante réelle ; sous la spécification, jusqu'à
  15 % de chargement en plus dans les zones les plus dures **source** (TechSpot, Wccftech, juillet
  2023, via la recherche). Cela ne dit rien de nos 120 images.
- *Aucune présentation lue ne publie le 99,9e centile du temps d'image pendant une traversée.*
  **Inférence** : une place à prendre (`bench/cmp-traversee`, C-6).

**Distance d'avance (inférence, calcul).** Il faut charger à `v × L + r` : `v` vitesse, `L` retard
total de la chaîne (lecture, décompression, mise en place, arbres de physique et de navigation
en arrière-plan), `r` taille de cellule. À 200 km/h (55,6 m/s) et `L` = 2 s : 111 m d'avance ;
un avion à 1 000 km/h (278 m/s) : 556 m. Chaque image à 120 Hz fait avancer de 0,46 m, puis
de 2,3 m. **`L` se mesure par disque** (HDD, téléphone, réseau : bien plus long qu'un NVMe) ;
le rayon suit `v`, il n'est pas fixe (DEC-148).

**Ce qui fait de nous les meilleurs (inférence).**
1. **Sources multiples** (joueur, cinématique, clients distants, éditeur), chacune avec rayon,
   cône, vitesse (EX-4) ; calcul des cellules voulues pur et parallèle (EX-5).
2. **Priorité reproductible** : source, niveau, cellule, distance, angle (EX-8) ; le cône de
   déplacement passe avant le dos.
3. **Budget en ms par image**, lu par le gestionnaire de résidence (T-IO-9) ; une cellule lourde
   se découpe en étapes reprenables (EX-9).
4. **Hystérésis** réglable : rayon de déchargement plus grand, délai (Q-5).
5. **Dégradation visible** : quatre niveaux de retard (EX-12), HLOD à la place d'une cellule en
   retard, rapport de ce qui a manqué.
6. **Zéro travail au repos** (D16, EX-6) ; activation par lots de colonnes (T-ECS-3, T-ECS-8),
   sans code par objet (EX-10).

**Pièges.** Un pic d'un million d'objets en une image ; physique et navigation prêtes *avant*
l'entrée dans la cellule ; un joueur qui revient sur ses pas : un cache d'éviction à budget garde
les cellules récentes.

### 2.3 La précision des positions

| Voie | Principe | Qui | Limite |
|---|---|---|---|
| Origine flottante | on recentre le monde sur le joueur | Kerbal Space Program (origine et vitesse de référence déplacées pour garder le vaisseau près de zéro) **source** (API KSP 1.12.4) | réécrit les positions visibles ; dur en réseau |
| Précision étendue | physique en double, rendu à précision émulée | Godot, option `precision=double` ; coût « en performance et en mémoire », sans chiffre **source** (doc Godot, 2026-11-18) | Godot déconseille l'option sous 8 192 m de côté ; certains cas ne gagnent rien (mappage triplanaire, particules GPU en repère monde) |
| Entiers de grille + décalage `f32` | case entière + `Transform` dans la case | `big_space` (Bevy), grilles de `i8` à `i128`, MIT ou Apache-2.0, version 0.13 **source** (dépôt) | `Transform` unique ; rien sur la physique |
| Rendu relatif au centre ou à l'œil | soustraire la caméra en double sur CPU | STK/AGI, « Precisions, Precisions » (Ohlarik, 2008) ; `CESIUM_RTC` **source** (AGI ; dépôt glTF) | matrice en double par objet qui bouge |
| Double-simple émulé | deux `f32` pour environ 48 bits | Godot (rendu) **source** | coût ALU ; certaines étapes interdites |

**Où nous en sommes (source : `design/ecs.md` §3.12, spec `monde.md` §4.4).** `f64` absolu, aucun
déplacement d'origine, conversion relative à la caméra pour le rendu, repère local de cellule
pour la physique (T-PHY-3) et la navigation (T-IA-4).

**Ce qui fait de nous les meilleurs (inférence).**
1. **Ne jamais déplacer l'origine** (DEC-154) : une position a le même sens partout, ce que les
   moteurs à origine mobile paient en réseau (Godot le dit « compliqué » en multijoueur
   **source**).
2. **Matrices en double sur CPU**, une seule réduction vers `f32` relative à la caméra ; pour les
   calculs GPU restés en repère monde (ombres lointaines, brouillard, océan), un **décalage de
   cellule en entiers** (T-RND-39 le demande déjà).
3. **Cas qui trahissent le plus** : reprojection temporelle (matrice précédente en double),
   vecteur de mouvement, ombres lointaines, décalques, particules en repère monde. Banc
   `prep-monde-precision`, pas un pari.
4. À 6 400 km, `f64` donne environ 10⁻⁹ m (`etude-usages-hors-jeu.md` §3.2) : assez. Piège :
   trigonométrie sur grands angles et tables de bruit : calculer dans le repère de cellule.
5. **Option d'origine flottante** pour les appareils où `f64` coûte trop, déclarée et mesurée
   avant d'être écrite (Godot la recommande pour les plateformes modestes **source**).

### 2.4 Génération procédurale : à la graine, au cook ou à l'exécution

**Ce que c'est.** Fabriquer du monde par règles et bruit plutôt qu'à la main. *Quand* : au cook,
à l'ouverture, à l'exécution. *Quoi* : relief, routes, bâtiments, végétation.

**État de l'art.**
- **À l'exécution, sur GPU, localement stable** : Horizon place les objets autour du joueur par
  un graphe de règles d'artiste exécuté par le GPU, environ 250 types d'objets par image en
  moyenne, plus de 500 au total **source** (GDC 2017, Jaap van Muijden ; diapositives trop
  grosses, chiffres du résumé : à relire).
- **Au cook, par outil** : Far Cry 5 génère biomes, texture du terrain, eau douce, falaises avec
  Houdini pour environ 100 km² **source** (80.lv, Étienne Carrier, GDC 2018). Spider-Man :
  Manhattan par chaîne procédurale **source** (titre, GDC 2019).
- **Par graine** : No Man's Sky génère planètes et créatures en continu depuis une graine
  **source** (page GDC 2017) ; ses écarts de sauvegarde viennent de messages de joueurs :
  **non vérifié**.
- **Règles et grammaires** : outil standard des chaînes de villes ; référence large : Smelik et
  al., CGF 2014 **source**.
- **WFC** (Gumin, 2016) : assemblage de tuiles sous contraintes, code de référence MIT **source**
  (dépôt `mxgmn/WaveFunctionCollapse`). Limites publiées : contradiction possible, décision
  NP-difficile, structure d'ensemble pauvre sur des jeux de tuiles faciles **source** (même
  dépôt). Aucun brevet trouvé (absence de résultat, pas preuve). **Inférence** : pour des
  assemblages modulaires à petite échelle, pas pour un monde entier.
- **Bruit** : crate `noise` 0.9.0, Apache-2.0 ou MIT (admises par `deny.toml`), dernière version
  2024-03-23, dépendances signalées périmées **source** (lib.rs) : entretien à surveiller.
- **Guidage par IA** : voir 2.14.

**Ce qui fait de nous les meilleurs (inférence).**
1. **Déterminisme d'abord** : toute génération est une fonction pure de (graine, clé de cellule,
   version de règle), identique sur x86-64 et arm64 : `t3dd_math` seul et un générateur à
   compteur, comme T-ECS-6.
2. **Deux étages** : le **cook** fabrique le lourd (relief érodé, rivières, routes, villes) ; l'**exécution**
   fabrique le léger sans effet sur le jeu (brins d'herbe, cailloux) sur GPU ; mêmes cartes de
   données du monde.
3. **Localement stable** : régénérer une cellule ne bouge pas ses voisines ; clé de contenu
   (règle, graine, cartes lues) pour un cook incrémental (EX-17, T-IO-4).
4. **Identité stable** des objets générés : empreinte (graine, clé de cellule, rang de règle,
   index), base de sauvegardes en écarts (2.10).
5. **L'artiste garde la main** : règles en données (graphe de matière permis pour l'apparence ;
   pour la logique, tables Rust, pas de script visuel). WFC en module facultatif avec retour en
   arrière borné.

**Piège.** Un bruit qui dépend de l'ordre des appels ; `f32` à 100 km : calculer en repère de
cellule en `f64`, puis réduire.

### 2.5 Le terrain

**Ce que c'est.** Un champ de hauteurs très grand, avec couches de matière, routes creusées,
trous, grottes, traces de pas.

**État de l'art.**
- **Geometry clipmaps** (Losasso et Hoppe, SIGGRAPH 2004) : grilles emboîtées autour de la
  caméra, rechargées pas à pas ; carte de 40 Go compressée environ 100 fois, 60 images par seconde,
  matériel non indiqué **source** (`hhoppe.com/proj/geomclipmap`). Ancien, mais l'idée « ne pousser
  que la différence » vit encore.
- **Quadtree piloté par le GPU** : Far Cry 5 décrit un calcul pour niveau de détail, élimination,
  jointure et rendu d'un champ de hauteurs **source** (résumé GDC 2018, Jeremy Moore ; diapositives
  non lues). Far Cry 4 : texture virtuelle adaptative pour terrain et décalques **source** (GDC
  2015, Ka Chen).
- **Texture virtuelle** : T-IO-9 et `etude-assets-streaming.md` ; rien à refaire.
- **Données réelles** : Flight Simulator s'appuie sur les tuiles de Bing Maps, 2 pétaoctets de
  données aériennes, et une IA qui détecte arbres et bâtiments **source** (Xbox News ; PCGamesN ;
  diapositives Asobo non lues).
- **Voxels** (grottes, surplombs) : *Transvoxel* (Lengyel) raccorde les niveaux de détail ; crate
  `transvoxel` 2.0.0 (novembre 2025), MIT ou Apache-2.0 **source** (docs.rs). Libre de brevet :
  un seul billet, **non vérifié**. *OpenVDB* est passé de MPL-2.0 à Apache-2.0 **source** (dépôt) ;
  C++, donc comparaison seulement.
- **Cartes de hauteurs à couches** (surplombs, grottes) sur GPU : VMV 2024 **source** (résumé ;
  article non lu).
- **Érosion** : GPU depuis Mei et al. (2007) ; CGF 2024 « Real-time Terrain Enhancement with
  Controlled Procedural Patterns » : motifs d'érosion générés et rendus sur GPU **source**
  (résumé ; chiffres **non vérifiés**, page en accès refusé). L'érosion physique complète
  demande des centaines à des milliers d'itérations : au cook **source** (Smelik et al.).
- **Déformation** (neige, boue) : carte centrée sur le joueur, en cible de rendu qui le suit ;
  traces permanentes dans Red Dead Redemption 2 selon des critiques **source** (billets
  d'amateurs ; aucune présentation de Rockstar : **non vérifié**).

**Ce qui fait de nous les meilleurs (inférence).**
1. **Un terrain, deux représentations** : une carte de hauteurs par tuile de cellule (collision,
   navigation, hauteur d'eau, placement) et un maillage de rendu déduit par le GPU, jointures
   verrouillées bord à bord ; même producteur que la texture virtuelle (T-IO-9).
2. **Trous** par masque ; **grottes et surplombs** en volumes voxel locaux rattachés à la
   cellule (module `terrain.volumes` facultatif), jamais le cas général.
3. **Déformation** par carte locale, avec relaxation ; écriture permanente optionnelle dans
   l'écart de la cellule (2.10).
4. **Édition** : seul le cook de la tuile et de ses voisines directes est refait (T-IO-4).

**Pièges.** Fissures entre niveaux ; arbres qui flottent quand le niveau de détail change la
hauteur (lire le niveau le plus fin) ; temps de cook de 100 km² (`prep-monde-cook`).

### 2.6 Les planètes

**État de l'art.** Un quadtree par face d'un cube projeté sur la sphère, avec une projection qui
répartit mieux la précision (Zucker et Higashi) ; matrices en `f64` sur CPU puis réduction en une
matrice jointe `f32` ; un développeur a abandonné la génération de sommets sur GPU pour le CPU
à cause de la précision **source** (Ralith, « Planetary terrain »). Star Citizen : positions en
64 bits, travail porté sur physique et positionnement **source** (entretien de Sean Tracy, via la
recherche ; détails **non vérifiés**). MSFS : la Terre par tuiles (2.5). 3D Tiles pour les
globes (2.13).

**Ce qui fait de nous les meilleurs (inférence).** Un module `planete` facultatif : quadtree de
cube, la clé de cellule porte la face, terrain et atmosphère reliés au ciel de `etude-rendu.md`.
**Une cellule est un petit plan tangent** : physique, navigation et placement ignorent la
sphère ; seuls le rendu lointain et le streaming (horizon, courbure) la connaissent. La plage de
±2⁴² m est du même ordre que la distance Soleil–Neptune (environ 4,5·10¹² m, **non vérifié**) :
une planète y tient très largement, un système solaire à peine ; il se découpe en **repères
emboîtés**, comme `big_space` par grilles imbriquées **source** (dépôt). À décider avec P6.

### 2.7 L'eau à grande échelle

**Ce que c'est.** Océans, rivières, lacs, ondes, et leur interaction avec les corps et la lumière.

**État de l'art.**
- **Océan par FFT en cascades** (Tessendorf, 2001) : Sea of Thieves en est une implémentation
  **source** (Rare, SIGGRAPH 2018). `GodotOceanWaves` (MIT) : spectre TMA, FFT de Stockham en
  calcul, plusieurs cascades, écume au signe négatif du jacobien ; limites : motifs répétés au
  loin, coût de transfert CPU-GPU en calcul asynchrone, à-coups sur les images qui exécutent la
  passe malgré la répartition **source** (README, 2026-11-18). Aucun temps donné.
- **Système complet** : *Crest* (Unity), MIT, ne tourne que sur Unity ; page sans chiffre
  **source** (dépôt).
- **Rivières** : « Procedural Riverscapes » (Peytavie et al., CGF 2019) dérive un réseau d'un champ
  de hauteurs, creuse le lit, construit un arbre de primitives d'écoulement, en temps réel
  **source** (CGF vol. 38). Lacs et rivières à grande échelle : rapport de Brême (CGI 2022),
  titre seulement.
- **Ondes** : eau peu profonde sur GPU (Mei et al., 2007), cité par `etude-matieres-eclairage.md`.
- **Brevet** : US 8,232,999 B2 (DreamWorks Animation, priorité 2008-01-22, accordé 2012-07-31,
  échéance estimée 2031-05-26, statut « actif » en hypothèse). Revendication 1 : modèles de
  vagues primaire, secondaire, tertiaire à fréquences croissantes, combinés en un modèle
  optimisé, avec calcul de hauteur en un point **source** (Google Patents, 2026-11-18).
  **Inférence** : l'idée de cascades de fréquences y ressemble ; je ne peux pas dire si la
  revendication couvre la nôtre. **Non tranché** : conseil en brevets avant le design de P6c.

**Ce qui fait de nous les meilleurs (inférence).**
1. **Un champ de hauteur d'eau** lu par physique (T-PHY-14), son, navigation, rendu, végétation :
   tuile de cellule avec hauteur de surface.
2. **Océan** : cascades FFT en calcul, résolution et nombre réglables par niveau de rendu ;
   **repli de Gerstner** à peu de termes sans changer le contrat.
3. **Rivières et lacs** : écoulement par primitives le long d'une courbe, vitesse lue par les
   corps flottants. **Ondes** : carte locale autour de chaque perturbation, à budget.
4. **Un seul ordre de passes** au-dessus et sous l'eau (CL-14).
5. Aucun coût publié d'un océan complet (B8 de l'étude matières ; je n'en ai pas trouvé non
   plus) : `prep-monde-eau`.

**Piège.** À 120 images par seconde, la FFT doit tenir sans qu'une image sur N soit lourde ;
alterner les cascades, une par image, aplatit la courbe.

### 2.8 Météo, jour-nuit, vent

- **Nuages** : Guerrilla (Nubis) vise environ 2 ms de GPU en 2015, annonce environ 2 ms en 2022,
  puis « Nubis Cubed » en voxels (SIGGRAPH 2023) **source** (pages Guerrilla, Advances) ; les
  4 à 6 ms d'un blog de 2026 : **non vérifié**. Le ciel est tranché par `etude-rendu.md`.
- **Vent** : Ghost of Tsushima : « vent guidé » (un vecteur du héros vers l'objectif) et
  vortex, volume avant précision, « aucune vraie dynamique des fluides » **source** (Game
  Developer, GDC 2021, via la recherche). Herbe : 83 000 brins pour 2,5 ms, billet sans
  citation : **non vérifié**.
- **Cartes de données du monde** : Horizon unifie météo, matières, placement et son **source**
  (80.lv).

**Ce qui fait de nous les meilleurs (inférence).**
1. **Météo = fonction du temps du monde, de la position et de la graine** : un client qui rejoint
   la retrouve sans l'avoir reçue ; un orage voulu par le jeu est une commande.
2. **Champ de vent** en grille de cellules + vortex locaux, un seul pour végétation, tissu,
   particules et son.
3. **Temps du monde** unique et daté (DEC-181), lu par ciel, lumière, emplois du temps, végétation.
4. **Humidité et neige** : couches par cellule (vernis d'eau, `etude-matieres-eclairage.md`).

### 2.9 Population et circulation (avec P6d)

`etude-pnj-navigation.md` couvre le budget d'IA par pas (T-IA-1), les niveaux de détail et la
décision étalée (T-IA-2). Ajouts : Warhorse (GDC 2025, Petr Smrcek) annonce des milliers de PNJ
complexes à 60 images par seconde par niveaux de détail d'IA **source** (résumé ; contenu **non
vérifié**). Aucun retour d'expérience de GTA ou d'Assassin's Creed n'a pu être lu ; un simulateur
« hybride » universitaire commute entre trafic de fond bon marché et trafic fin **source**
(résumé, **non vérifié**).

**Ce qui fait de nous les meilleurs (inférence).**
1. **Graphe de routes et de trottoirs par cellule**, cuit avec la cellule (voies, sens,
   croisements, capacité).
2. **Quatre niveaux de circulation** : *flux* (une densité par segment), *agrégé* (véhicules sans
   physique sur le graphe), *simulé* (évitement), *physique* (corps rigides) ; décidés par le
   budget, jamais par la seule distance (T-IA-1).
3. **Population semée** : (graine de cellule, heure du monde) dit qui est là ; seules les
   exceptions voyagent (T-IA-8).
4. **Passage de niveau sans saut** : position fractionnaire sur la voie, changement hors du
   cône de vue.

### 2.10 Mondes persistants et sauvegarde

**État de l'art.**
- **Écarts avec un état de départ** : l'approche « sauver seulement les changements depuis l'état
  de départ » est décrite par plusieurs billets pour des mondes procéduraux (graine + écarts) et
  des moteurs d'entités (instantanés de base puis écarts, avec les identifiants d'entités
  détruites) **source** (Rampant Coyote ; KeenEyes `DeltaSnapshot` ; discussions de développeurs).
  Le risque principal, cité par un billet de The Machinery : si l'algorithme de génération change
  entre la sauvegarde et le chargement, les identifiants ne correspondent plus **source**
  (billet Machinery, « Save game system, part 3 »).
- **Fichiers en secteurs** : le format de régions de Minecraft (2.1) réécrit un morceau sans
  réécrire la région **source** (Minecraft Wiki).
- **No Man's Sky** : les modifications du terrain sont gardées à part de la graine **source**
  (couverture de presse sur la mise à jour « Synthesis », 2016) ; format exact **non vérifié**.

**Ce qui fait de nous les meilleurs (inférence).**
1. **Sauvegarde = écart de chaque cellule**, jamais le monde entier : fichier par cellule ou par
   région (grappe de cellules), écrit en place par secteurs, avec date et empreinte de la version
   de cellule de départ. Un monde de centaines de km² reste une sauvegarde de quelques
   mégaoctets si le joueur n'a touché qu'une partie.
2. **Version de génération** dans chaque écart : si la règle a changé, l'écart est rejoué sur
   une cellule régénérée par une migration déclarée, ou refusé avec un rapport, jamais appliqué
   à tort. Identités stables de 2.4.
3. **Les objets déplacés, détruits, créés** sont trois sortes d'écarts : *modifié* (champs qui
   changent), *supprimé* (tombstone), *ajouté* (objet nouveau avec son identité). Les
   modifications de terrain s'écrivent comme tuile modifiée (carte de deltas de hauteur).
4. **Écriture en fond, par lots, sans bloquer** : un écart est écrit quand sa cellule est
   déchargée, ou à intervalle, sur un fil d'I/O (règle : rien ne bloque une frame).
5. **Même format pour sauvegarde locale, serveur persistant (P9b) et point de reprise de
   multijoueur** (le joueur qui rejoint lit l'écart avec l'empreinte).

**Piège.** La cohérence entre cellules : un objet qui franchit la frontière entre deux cellules
pendant l'écriture. Règle : l'écart appartient à la cellule qui détient l'objet à la date de
l'écriture, et le transfert est une transaction à deux cellules.

### 2.11 Mondes partagés

`etude-multijoueur.md` a déjà tranché l'essentiel (serveur qui fait foi, pertinence par
cellule). Ce que la recherche monde ajoute :

- **Zones d'intérêt par cellule** : le réseau n'envoie que les entités des cellules vues par le
  client ; la clé de cellule sert de clé de pertinence (T-IA-8 : « pertinence sur l'index de
  cases »). **Inférence** : la clé entière est mieux qu'un rayon flottant, car elle se trie, se
  hache et se diffuse par abonnement.
- **Serveurs par zones** : Star Citizen a livré le maillage statique des serveurs en décembre
  2024 (jusqu'à 500 joueurs par partition) ; le maillage dynamique, qui déplace les zones selon
  la charge, reste en développement en février 2026 **source** (wiki Star Citizen ; MassivelyOP,
  2026-02-06 ; rapports de communauté, **non vérifié** pour les détails). Les articles
  universitaires notent le compromis : équilibrer le nombre de joueurs par zone augmente les
  échanges entre serveurs et les passages d'un joueur d'une zone à l'autre **source** (articles
  Toronto et Calgary, via la recherche).
- **Brevet** : la demande US 2010/0113159 (partition de mondes virtuels en cartes confiées à des
  serveurs par équilibrage de charge) apparaît dans la recherche ; son sort (accordée ou non) est
  **non vérifié** ; à joindre à la lecture du conseil (section 3).
- **Chargement daté** : le pas où une cellule entre doit être le même pour tous les mondes qui la
  simulent (DEC-169). Voir section 7 : c'est le point d'attache de la limite de P1.

**Ce qui fait de nous les meilleurs (inférence).** Dès P9 : *un serveur, des cellules*,
pertinence par clé, sans serveurs par zones. En P9b : une zone de serveur est **un ensemble de
cellules** (une région) et un serveur « possède » ses cellules ; la migration d'une cellule d'un
serveur à l'autre est l'extraction de ses entités (T-ECS-8 `World::extract`) et sa
réinsertion. Ce n'est pas dans le périmètre de cette étude de le concevoir ; elle dit seulement
que la cellule est l'unité qui permet de le faire.

### 2.12 Outils pour de grands mondes

Sur l'étude équipe (DEC-143, DEC-145), la taille ajoute (inférence) : **un fichier par cellule ou
par région** (World Partition fait un fichier par acteur pour la même raison, **source** spec
`monde.md`) ; **cook par cellule**, incrémental par empreinte (EX-17), avec l'état de chaque
cellule dans le panneau de monde ; **édition d'un monde plus grand que la mémoire** par les
mêmes sources et le même gestionnaire de résidence que le jeu ; **verrou par région** (Git LFS) ;
**reconstruction en fond** de la tuile, de sa texture virtuelle, de ses HLOD, navigation et
physique après une retouche.

### 2.13 Données réelles : SIG, cartes, photogrammétrie

**État de l'art.**
- **3D Tiles 1.1** (2.1), libre de redevance, glTF direct, tuilage implicite, métadonnées **source**
  (OGC).
- **cesium-native** : bibliothèque C++ sous Apache-2.0 : sélection de tuiles, cache, décodage,
  calculs sur l'ellipsoïde WGS84 ; elle sert de base à Cesium pour Unreal, Unity, Omniverse et
  O3DE ; l'interface n'a pas de garantie de compatibilité avant la version 1.0 **source** (dépôt,
  lu le 2026-11-18). C'est du C++ : **nous ne la lions pas** (AGENTS.md : tout en Rust) ; elle sert
  de comparaison et de référence de tests.
- **Photorealistic 3D Tiles de Google** : usage de visualisation seulement ; pas de pré-chargement ni
  de téléchargement en masse ; hors ligne interdit ; pas de modèles dérivés ; l'attribution est
  obligatoire dans une ligne **source** (conditions de Google Maps Platform, lues le 2026-11-18).
  Le contenu ne peut donc ni être mis dans le paquet livré, ni servir à fabriquer notre terrain.
- **Relief mondial** : le MNT Copernicus GLO-30 (30 m) est gratuit avec une mention obligatoire
  (« produced using Copernicus WorldDEM-30 © DLR e.V. ») pour les données modifiées, avec une
  restriction d'accès pour quelques pays ; l'usage commercial exact : **non vérifié** (relire la
  licence) **source** (licence COPDEM-30, ESA/Copernicus). L'*USGS 3DEP*, *OpenStreetMap* (ODbL) et
  *Overture Maps* : conditions **non vérifiées** par cette recherche, qui n'a pas pu les lire.

**Ce qui fait de nous les meilleurs (inférence).**
1. **Un module `geo`** (P11, avec ce que P6 prévoit) : lecteur de 3D Tiles 1.1 **écrit par nous
   en Rust** (la norme est ouverte et libre de redevance), sélection par erreur d'écran dans le
   même arbre de cellules que le reste, tampon de décodage en tâche de fond, passage par le
   gestionnaire de résidence (T-IO-9).
2. **Repère local par tuile** : WGS84 en `f64`, tuile en `f32` locale, comme une cellule.
3. **Sources de données déclarées avec leur licence** : l'éditeur montre la licence et la
   mention obligatoire de chaque source ; les données sous conditions strictes (Google) ne sont
   jamais cuites.
4. **Données réelles = entrée de génération**, non du livré : un cook peut lire un MNT et
   générer le terrain (avec érosion ajoutée) ; ce qui sort est notre donnée (selon la licence).
5. Une seule couche de données `géo` s'active par commande (EX-13).

### 2.14 Génération guidée par IA, en comparaison

- **Modèles de monde en direct** : Genie 3 (Google DeepMind) génère des mondes interactifs en
  720p à 24 images par seconde pour quelques minutes de cohérence (de 60 s à quelques minutes
  selon les sources) **source** (BDTechTalks 2025-08-07 ; The Decoder ; les sources diffèrent sur
  l'accès et la durée). Ce n'est pas un moteur : pas de persistance, pas de réseau, pas de
  contrôle d'objets.
- **Monde statique exportable** : World Labs Marble produit un monde sauvé, exportable en
  *Gaussian splats* **source** (BDTechTalks 2025-09-19) ; Tencent HY-World 2.0 donne aussi des
  maillages **source** (même recherche, **non vérifié** pour le détail).
- **Terrain par diffusion** : *InfiniteDiffusion / Terrain Diffusion* (Goslin, arXiv 2512.08309,
  soumis le 2025-12-09, v4 le 2026-05-03) : génération paresseuse, infinie, avec accès à temps
  constant et cohérence de graine, annoncée « neuf fois plus vite que la vitesse orbitale sur un
  GPU grand public » ; l'article est sous CC BY 4.0, le dépôt a sa propre licence **non vérifiée**
  **source** (arXiv). *TerraFusion* (arXiv 2505.04050) fait la géométrie et la texture ensemble
  avec un adaptateur de croquis ; *Earthbender* (MIG 2025) est interactif sur croquis **source**
  (résumés de recherche).
- **Générateurs procéduraux ouverts** : Infinigen (Princeton) : licence BSD 3 clauses, basé sur
  Blender **source** (infinigen.org, arXiv 2306.09310).

**Jugement (inférence).** Ces modèles sont des **outils d'auteur**, jamais du runtime à 120 images
par seconde : leur sortie est bruitée de temps en temps, ils consomment le GPU que le rendu
doit tenir (DEC-173 interdit de prendre le budget de l'image), et ils ne sont pas déterministes
d'une machine à l'autre. Leur place : P8c, dans l'éditeur, pour proposer une carte de hauteurs
ou un croquis, que le cook transforme en donnée de projet ; **jamais** en chemin livré. Ce que la
génération par règles garde sur eux : déterminisme, graine, stabilité locale, contrôle.

---

## 3. Brevets et licences rencontrés

| Sujet | Référence | Ce qui est lu | Statut | Effet |
|---|---|---|---|---|
| Océan en couches de fréquence | US 8,232,999 B2, DreamWorks Animation | revendication 1 : modèles de vagues primaire, secondaire, tertiaire à fréquences croissantes, combinés ; priorité 2008-01-22, échéance estimée 2031-05-26 (Google Patents, statut « actif » en hypothèse) | **non tranché** : à lire par le conseil avant P6c | ne pas écrire l'océan de P6c avant la lecture ; garder le repli de Gerstner prêt |
| Flux d'événements de visibilité par région de vue | US 9,489,762 B2, Primal Space Systems | résumé : le serveur envoie ce qui est visible d'une région de vue et pas de la précédente quand la probabilité de passer de l'une à l'autre dépasse un seuil ; priorité 2010-06-30, échéance estimée 2033-01-01 (Google Patents, statut en hypothèse) ; les revendications n'ont pas été lues | **non tranché** | **ne pas** concevoir de « deltas de visibilité précalculés par région de vue » ; notre streaming par cellule et par distance est différent mais le conseil doit le confirmer |
| Partition de mondes virtuels par serveur | US 2010/0113159 (demande) | résumé de recherche seulement | sort **non vérifié** | pour P9b |
| WFC | aucun brevet trouvé | le code de référence est MIT | non vérifié (absence de résultat n'est pas une preuve) | module facultatif |
| Transvoxel | aucun brevet trouvé ; un billet le dit libre | | **non vérifié** | lire avant d'adopter |

Licences : `noise` 0.9.0 (Apache-2.0 ou MIT), `transvoxel` 2.0.0 (MIT ou Apache-2.0), `big_space`
(MIT ou Apache-2.0), WFC de Gumin (MIT), GodotOceanWaves (MIT), Crest (MIT), cesium-native
(Apache-2.0, C++), OpenVDB (Apache-2.0, C++), Infinigen (BSD-3-Clause). Toutes sont dans la
liste blanche de `deny.toml` (MIT, Apache-2.0, BSD-3-Clause). **Aucune n'est recommandée comme
dépendance directe** : les trois bibliothèques C++ sont des comparaisons, les crates Rust et les
dépôts libres servent de lecture d'idées ou de comparateurs de banc (comme DEC-185 pour kira).

---

## 4. La combinaison recommandée

```
Positions f64 absolues (DEC-154) + clé de cellule entière hiérarchique (nouveau)
   -> sources de streaming (position, vitesse, cône) -> prédiction v×L + r
   -> cellules voulues (fonction pure) -> file à priorité, budget en ms -> résidence unique
Cellule = deux classes :
   AUTORITÉ (objets de jeu, physique statique, navigation, persistants : monde simulé, daté)
   PRÉSENTATION (terrain visible, végétation, HLOD, eau, ciel : hors de la photo du monde)
Génération : cook (lourd) + GPU à l'exécution (léger), même graine
Sauvegarde = écart par cellule + version de génération ; réseau = pertinence par clé de cellule
```

**Pourquoi cela bat ce qui existe (inférence).** Contre l'origine flottante : pas de
réécriture de positions, pas de conversion réseau. Contre World Partition : activation par lots
de colonnes en parallèle, sans code par objet ni ramasse-miettes global, retard mesuré et visible.
Contre un streaming à rayon fixe : `v × L` avec `L` mesuré par disque. Contre la génération « tout
à l'exécution » : le lourd est cuit, tout est reproductible. Contre la sauvegarde monolithique :
écarts par cellule avec version de règle. Les **deux classes** évitent que chaque cellule fasse
monter le plancher du retour en arrière.

**Paris à mesurer.** Une cellule d'un million de composants s'active en plusieurs images sans
dépasser environ 1 ms par image à 120 Hz (`prep-monde-activation`) ; `f64` sur CPU plus repères
de cellule suffisent, sans double-simple sur GPU, pour les ombres lointaines à 1 000 km
(`prep-monde-precision`) ; le cook de 100 km² est assez court et incrémental (`prep-monde-cook`) ;
le coût d'un océan FFT par famille de GPU (`prep-monde-eau`) ; le chargement daté d'une cellule
d'autorité reste compatible avec le retour en arrière (section 7).

---

## 5. Par plateforme (DEC-148, DEC-142)

| Plateforme | Ce que cette étude change | Ce qui est conçu sans mesure |
|---|---|---|
| **Windows (x86-64, D3D12)** | lecture par DirectStorage (file profonde, décompression GPU), géométrie de terrain par mesh shaders ou calcul, texture éparse matérielle | tout ce qui est mesuré ici sur macOS ; DirectStorage jamais mesuré chez nous |
| **Linux (x86-64 et ARM64, Vulkan)** | io_uring, extensions de texture éparse Vulkan, mmap pour l'index de cellules | idem |
| **macOS (Metal 4, Apple Silicon)** | mémoire unifiée : la texture de terrain et la hauteur lue par le CPU et le GPU sans copie ; Metal IO | c'est la machine de mesure du moment, **pas** une référence : un chiffre d'ici ne vaut pas ailleurs |
| **Xbox, PlayStation** | SSD fixe et connu : le retard `L` d'un streaming est réglé une fois, le rayon de chargement peut être serré ; les kits ne sont pas accessibles ici | tout : aucun kit de console sur la machine ; chemin écrit, bloqué et visible (DEC-142) |
| **Android, iOS** | disque flash plus lent et partagé, mémoire de 4 à 8 Go (chiffre générique, **non vérifié** pour un modèle donné), chaleur : cascades d'océan en nombre réduit, terrain à tuiles plus petites, foule à budget bas, option d'origine flottante (2.3) | tout (aucune mesure sur appareil) |
| **Web (WebGPU, export)** | pas de texture éparse matérielle (table logicielle, T-IO-9) ; tuiles servies par requêtes HTTP à plage (3D Tiles s'y prête) ; mémoire de l'onglet limitée (**non vérifié** : la limite du moteur d'exécution WebAssembly est à lire) | tout ; la cible est Trillion3D (le moteur web) |
| **HDD ou réseau lent** (toutes plateformes) | `L` plus long : rayon de chargement plus large, deux niveaux de qualité en attendant (HLOD d'abord) | à mesurer par `prep-monde-prediction` avec profils de disque simulés |

**Version GPU (DEC-173).** Ce qui gagne à tourner sur GPU quand il a du temps libre, et ce qui
doit rester sur le CPU : *GPU* : placement de détail (herbe, cailloux, Horizon le fait sur GPU),
érosion de rafraîchissement local, FFT d'océan (GPU seulement, avec repli CPU de Gerstner),
déformation locale du sol, carte de vent, remplissage des tuiles de hauteur à partir du bruit.
*CPU, identique entre machines* : génération qui entre dans l'autorité (positions des objets de
jeu, routes, villes), sélection de cellules, priorités, écarts de sauvegarde, trafic simulé qui
touche au jeu. Règle : tout ce qui est généré par GPU et qui n'a pas d'effet sur l'autorité est
présentation ; ce qui a un effet est cuit ou généré sur CPU de façon déterministe.

---

## 6. Ce que les designs déjà écrits doivent prévoir dès maintenant

Les noms de designs et de sections ci-dessous sont ceux des fichiers de `docs/design/` lus pour
cette étude (`ecs.md`, `scene.md`, `frame.md`, `core.md`) ; je cite `scene.md` (limite de P1) et
`ecs.md` §3.12 et §3.17.2 ; le reste est à proposer à leurs auteurs.

| Design | Section | À prévoir |
|---|---|---|
| `ecs.md` | §3.12 (positions) | un type de **clé de cellule** entier, sans conversion de repère implicite (EX-26) ; le même type sert de clé de `group_by` (T-ECS-4) ; une conversion f64 → relatif caméra écrite une fois dans `t3dd_math` |
| `ecs.md` | §3.17.2 (plancher du retour) | une classe d'origine « cellule déterministe » : un chargement dont le contenu est une fonction pure de (empreinte de cellule, écart) et qui se rejoue par re-chargement ; elle ne monte pas le plancher (section 7) |
| `scene.md` | limite de P1, nœud S4, StableId | identité des objets d'une cellule générée = empreinte (graine, clé de cellule, règle, index) ; le niveau de départ d'un écart est identifié par l'empreinte de la cellule |
| `frame.md` | chargement daté (DEC-169) | un évènement « la cellule X, version H, entre au pas N » qui est une entrée de la simulation, comme une commande |
| `core.md` / socle | générateur aléatoire | un générateur à compteur, identique sur x86-64 et arm64, avec test (T-ECS-6) ; pas de dépendance au `rand` de la bibliothèque pour la génération |
| `reglages.md` | tout | rayon, vitesse de référence, taille de cellule, budgets, hystérésis, cascades d'océan, nombre de niveaux de trafic : tous réglables (règle 4) |
| `commandes.md` | pilotage | `world.cell.load/unload/state`, `world.source.*`, `world.layer.*`, `world.seed.get/set`, `world.delta.save/load` (règle 3) |

---

## 7. Où le reste se range dans le plan, chantier par chantier

**P1 d'abord.** *La limite connue* (inférence, à concevoir avec P6 et P9) : **deux classes de
contenu de cellule.** (a) *Présentation* : jamais dans le monde simulé, donc aucun plancher ;
magasin de rendu hors photo. (b) *Autorité* : entre par un lot d'origine nouvelle « cellule
déterministe », dont le contenu est fonction de l'empreinte de cellule et de l'écart sauvé ; le
retour en arrière le rejoue comme une commande datée au lieu d'un service non rejouable. C'est le
« chargement daté » de DEC-169, cellule par cellule. En attendant, P1 garde la limite documentée
et le test qui la montre. Ajouter au socle la clé de cellule et le générateur à compteur.

- **P2** : rien ; texture éparse et mesh shaders servent le terrain (T-IO-9).
- **P3, P3c** : matrices en double pour la reprojection temporelle ; ombre lointaine relative à
  la caméra (T-RND-39) ; vernis d'humidité par cellule.
- **P4** : paquet par cellule (T-IO-6), descripteurs légers en mémoire projetée, clé de contenu
  des règles de génération, cuisson des tuiles de hauteur, de navigation et d'arbres de physique,
  format des écarts de sauvegarde, décodeur 3D Tiles (partagé avec P11).
- **P5** : arbres statiques et origine locale par cellule (T-PHY-3) ; flottaison (T-PHY-14).
- **P6** : clé de cellule, sources multiples, prédiction `v × L + r`, budget, hystérésis, deux
  classes, couches, HLOD à clé de contenu, graine, temps du monde et météo déterministes, écarts de
  sauvegarde, événements d'activation (T-IA-4), conversion de repère unique.
- **P6c** : terrain, eau, végétation, module `planete` ; **océan après la lecture du brevet**.
- **P6d** : graphe de routes par cellule, quatre niveaux de circulation, population semée.
- **P8** : panneau de monde, cook par cellule en fond, verrous par région, aperçu par graine,
  outils de terrain. **P8c** : IA qui propose un relief, jamais en chemin livré.
- **P9** : pertinence par clé, chargement daté (DEC-169), sauvegarde par écart côté serveur.
  **P9b** : zones = ensembles de cellules, migration par extraction (T-ECS-8), brevets de
  partition lus avant le design.
- **P10** : photogrammétrie et très gros maillages par la géométrie virtualisée, HLOD par le même
  arbre. **P11** : module `geo`, sources avec licence et mention obligatoire.

---

## 8. Bancs de préparation (sur la machine de référence, à publier avec matériel et commit)

| Banc | Question | Mesures |
|---|---|---|
| `prep-monde-activation` | une cellule de 10³, 10⁴, 10⁵, 10⁶ entités s'active-t-elle en lots sous 1 ms par image ? | 99,9e centile du temps d'image à 120 Hz, activation allumée et éteinte ; nombre d'images d'étalement |
| `prep-monde-prediction` | de quelle avance a-t-on besoin selon la vitesse et le disque ? | taux de cellules en retard à 5, 55, 278 m/s, avec profils de latence simulés (NVMe, SATA, HDD, mobile, réseau) ; retard `L` mesuré par étape |
| `prep-monde-precision` | l'erreur en pixels et en mètres à 10, 100, 1 000, 6 400 km, avec matrices en double ? | écart de sommet, dérive des ombres lointaines, reprojection temporelle, avec et sans double-simple (rejoint B-om-9 et `prep-physique-cellules`) |
| `prep-monde-cle` | clé 64 bits contre 128 bits, tableau contre table de hachage, 10⁶ cellules | recherche par seconde, mémoire, tri |
| `prep-monde-terrain` | quadtree piloté par le GPU contre clipmap, 100 km² | temps GPU, jointures, mémoire ; sur chaque famille de GPU |
| `prep-monde-eau` | cascades FFT 256² et 512², 3 et 4 cascades, avec repli de Gerstner | temps GPU par image et sur l'image la plus lourde (le piège du dépôt cité), mémoire |
| `prep-monde-genese` | déterminisme et coût de la génération (bruit, érosion, placement) | résultat identique bit à bit x86-64 / arm64 pour la part « autorité » ; temps par km² au cook et sur GPU |
| `prep-monde-cook` | cook d'un monde de 100 km², entier et incrémental | durée, nombre de cellules refaites après un changement de règle |
| `prep-monde-ecarts` | sauvegarde par écart : 10⁴ et 10⁶ objets modifiés | taille, temps d'écriture en fond sans bloquer, relecture, migration de version |
| `prep-monde-3dtiles` | sélection et chargement d'un jeu de 10⁵ tuiles | débit, mémoire, temps d'image pendant un survol rapide |

La circulation partage `foule-120` de P6d. Le chargement de niveau partage
`bench/chargement-niveau` (C-S2) et la traversée `bench/cmp-traversee` (CMP-3, C-6, C-10).

---

## 9. Les dix recommandations

1. **Garder `f64` absolu sans origine mobile** (DEC-154) et ajouter une **clé de cellule
   entière hiérarchique** (64 bits pour un monde de la taille de la Terre, 128 bits pour la plage
   complète) ; rendu relatif à la caméra, matrices en double. P1 (type), P6.
2. **Streaming par sources multiples, prédiction par vitesse** (rayon `v × L + r`, `L` mesuré par
   disque), **budget en ms**, hystérésis, dégradation en HLOD plutôt que gel. P6.
3. **Séparer le contenu de cellule en autorité et présentation** ; seule l'autorité entre dans le
   monde simulé, par une origine « cellule déterministe » qui ne monte pas le plancher du retour
   en arrière. P1 (amendement), P6, P9 (DEC-169).
4. **Générer en deux étages, déterministe** : le lourd au cook (relief érodé, rivières, routes,
   villes), le léger sur GPU à l'exécution ; même graine, générateur à compteur, clé de contenu,
   identités stables des objets générés. P1 (générateur), P4, P6, P6c.
5. **Terrain : champ de hauteurs par tuile de cellule + maillage piloté par le GPU**, trous par
   masque, grottes en volumes voxel facultatifs (Transvoxel à relire), déformation locale. P6c.
6. **Eau : un champ de hauteur unique** lu par physique, son, navigation et rendu ; océan par FFT
   en cascades avec repli de Gerstner ; rivières par primitives ; **après la lecture du brevet
   US 8,232,999 par le conseil**. P6c, P5.
7. **Météo, vent et temps du monde déterministes** (graine + temps daté) ; un champ de vent en
   grille de cellules ; un joueur qui rejoint retrouve la même météo sans l'avoir reçue. P6, P3c.
8. **Sauvegarde par écarts de cellule**, avec version de génération et migration déclarée ; fichiers
   par région écrits en fond. P4, P6, P9.
9. **Pertinence réseau par clé de cellule ; zones de serveurs = ensembles de cellules** (P9b),
   sans concevoir de flux de « visibilité par région de vue » (brevet US 9,489,762). P9, P9b.
10. **Données réelles par un lecteur de 3D Tiles 1.1 écrit en Rust** (module `geo`), sources avec
    leur licence montrée, les tuiles à conditions strictes jamais cuites ; **l'IA générative
    reste un outil d'éditeur** (P8c), jamais un chemin livré. P11, P8c.

---

## 10. Questions pour le mainteneur (recommandation en premier)

1. **Contenu de cellule en deux classes (autorité / présentation).** Recommandé : **oui**,
   avec une origine « cellule déterministe » pour l'autorité. Autres options : (b) chaque
   cellule monte le plancher et on le dit ; (c) un monde ouvert n'a pas de retour en arrière
   au-delà de la cellule courante. Effet : (a) garde la prédiction réseau sur un monde ouvert ;
   (b) et (c) la cassent.
2. **Génération : cook d'abord, GPU pour le léger ?** Recommandé : **oui**, deux étages ;
   WFC en module facultatif. Autre : tout à l'exécution (bon pour des mondes infinis, pas
   reproductible sur serveur sans effort).
3. **Brevet de l'océan (US 8,232,999).** Recommandé : **faire lire** par le conseil avant le design de P6c ;
   le repli de Gerstner reste prévu. Autre : écrire l'océan et lire plus tard (risque de refaire).
4. **Lecteur de 3D Tiles : le nôtre en Rust (recommandé)** ou lier cesium-native (C++ ; refusé par
   la règle « tout en Rust »). Le lecteur a un coût de développement ; la norme est libre de
   redevance.
5. **Données de Google (Photorealistic 3D Tiles) : une source en ligne seulement, conditions
   visibles, jamais cuite (recommandé)**, ou ne pas la prendre en charge.
6. **Serveurs par zones : concevoir en P9b, pas avant (recommandé)** ; P9 reste « un serveur, des
   cellules ». Autre : concevoir tôt (dépense sans mesure).
7. **Option d'origine flottante pour appareils modestes** : écrire en option mesurée (recommandé,
   DEC-142), ou refuser (le monde de ces appareils se limite alors à ce que `f64` tient).
8. **IA générative pour le monde** : outil d'éditeur seulement, en P8c (recommandé).

---

## 11. Ce qui n'est pas vérifié

- Les diapositives de Horizon (placement procédural, GDC 2017 et streaming, GDC 2023), de
  Far Cry 5 (Advances 2018) et d'Asobo (terrain de Flight Simulator) n'ont pas pu être lues
  (plus de 10 Mo) ; leurs chiffres et leurs détails restent à vérifier.
- Les présentations GDC de Spider-Man (Ruskin, Santiago) : résumés seulement.
- Aucun temps d'océan complet, aucun temps de terrain par image, aucun temps de charge d'une
  traversée à 120 Hz n'a été trouvé dans une source primaire.
- Le texte exact des revendications des brevets US 8,232,999 et US 9,489,762 (seule la première
  revendication du premier a été résumée ; celles du second non lues) ; les statuts juridiques
  (Google les donne en hypothèse).
- Le sort de la demande US 2010/0113159 ; l'absence de brevet sur le WFC, Transvoxel et
  l'érosion : absence de résultat, pas preuve.
- Les conditions exactes de l'usage commercial du MNT Copernicus, d'USGS 3DEP, d'OpenStreetMap
  et d'Overture Maps.
- La licence du dépôt `terrain-diffusion` ; le contenu de l'article VMV 2024 sur les cartes de
  hauteurs à couches et de l'article CGF 2024 d'enrichissement (accès refusé) ; les chiffres
  des billets de blog (Cinevva, Hashnode) ; le format de sauvegarde de No Man's Sky.
- La limite mémoire d'un onglet WebAssembly, la mémoire des appareils mobiles par modèle.
- Aucune mesure sur Windows, Linux, console, téléphone ou navigateur : tout cela est conçu sans
  être mesuré (DEC-148).
- Toute valeur numérique de cette étude qui commence par « calcul » ou « inférence » est un
  raisonnement, pas une mesure de notre moteur.
