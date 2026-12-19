# Étude de recherche — Tissu et vêtements : l'état de l'art 2024-2026

| | |
|---|---|
| **Date** | 2026-12-19 |
| **Sujet** | solveur du tissu sur la carte graphique, contact sans interpénétration, collision contre le corps et contre soi, vêtements en couches, déformeur appris, niveaux de détail, vent, patrons et couture, moteurs concurrents, brevets, licences |
| **Entrées** | étude physique `P5/027/004` §2.12 (tissu, corps mous) ; contrat `P5/027/016` §3.17 (effets sur la carte graphique) ; étude des cheveux `371/002` (même contrat) |
| **Méthode** | recherche sur internet le 2026-12-19 (DEC-313) : environ 35 recherches et 25 lectures de pages. **source** = lu ; **inférence** = déduit par nous ; **non vérifié** = pas lu. |
| **Matériel des chiffres** | Tous les chiffres viennent d'articles ou de pages publiés, sur le matériel cité à chaque ligne. Aucun n'est une mesure de Trillion3D Desktop. Aucun ne vaut pour la machine de mesure du dépôt. |

## 1. Résumé

1. **Le solveur de tissu à retenir sur la carte est VBD** (Vertex Block Descent, « descente par bloc
   de sommet », Chen et coll., SIGGRAPH 2024), avec sa suite AVBD (2025) pour les contraintes dures.
   Il traite un sommet à la fois, par couleurs de graphe, sans multiplicateur de contrainte.
   Il tourne en CUDA sur RTX 4090 ; aucun code Metal ni Vulkan officiel n'est publié. **source**
2. **Les brevets changent le choix du solveur.** US 11,270,041 B2 (NVIDIA, actif jusqu'en 2040)
   revendique la boucle XPBD : force de contrainte incrémentale accumulée par contrainte, puis
   mise à jour de position. US 7,616,204 B2 (NVIDIA, actif, échéance affichée 2027-08-14) couvre la
   projection de contraintes de PBD. Le contrat `027` §3.17 ne les liste pas. VBD agit sur les
   forces des sommets : aucun brevet VBD n'a été trouvé (la recherche reste à confirmer, §10). **source**
3. **Le contact sans interpénétration** devient possible en temps réel : « Offset Geometric Contact »
   (OGC, SIGGRAPH 2025) mesure 6,3 ms en moyenne par pas pour 246 000 sommets (50 couches de tissu)
   sur RTX 4090. Aucun code ni licence n'est publié. **source**
4. **Le déformeur appris convient aux vêtements serrés, pas aux robes ni aux capes.** Il demande un
   entraînement par vêtement, et un brevet d'Electronic Arts (US 11,957,976, jusqu'en 2041) couvre
   « code de maillage plus code de texture prédits depuis la pose ». Rejeté comme défaut. **source**
5. **Les vêtements en couches** se règlent par un ordre de couches déclaré, des décalages
   d'épaisseur et des collisions entre couches voisines. La littérature temps réel est mince :
   la plupart des travaux sont hors ligne ou appris. **source** + **inférence**
6. **Un maillage de simulation plus grossier que le maillage rendu** est la pratique des jeux.
   L'opérateur de suréchantillonnage appris (Disney, 2011) est protégé par US 8,831,919 (actif
   jusqu'en 2032) : on lie le maillage rendu par poids barycentriques, sans apprentissage. **source**
7. **Aucun logiciel de patrons n'a de format ouvert sûr.** Marvelous Designer échange en USD,
   Alembic, FBX, OBJ et DXF-AAMA ; GarmentCode (MIT) fournit des patrons en code. Nous définissons
   notre format de panneaux et de coutures ; le drapé tourne à la cuisson avec notre solveur. **source**

## 2. Solveur sur la carte graphique

### 2.1 XPBD et les petits pas

- XPBD (« position-based dynamics étendu ») projette des contraintes sur les positions avec un
  multiplicateur par contrainte. « Small Steps in Physics Simulation » (Macklin et coll., SCA 2019)
  coupe le pas en n sous-pas d'une itération : n petits pas battent un grand pas à n itérations ;
  moins d'erreur de contrainte, moins d'amortissement, bon pour tout rapport de raideur. **source**
  ([page EG](https://diglib.eg.org/items/322424d5-a24f-490a-a6bb-542233852032/full), 2019)
- Parallélisme : on colorie le graphe des contraintes, une couleur par lancement. **source** (VBD §5)
- Chiffres publiés : un banc amateur tient 63 001 particules à 7,4 ms de pas moyen sur un portable
  RTX 4060 (anecdotique, voir `027/004` §2.12). **source**
- Houdini Vellum est un solveur XPBD ; sa documentation conseille 5 sous-pas pour la collision, et
  intercale les passes de collision entre les itérations de contraintes. **source**
  ([Vellum](https://www.sidefx.com/docs/houdini/vellum/vellumtips.html), page lue 2026-12-19)
- XPBD généralisé (GPBD, Chaudhary, Pokhariya, Narain, arXiv 2511.23131, 2025-11-28) : énergies non
  linéaires de tissu. Sur RTX 4080, grille 128×128 (16 641 sommets) : 70 ms (satin) à 208 ms par
  pas ; grille 64×64 : 17 à 18 ms. Trop lent pour le jeu ; pas convergent vers l'implicite exact ;
  code non publié. Rejeté. **source** ([arXiv](https://arxiv.org/html/2511.23131v1))
- **Brevet** : voir §10. Le coût du brevet US 11,270,041 pèse sur la boucle XPBD.

### 2.2 VBD, Vertex Block Descent (SIGGRAPH 2024)

Chen, Liu, Yang, Yuksel, TOG 43(4), 2024. Bloc par sommet, Gauss-Seidel, énergie d'Euler implicite.
**source** ([arXiv 2403.06321](https://arxiv.org/html/2403.06321v3) ; [Roblox](https://about.roblox.com/publications/vertex-block-descent))

| Fait | Valeur | Source |
|---|---|---|
| matériel | RTX 4090, Ryzen 5950X ; collision sur processeur (Embree), boucles en CUDA | arXiv v3 |
| couleurs | 8 couleurs pour 3 891 sommets, contre 76 pour 14 802 tétraèdres : colorier les sommets coûte bien moins de couleurs que colorier les éléments | arXiv v3 |
| boules molles | 230 000 sommets, 700 000 tétraèdres, 120 itérations : 15 ms par pas en moyenne | arXiv v3 |
| contre XPBD | même scène, mêmes réglages : 0,031 s par image pour VBD, 0,32 s pour XPBD | arXiv v3 |
| tissu | le seul exemple de tissu publié : 2 500 sommets, déchirure, 11,2 ms par pas sur **processeur**, 20 itérations | arXiv v3 |
| limites | contact par pénalité : l'interpénétration n'est jamais nulle ; convergence lente pour un rapport de raideur de 1 pour 10 000 à 100 itérations ; un sommet à hessien de rang déficient est sauté ; énergie de collision pour objets sans épaisseur « difficile » | arXiv v3 |

Lecture pour nous : le tissu est raide en étirement ; le rapport de raideur 1 pour 10 000 est
justement son cas. VBD seul converge mal sur un tissu quasi inextensible. **inférence** à mesurer.

Comparaison indépendante : une étude de 2024 (*Applied Sciences*, nov. 2024) mesure VBD contre PBD
sur le tissu dans Unity, **sur processeur** : VBD gagne quand le nombre de nœuds monte. Les résultats
sur carte graphique y sont laissés pour plus tard. **source** ([DOAJ](https://doaj.org/article/fdc2dec2f4624b29aac0ddb76632f03f))

### 2.3 AVBD, Augmented VBD (SIGGRAPH 2025)

Giles (Roblox), Diaz, Yuksel, TOG 44(4), DOI 10.1145/3731195. Ajoute un lagrangien augmenté pour
les contraintes dures (empilement, frottement, articulations). **source**
([page du projet](https://graphics.cs.utah.edu/research/projects/avbd/))
- Démonstration « Real-Time Live » SIGGRAPH 2025 : 3,5 ms par image (9,8 ms avec détection de
  collision) sur RTX 4090, scène non décrite ici. **source** ([résultat de recherche](https://graphics.cs.utah.edu/research/projects/avbd/))
- Code : dépôts de démonstration 2D et 3D ; licence **non vérifiée** (page muette).
- Une copie communautaire en WebGPU (`three-avbd`) existe ; licence non lue. **source**
- Newton (NVIDIA) livre VBD pour le tissu, AVBD pour les corps rigides. **source** ([doc Newton](https://newton-physics.github.io/newton/1.2.0/api/_generated/newton.solvers.SolverVBD.html))
- Pour nous : AVBD sert aux contraintes dures du tissu (épinglage, coutures, étirement quasi
  inextensible). **inférence**. Il ajoute des variables duales (des multiplicateurs) : le conseil
  relit le risque de brevet avant le lot (§10).

### 2.4 Autres solveurs publiés

| Méthode | Fait publié | Retenue ? |
|---|---|---|
| Mil2, dynamique projective, barrières sans distance (Lan et coll., TOG 2024) | RTX 3090 ; 340 000 sommets, 4,8 images par seconde à 1/200 s ; « un à deux ordres » plus vite que les solveurs GPU de l'époque ; 12× plus rapide que PD-IPC (scène « animal crossing »). Self-contact par barrière et CCD partielle ([arXiv 2403.19272](https://arxiv.org/html/2403.19272v4)) | non : pas temps réel à cette taille ; sous-espace à matrices denses, inverse sur processeur |
| JGS2, Jacobi/Gauss-Seidel presque d'ordre 2 (SIGGRAPH 2025) | cité par une recherche ; chiffres **non lus** ([NSF](https://par.nsf.gov/biblio/10651194-jgs2-near-second-order-converging-jacobi-gauss-seidel-gpu-elastodynamics)) | à relire |
| Style3D (dynamique projective, dans Newton) | tissu et rigides avec contact à deux sens ; code : Newton, Apache-2.0 | non : nécessite CUDA |
| Masse-ressort sur WebGPU (Sung et coll., arXiv 2507.11794, 2025-07-15) | RTX 4070 Ti ; 640 000 nœuds à 60 images par seconde en tissu pendu ; **collision contre un modèle 3D : 30 images par seconde à 4 000-10 000 nœuds** ; limite de 128 Mo par tampon ; la collision est le goulot ([arXiv](https://arxiv.org/html/2507.11794v1)) | non comme solveur ; **leçon** : la collision borne la résolution |
| Ordonnancement hétérogène sur puce Apple (He et coll., SIGGRAPH 2025) | XPBD, VBD sur cœurs processeur et GPU ensemble ; 40 à 60 % de gain sur XPBD contre GPU seul ; code Metal/C++ publié, licence non lue ([page](https://wanghmin.github.io/publication/he-2025-ats)) | **à mesurer** (seule piste Metal) |

### 2.5 Ce que le matériel impose

- Newton (NVIDIA, 1.0 le 2026-03-16) demande une carte NVIDIA Turing ou plus récente ; sur macOS, **processeur seulement**. **source**
  ([dépôt](https://github.com/newton-physics/newton) ; [blog](https://developer.nvidia.com/blog/newton-adds-contact-rich-manipulation-and-locomotion-capabilities-for-industrial-robotics/))
  Aucun code de référence ne tourne donc sur la machine de mesure ; nous écrivons le solveur
  (Rust et shaders), au même niveau sur tous les matériels (DEC-142).
- Une couleur = un lancement : 8 à 9 couleurs, plusieurs itérations, plusieurs sous-pas donnent des
  centaines de lancements par vêtement et par image. Pour un petit vêtement, **un seul groupe de
  travail par vêtement avec barrières internes** peut éviter ce coût. **inférence**, à mesurer.

## 3. Contact sans interpénétration

### 3.1 IPC, C-IPC, GIPC

- IPC (Li et coll., 2020) résout chaque pas avec une barrière lissée : zéro interpénétration. C-IPC
  (SIGGRAPH 2021) l'étend aux coques et aux tiges. **source** ([arXiv 2012.04457](https://arxiv.org/abs/2012.04457))
- GIPC (Huang, Chitalu, Lin, Komura, TOG 2024) : vecteurs propres de la barrière qui donnent 3×
  sur la formulation standard, version tout-GPU. **source** ([page](https://hku-cg.github.io/publication/gipc-2024))
  StiffGIPC (arXiv 2411.06224, révisé mai 2025) : jusqu'à 10× plus vite que GIPC, pour matériaux
  raides ; GIPC se dégrade avec la raideur. **source** ([arXiv](https://arxiv.org/html/2411.06224v4))
  Matériel et taille de scène non lus. Code : bibliothèque `libuipc` ; licence non lue.
- Verdict : solveur global avec système linéaire ; trop lourd pour un vêtement par personnage à
  chaque image. À garder pour la **cuisson** du drapé (§9). **inférence**

### 3.2 OGC, Offset Geometric Contact (SIGGRAPH 2025)

Chen, Hsu, Liu, Macklin (NVIDIA), Yang, Yuksel, TOG 44(4), août 2025.
**source** ([page du projet](https://graphics.cs.utah.edu/research/projects/ogc/))

| Fait | Valeur |
|---|---|
| idée | chaque face est décalée le long de sa normale pour former une forme volumique ; bornes de déplacement par sommet ; **pas de détection continue (CCD)** |
| scène | 50 couches de tissu, 246 000 sommets, 475 000 triangles, jetées sur un cylindre |
| coût par pas | moyenne 6,3 ms, maximum 11,5 ms sur RTX 4090 ; 0,21 s et 0,55 s sur processeur |
| tissu tordu | 40 000 sommets, 79 200 faces, rayon de contact 5 mm : IPC montre des défauts, OGC non |
| revendication | « plus de deux ordres de grandeur » plus rapide que les méthodes antérieures (aucun chiffre de référence sur la page) |
| code, licence, brevet | **non vérifiés** : la page n'en parle pas ; un dépôt tiers (`mmtmn/OGC`) existe sans licence lue |

Un relevé de la littérature (arXiv 2610.09822, vu dans la recherche) décrit OGC comme bien adapté
aux solveurs locaux comme VBD. **source** (résumé de recherche, **non lu en entier**)
Pour nous : le couple VBD plus OGC est la voie la plus prometteuse pour un tissu sans
interpénétration à coût borné. **inférence**. Sans code publié, on écrit l'algorithme depuis le
papier ; le conseil lit les revendications d'un éventuel brevet avant le lot.

### 3.3 Collision contre soi

| Méthode | Fait | Source |
|---|---|---|
| contacts prédictifs (Frostbite, Lewin, GDC 2018) | on prédit les paires point-triangle et arête-arête qui vont se rapprocher et on ne garde que des indices, sans flottants | [EA](https://www.ea.com/news/cloth-self-collision-with-predictive-contacts) (titre) ; diapositives lues en partie |
| particules et grille de hachage (XPBD simple) | facile à écrire ; le projet Velvet (CUDA) l'emploie | [dépôt](https://github.com/vitalight/Velvet/blob/master/README.md) |
| hachage spatial et cônes de normales (PSCC, I3D 2018) | 6 à 8 fois plus vite que la détection GPU antérieure | page du projet PSCC sur min-tang.github.io (titre : « PSCC: Parallel Self-Collision Culling with Spatial Hashing on GPUs ») |
| répulsion sûre (Wu et coll. 2020) | une chemise à 38-72 images par seconde avec un grand pas | [PDF](https://wanghmin.github.io/publication/wu-2020-sfr/Wu-2020-SFR.pdf) |
| Unity | auto-collision **par sommet**, pas par triangle ; coûteuse ; distance inférieure à l'écart minimal des particules sinon tremblement | [doc Unity](https://docs.unity.com/en-us/engine/current/manual/physics-section/physics-overview/class-cloth) |

Lecture : l'auto-collision est le premier poste de coût. Elle reste **éteinte par défaut** pour les
tissus lisses (chemise, cape sans plis serrés) et s'allume par vêtement. **inférence**

## 4. Collision contre le corps

- Liste de collisionneurs d'effets du contrat `027` §3.17 : sphères, capsules, boîtes, enveloppes
  convexes ; les champs de hauteur du terrain. C'est l'entrée par défaut. **source** (`016`)
- Unity prend des capsules et des paires de sphères (capsule conique), pas de géométrie de monde
  arbitraire ; la simulation est à sens unique. **source** ([doc](https://docs.unity.com/en-us/engine/current/manual/physics-section/physics-overview/class-cloth))
- Champ de distance signé appris par articulation (Akar, Han, Chen, Lan, Gallagher, Fedkiw, Teran,
  arXiv 2411.06719, 2024) : un petit réseau par articulation (3 couches cachées de 8 canaux), mis en
  commun par minimum. Vêtements de 4 169 à 6 056 particules ; 10 à 22,5 % du temps de simulation ;
  4 à 10 heures d'entraînement sur RTX A6000 ; seulement du bas du corps. **source**
  ([arXiv](https://arxiv.org/html/2411.06719v1)) Rejeté par défaut : entraînement par personnage.
- Un volume de distance cuit par personnage est la voie classique, mais coûteuse en mémoire ; le
  papier de Jin et coll. note que les grilles 3D sont lourdes pour le temps réel. **source**
  ([arXiv 2404.16896](https://arxiv.org/html/2404.16896v1))
- **Brevet** US 12,387,432 B2 (Electronic Arts, priorité 2023-03-31) : un collisionneur qui enveloppe
  tout le corps, sa surface découpée en cellules, où l'on projette sommets du tissu et polygones du
  corps pour ne tester que ceux d'une même cellule. **source**
  Notre voie : des capsules **sans enveloppe unique**, sans cellules de surface, sans projection des
  polygones du corps ; le test est analytique, sommet contre capsule. **inférence** ; le conseil relit.
- Recommandation : capsules analytiques (défaut) ; champ de distance cuit par personnage en option
  pour les corps non convexes ; épaisseur de peau réglable. **inférence**

## 5. Vêtements en couches

| Source | Ce qu'elle apporte | Limite |
|---|---|---|
| ContourCraft (Grigorev, Becherini, Black, Hilliges, Thomaszewski, SIGGRAPH 2024) | réseau de graphe ; terme de contour d'intersection qui défait les intersections déjà présentes ; reprise après collisions manquées ou tenues mal ordonnées | appris ; coût par image non lu ; licence du code **non vérifiée** |
| Bolt (Leaf, Minor, Daviet, Chentanez, Klar, Quigley ; NVIDIA, arXiv 2504.17614, 2025-04-24) | habille des personnages à grande échelle : transfert, drapé, mise au squelette, automatique | hors ligne ; un résumé de recherche dit qu'il construit un champ de distance du corps et des couches basses (non lu en entier) |
| essayage multicouche (Dily et coll.) | résout les croisements après une simulation légère par un passage écran | essayage interactif, pas un jeu |
| Style3D (blog éditeur) | sous-pas qui font propager la réponse du bas vers le haut ; une seule distance de collision ne suffit pas | blog, pas une évaluation |
| Arm (blog) | on suppose le haut **par-dessus** le bas ; passe de correction ensuite | réseau, 75-80 ms sur téléphone |

([ContourCraft](https://arxiv.org/html/2405.09522) ; [Bolt](https://arxiv.org/abs/2504.17614) ; [Style3D](https://www.style3d.com/blog/?p=16666) ; [Arm](https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/clothing-simulation-to-mobile))

Ce que la littérature ne donne pas : **un procédé temps réel publié pour ordonner et séparer
plusieurs vêtements sur une même personne**. Le seul que les sources décrivent est « on suppose
quel vêtement est dessus ». **source** (absence relevée par la recherche)

Proposition pour la spec (**inférence**) :
1. un **rang de couche** déclaré dans l'asset (peau 0, sous-vêtement 1, chemise 2, manteau 3…) ;
2. chaque vêtement a une épaisseur ; sa collision contre le corps utilise le décalage cumulé des
   couches en dessous ;
3. les paires de collision ne se forment qu'entre couches voisines et en **sens unique** (la couche
   haute ne pousse pas la couche basse), ce qui coupe le coût et la bagarre entre solveurs ;
4. un passage de dégagement à la mise en place (équivalent du contour de ContourCraft, sans réseau).

## 6. Déformeur appris

### 6.1 Ce qui est publié

| Travail | Fait | Limite |
|---|---|---|
| **Swish** (EA SEED, Lewin, Power, Cobb ; SIGGRAPH 2021 ; Madden NFL 21) | régresseur sans état, pose vers forme du tissu ; analyse en composantes principales : environ 32 poids de maillage ; base de cartes de normales de 360×360 quantifiée en blocs 4×4 : **3 Mo par asset de tissu** ; modèle par couple vêtement-corps ; « plusieurs ordres de grandeur » moins cher que la simulation source | pas de dynamique ; vêtements serrés ; saut visible quand la carte change (filtre temporel) ; les temps publiés **se contredisent** selon la source (20 µs ou 140 µs par joueur) : non retenus |
| Déformeur appris d'Unreal (documentation d'Epic) | basse fréquence par réseau, haute fréquence par recherche du plus proche voisin ; environ 5 000 poses pour un humanoïde, 50 à 100 poses clés ; sources externes permises | « quasi statique » ; **« pas les robes ni les capes »** ; aucun chiffre de coût publié |
| UNIC (Zhao et coll., arXiv 2603.25580, 2026-03-26) | champ de déformation par vêtement ; RTX 3090 : 181,8 images par seconde (chemise, 3 000 sommets), 63,7 (robe, 30 000), 42,6 (jupe en tulle, 59 000), 41,0 (hanfu, 62 000) ; entraînement de 2 h à 20 h sur 4 RTX 3090 | un modèle par vêtement ; il reste des intersections ; le gain annoncé (1,5 à 4×) tombe à 1,1-1,2× sur deux vêtements |
| HyperBones (Meta et IIIT Hyderabad, arXiv 2605.20460, v4 2026-09-04) | 128 os virtuels ; RTX A6000 : 1,05 à 1,31 ms par image ; RTX 3060 : 5,5 ms au plus ; vêtements de 2 600 à 8 067 sommets ; entraînement sur poses AMASS, sans données simulées ; 30× plus vite que HOOD | pas d'auto-collision ; **pas de couches** (« travail futur ») ; secousses sur mouvements hors distribution ; préimpression |
| Jin et coll. (Stanford, Epic, Sony ; arXiv 2404.16896, 2024-04-25) | chaîne de cordes virtuelles plus réseau de 2 couches de 500 neurones ; cape de 12 690 sommets, jupe de 18 546 ; 5 000 images simulées par vêtement | aucun temps par image publié |
| Arm (blog, date non lue) | réseau de graphe d'attention, mobile : 169-267 ms sur processeur, 75-160 ms sur GPU mobile pour une chemise de 4 424 sommets | loin du temps réel ; HOOD ne tourne pas sur le GPU mobile |
| HOOD (CVPR 2023) | réseau de graphe hiérarchique non supervisé ; code « pour la recherche » | licence probablement non commerciale : **non vérifié** |

([Swish](https://www.ea.com/seed/news/swish-neural-network-cloth-sim-in-madden-nfl-21) ; [Unreal ML](https://dev.epicgames.com/documentation/unreal-engine/machine-learning-cloth-simulation-overview) ; [UNIC](https://arxiv.org/html/2603.25580v1) ; [HyperBones](https://arxiv.org/html/2605.20460) ; [Jin](https://arxiv.org/html/2404.16896v1))

### 6.2 Pourquoi pas par défaut

- Un modèle appris par vêtement contredit la cuisson reproductible que le dépôt demande ; l'artiste
  doit relancer un entraînement de 2 à 20 heures à chaque changement de coupe ou de personnage. **inférence**
- Le brevet US 11,957,976 (Electronic Arts, priorité 2020-12-04, jusqu'en 2041-11-17) : prédire,
  depuis la configuration du corps, un **code de maillage et un code de texture**, puis rendre. C'est
  la forme de Swish. **source** ([Google Patents](https://patents.google.com/patent/US11957976))
- Les vêtements amples (robes, capes), cas où la simulation est la plus utile, sont ceux que le
  déformeur appris sert mal. **source** (documentation d'Epic ; Swish)

### 6.3 Où il garde une place

Des **foules** : des milliers de personnages où la simulation de chaque vêtement ne tient pas.
Le chemin possible sans entraînement par vêtement est l'os virtuel à chaîne de cordes (Jin et coll.)
ou la peau seule au loin (§7). Le déformeur appris reste à **mesurer**, hors du cœur, comme module à
part (DEC-101). **inférence**

## 7. Niveaux de détail et coût au repos

- **Maillage de simulation plus grossier que le maillage rendu** : pratique des jeux. Un brevet
  décrit « proxy » pour la physique et maillage visuel dérivé. **source** ([US 12,530,858](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12530858), titre : *Auto proxy mesh generation pipeline for planar-shape cloth* ; texte du brevet **non lu**)
- Suréchantillonnage appris : Kavan, Gerszewski, Bargteil, Sloan (SIGGRAPH 2011), « le budget de
  temps typique est environ 1 ms » ; opérateur linéaire appris sur paires grossier-fin. Brevet
  **US 8,831,919 B2** (Disney, cessionnaire actuel Adeia, actif, échéance affichée 2032-02-23), dont
  la revendication 1 apprend un opérateur de suréchantillonnage linéaire depuis une simulation
  grossière et une fine. **source** ([Google Patents](https://patents.google.com/patent/US8831919))
  Notre voie : liaison **barycentrique et par poids de peau** entre sommets rendus et triangles de
  simulation, sans opérateur appris ; détail par normales de plis cuites. **inférence**
- Passage simulation vers peau : Unreal expose un poids de mélange entre peau et simulé (0 = peau,
  1 = simulé). Des fils de forum signalent des sauts aux changements de niveau et un coût de départ
  quand le niveau 0 démarre. **source** ([API Python](https://dev.epicgames.com/documentation/en-us/unreal-engine/python-api/class/ChaosClothComponent), [forum](https://forums.unrealengine.com/t/smooth-cloth-physics-simulation-transitions/2701374))
  Jolt a des contraintes de « peau » : un sommet simulé ne s'éloigne pas de plus d'une distance de
  son sommet skinné ; un sphère de fond approche le volume. **source** ([Jolt](https://jrouwe.github.io/JoltPhysics/class_soft_body_shared_settings_1_1_skinned.html))
- Mise en sommeil : Unity a un seuil de sommeil du tissu. Aucune source lue ne donne un coût nul
  mesuré au repos. **source** (propriété) + **inférence** (coût nul).
- Proposition (**inférence**) : trois états par vêtement, **simulé**, **mélangé** (poids lissé dans
  le temps), **peau seule** ; sortie du simulé hors champ ou au-delà d'une distance ; sommeil sous
  un seuil de vitesse, avec **réveil** par vent, collision ou animation brusque ; budget dur de
  vêtements simulés par image, fixé par le répartiteur de DEC-173.

## 8. Vent

- Modèle par triangle : traînée et portance. Disney (film *La Reine des neiges*) utilise
  F = ½ρA((C_D − C_L)(v·n)v + C_L|v|²n) avec coefficients de traînée et de portance réglables.
  **source** ([Disney, « cloth hair wind »](https://media.disneyanimation.com/uploads/production/publication_asset/115/asset/cloth_hair_wind.pdf))
- Variante de jeu : vitesse du triangle = moyenne des trois particules moins la vitesse de l'air,
  aire exposée, force répartie à parts égales sur les trois sommets. **source**
  ([cours UCSD](https://cseweb.ucsd.edu/classes/sp16/cse169-a/slides/CSE169_11.pdf))
- Wejchert et Haumann (1991) : traînée et traction par triangle, sans portance. **source**
- Pour nous : modèle de Disney par triangle dans le noyau de simulation ; le vent vient du champ
  météo de DEC-334 ; coefficients par matière ; rafales par bruit à nous. Coût : une lecture du
  champ et quelques opérations par triangle. **inférence**, à mesurer.

## 9. Patrons, couture, drapé

- **Marvelous Designer** échange en USD (vêtement, avatar, accessoires), Alembic, FBX, OBJ (avatars),
  et DXF-AAMA pour les patrons ; l'éditeur se dit fait pour la création 3D, pas pour la production
  de vêtements réels ; les échanges de patrons entre logiciels sont décrits comme difficiles.
  **source** ([formats compatibles](https://support.marvelousdesigner.com/hc/en-us/articles/47358199862553-Compatible-File-Format) ;
  [USD](https://support.marvelousdesigner.com/hc/en-us/articles/47358305803673) ;
  [production réelle](https://support.marvelousdesigner.com/hc/en-us/articles/47358309052313--Can-I-use-Marvelous-Designer-for-physical-garment-production))
  Licence et brevets de l'outil : **non vérifiés**. Aucune dépendance proposée.
- **GarmentCode** (Korosteleva et Sorkine-Hornung, TOG 2023, DOI 10.1145/3618351) : patrons en code
  Python, licence **MIT** ; jeu de données de 115 000 vêtements (2024) ; le drapé du jeu de données
  est fait avec Warp, un simulateur XPBD ouvert sur carte graphique. **source**
  ([dépôt](https://github.com/maria-korosteleva/GarmentCode) ; [arXiv](https://arxiv.org/html/2306.03642v2))
  On lit le format, on ne lie pas l'outil (Python).
- **Bolt** (§5) montre le chemin « transfert, drapé, mise au squelette » automatique. **source**
- Proposition (**inférence**) : format de panneaux 2D à nous (contours, coutures, tissu par
  panneau) ; **drapé à la cuisson** par notre solveur sur le corps en pose de repos, avec un
  contact sans interpénétration (§3), qui produit la forme de repos et les longueurs de repos ;
  import de maillages Alembic/USD/FBX/OBJ pour les artistes sous Marvelous Designer.
  Le format DXF-AAMA reste à étudier : **non vérifié**.

## 10. Ce que font les moteurs

| Moteur | Ce qu'il fait bien | Ce qui manque | Source |
|---|---|---|---|
| **Unity** (Cloth) | simple, tissu sur maillage skinné, sommeil, fréquence du solveur, particules virtuelles | capsules et sphères seulement ; sens unique ; auto-collision par sommet ; coût élevé avec auto-collision ; carte graphique non documentée | [doc](https://docs.unity.com/en-us/engine/current/manual/physics-section/physics-overview/class-cloth) |
| **Godot** | nœud `SoftBody3D` utilisable pour une cape ; Jolt par défaut depuis 4.6 | précision de simulation à garder au-dessus de 5 sinon effondrement ; l'interpolation physique n'agit pas sur les corps mous | [doc](https://docs.godotengine.org/en/4.5/tutorials/physics/soft_body.html) |
| **Jolt** | corps mous : contraintes d'arête, de flexion, de peau avec distance maximale | pas de collision mou-mou, ne tourne pas sur carte graphique (voir `027/004`) | [doc](https://jrouwe.github.io/JoltPhysics/class_soft_body_shared_settings_1_1_skinned.html) |
| **NVIDIA PhysX 5** | tissu par particules sur CUDA, puis tissu FEM sur carte (surfaces déformables) | tissu par particules **déprécié** ; carte CUDA obligatoire | [PhysX 5.4](https://nvidia-omniverse.github.io/PhysX/physx/5.4.0/docs/ParticleSystem.html), [5.5](https://nvidia-omniverse.github.io/PhysX/physx/5.5.0/docs/DeformableBodyOverview.html) |
| **NvCloth** (NVIDIA) | solveur de tissu temps réel, bas niveau | licence **propriétaire** d'NVIDIA | [doc](https://docs.nvidia.com/gameworks/content/gameworkslibrary/physx/nvCloth/index.html) |
| **Newton / Warp** (NVIDIA) | VBD, XPBD, Style3D pour le tissu ; Apache-2.0 | NVIDIA Turing ou plus ; macOS en processeur | [dépôt](https://github.com/newton-physics/newton) |
| **AMD FEMFX** | éléments finis, MIT | processeur ; c'est de la déformation de volume, pas du tissu | [GPUOpen](https://gpuopen.com/femfx/) |
| **Houdini Vellum** | XPBD, épinglage, auto-collision, outil de contenu (cuisson) | pas un moteur de jeu | [SideFX](https://www.sidefx.com/docs/houdini/vellum/vellumtips.html) |
| **Frostbite** (EA) | « Warp », simulateur de tissu en calcul sur carte, livré avec EA Sports FC 24 ; maillages plus denses, collisions avec le corps (GDC 2024) ; Swish pour les maillots de Madden | solveur **non précisé** dans ce que j'ai lu | [GDC 2024](https://schedule.gdconf.com/session/warp-high-fidelity-cloth-simulation-in-ea-sport-fc-24/898847) (page inaccessible à la lecture, résumé de recherche) |
| **Unreal** | tissu intégré, déformeur appris pour vêtements serrés | pas de robes ni de capes pour le déformeur ; aucun chiffre publié | [doc](https://dev.epicgames.com/documentation/unreal-engine/machine-learning-cloth-simulation-overview) |

Ce que Trillion3D en tient : rien, ni nom ni valeur (DEC-071). Unreal ne sert que de point de
comparaison. Ziva et le GDC 2025 n'ont pas été trouvés ; voir §12.

Technique à la mode, pourquoi elle ne convient pas : **IPC et ses versions sur carte** (§3.1) sont
exacts mais trop lourds par image ; **les réseaux de graphe** (HOOD, §6) ne tournent pas encore
sur les GPU mobiles et n'ont pas de licence commerciale connue.

## 11. Brevets et licences

### 11.1 Brevets lus

| Brevet | Revendication 1, en résumé | État | Notre voie |
|---|---|---|---|
| **US 11,270,041 B2** (NVIDIA ; Macklin, Müller, Chentanez ; priorité 2017-09-25) | pour un objet déformable en particules : position estimée, **force de contrainte incrémentale** calculée depuis la force totale de la contrainte, ajoutée au total, position mise à jour, rendu | actif ; échéance affichée 2040-04-06 | c'est la boucle XPBD à multiplicateur accumulé. **Pas de XPBD à multiplicateur par contrainte** sans lecture du conseil. VBD n'accumule aucun multiplicateur |
| **US 7,616,204 B2** (NVIDIA, ex-AGEIA ; priorité 2005-10-19) | simuler un objet à sommets : position estimée, mise à jour **par plusieurs contraintes**, nouvelle position et vitesse | actif ; échéance affichée **2027-08-14** | PBD générique : écarté ; l'échéance précède probablement notre livraison (**inférence**) |
| **US 11,957,976 B2** (Electronic Arts ; priorité 2020-12-04) | prédire l'aspect d'un objet déformable depuis la configuration du corps ; réseau qui sort un **code de maillage** et un **code de texture** | actif ; 2041-11-17 | pas de déformeur qui sort ces deux codes |
| **US 12,387,432 B2** (Electronic Arts ; priorité 2023-03-31) | collisionneur enveloppant le corps, cellules de surface, projection du tissu et des polygones du corps sur ces cellules | actif ; 2044-04-23 | capsules analytiques sans enveloppe unique (§4) |
| **US 8,831,919 B2** (Disney, maintenant Adeia ; priorité 2011-08-19) | opérateur de suréchantillonnage **linéaire appris** de simulation grossière et fine | actif ; 2032-02-23 | liaison barycentrique, sans apprentissage |
| **US 10,614,541, US 10,776,532, US 11,256,835** (voir `016` §3.17) | pipeline rigide partagé ; masses coupées par contact | déjà écartés | inchangé |

Ces résumés viennent de la revendication 1 lue par l'outil de lecture, **pas** des autres
revendications ni de l'historique de procédure. **L'avis juridique est celui du conseil** (DEC-332).
Les pages Google Patents disent elles-mêmes que l'état est une supposition.

### 11.2 Brevets non trouvés

Aucun brevet n'a été trouvé pour VBD, AVBD, OGC ou IPC. La recherche était sur le web, pas dans
une base de brevets avec filtres. **non vérifié** : le conseil refait cette recherche avant le lot.

### 11.3 Licences

| Élément | Licence lue | Recommandable (`deny.toml`) ? |
|---|---|---|
| Newton | Apache-2.0 (code), CC-BY-4.0 (doc) | oui, mais CUDA seulement : on ne lie pas |
| GarmentCode | MIT | oui ; on lit le format, outil en Python |
| AMD FEMFX | MIT (page GPUOpen) | oui ; hors sujet (volume, processeur) |
| NvCloth | licence propriétaire d'NVIDIA | **non** |
| HOOD, ContourCraft | « pour la recherche » (HOOD) ; ContourCraft non lue | **non** tant qu'elle n'est pas lue |
| VBD, AVBD, OGC, GIPC, Mil2, libAtsSim | licence du code **non lue** | **non** : aucune dépendance proposée |
| Warp (NVIDIA) | non lue ici | **non vérifié** |
| Jolt | `027/004` §2.12 ; licence non relue ici | voir `027` |

Les articles se lisent, rien ne se lie. Le solveur est du code à nous.

## 12. Recommandations pour la spec

| # | Recommandation | Statut | Banc |
|---|---|---|---|
| R1 | **Solveur par défaut : VBD** sur la carte, coloration de sommets, sous-pas ; aucun multiplicateur de contrainte (écart du brevet 11,270,041) | **retenu** | `bench/tissu-solveur` |
| R2 | **Contraintes dures** (épinglage, couture, étirement raide) : AVBD ; repli : pénalité raide plus sous-pas ; le conseil relit le brevet | **à mesurer** | `bench/tissu-solveur` (rapport de raideur 1 pour 10 000) |
| R3 | **Contact sans interpénétration** : OGC écrit depuis le papier ; repli : pénalité avec épaisseur et sous-pas | **à mesurer** | `bench/tissu-contact` |
| R4 | **Collision contre le corps** : capsules et sphères de la liste de `027` §3.17, test analytique ; volume de distance cuit en option | **retenu** | `bench/tissu-corps` |
| R5 | **Auto-collision** par paires prédites (indices), éteinte par défaut | **retenu**, à mesurer le coût | `bench/tissu-autocollision` |
| R6 | **Couches** : rang déclaré, épaisseur cumulée, paires voisines en sens unique, passage de dégagement | **retenu** (inférence) | `bench/tissu-couches` |
| R7 | **Trois états** simulé / mélangé / peau ; sommeil ; budget dur ; maillage de simulation plus grossier lié par barycentres | **retenu** | `bench/tissu-niveaux` |
| R8 | **Vent** par triangle (modèle Disney) depuis le champ météo | **retenu** | `bench/tissu-vent` |
| R9 | **Patrons** : format de panneaux à nous ; drapé à la cuisson par notre solveur ; import de maillages | **retenu** | `bench/tissu-cuisson` |
| R10 | **Un seul groupe de travail par petit vêtement** pour éviter les lancements par couleur | **à mesurer** | `bench/tissu-solveur` (chemin forcé) |
| R11 | **Ordonnancement hétérogène** processeur et carte sur puce Apple (He et coll. 2025) | **à mesurer** | `bench/tissu-hetero` |
| R12 | **Déformeur appris** (Swish, UNIC, HyperBones) pour foules | **rejeté comme défaut** ; module à part, à mesurer plus tard | `bench/tissu-appris` |
| R13 | XPBD à multiplicateur accumulé ; PBD générique ; IPC et GIPC à l'exécution ; GPBD ; opérateur de suréchantillonnage appris ; champ de distance appris par articulation | **rejetés** (brevet, coût ou entraînement) | — |
| R14 | Ajouter US 11,270,041 et US 7,616,204 à la liste des brevets écartés de `027` §3.17 ; ajouter 11,957,976, 12,387,432 et 8,831,919 à celle des vêtements | **à faire par la spec** | — |

## 13. Ce que les designs doivent prévoir

1. Un solveur **par vêtement**, choisi par le répartiteur de DEC-173, avec **deux versions** (carte
   graphique, processeur à budget réduit) et un état visible dans `physics.status` (contrat `027` §3.17).
2. Le tissu **n'écrit jamais** la physique de jeu ; il lit la liste des collisionneurs d'effets.
3. **Aucune valeur en dur** : nombre de sous-pas, itérations, épaisseur, raideurs, rayon de contact,
   seuil de sommeil, distance de passage à la peau, budget de vêtements : des réglages déclarés (DEC-101).
4. Un **module** « tissu » au choix du projet ; éteint, il ne coûte rien ; non choisi, il est absent.
5. Une **liaison** entre maillage rendu et maillage de simulation, cuite et versionnée.
6. Un chemin de **cuisson** (drapé, rang de couche, épaisseur, longueurs de repos) reproductible.
7. Des **commandes pilotables** (terminal, MCP, UTCP) : activer, geler, mettre en peau, régler le
   vent, relancer le drapé ; chaque réglage visible dans l'éditeur.
8. Un **repli processeur** visible ; une carte sans atomiques 64 bits ni lancement indirect ne
   perd aucune fonction (DEC-142).

## 14. Bancs de préparation proposés

Tous sont à écrire par `mesures`. Aucun n'est lancé par cette étude. Chaque chiffre publié ci-dessus est un
objectif à comparer, sur du matériel que nous n'avons pas.

| Banc | Mesure | Objectif de comparaison publié |
|---|---|---|
| `bench/tissu-solveur` | ms par pas, vitesse de convergence à raideur 1 pour 10 000, nombre de couleurs, coût par lancement sur Metal | VBD : 15 ms (230 000 sommets, 120 itérations, RTX 4090) ; XPBD 63 001 particules à 7,4 ms (anecdote) |
| `bench/tissu-contact` | pénétration maximale, ms par pas à 50 couches | OGC : 6,3 ms moyenne pour 246 000 sommets (RTX 4090) |
| `bench/tissu-corps` | coût capsules contre volume de distance cuit | Akar : 10 à 22,5 % du temps de simulation (appris) |
| `bench/tissu-autocollision` | ms avec auto-collision allumée et éteinte | — |
| `bench/tissu-couches` | nombre d'intersections entre couches, sur 3 vêtements superposés, après 10 s de danse | — |
| `bench/tissu-niveaux` | saut visible au changement d'état ; coût nul au repos ; ms pour 1 000 vêtements de foule | Kavan 2011 : ~1 ms de budget (visé) |
| `bench/tissu-vent` | ms ajoutées par le vent ; réponse à une rafale | — |
| `bench/tissu-cuisson` | durée du drapé, reproductibilité (même résultat bit à bit) | — |
| `bench/tissu-hetero` | gain du partage processeur et GPU sur puce Apple | He 2025 : 40 à 60 % sur XPBD |
| `bench/tissu-appris` | coût et qualité d'un déformeur appris contre simulation | HyperBones : 1,05-1,31 ms (A6000) |

## 15. Ce que je n'ai pas pu vérifier

- **Code et licence** de VBD, AVBD (dépôts 2D et 3D), OGC, GIPC, Mil2, libAtsSim, HOOD, ContourCraft,
  Warp : non lus. Aucune dépendance n'est proposée.
- **Brevets sur VBD, AVBD, OGC, IPC** : aucun trouvé, mais la recherche n'a pas utilisé une base de
  brevets avec filtres. Les revendications autres que la première ne sont pas lues.
- **Brevet « Auto proxy mesh »** (US 12,530,858) : seul le titre est connu ; le PDF est une image.
- **GDC 2023-2026** : la page « Warp, EA Sports FC 24 » (GDC 2024) et la session de SoftMax
  (physique squelettique neuronale) sont inaccessibles ; **aucun chiffre** n'en est repris.
  Aucune session de 2025 trouvée. Les diapositives de Swish donnent des temps qui se contredisent ;
  ceux de Frostbite 2018 (contacts prédictifs) ont été lus en partie, sans chiffre.
- **Ziva**, **Marvelous Designer** (licence, brevets), **DXF-AAMA** : non étudiés en détail.
- **Metal et Vulkan** : aucun chiffre publié de VBD ou OGC hors CUDA. Le coût par lancement par
  couleur sur Metal est **inconnu** ; c'est l'objet de `bench/tissu-solveur`.
- **Mobiles** : seul le blog d'Arm donne un chiffre (réseau, pas simulation).
- **JGS2** (SIGGRAPH 2025) : seul le résumé est lu.
- **Relevé arXiv 2610.09822** (phrase sur OGC et VBD) : vu dans la recherche, pas lu en entier.
- **Jolt** : licence non relue ici.
- Le budget de recherche (environ 90 demandé, DEC-164) n'a pas été entièrement utilisé : environ
  35 recherches et 25 lectures de pages.
