# Étude R&D : animation (évaluation, mélange, motion matching, cinématique inverse, visages, déformation, foules) — partie 5/6
Index : [etude-animation.md](002-etudes-etude-animation.md)

## 15. Brevets, licences, techniques qui battent Unreal, bancs et questions (2026-12-18)

> Suite de la partie 4 (section 14). Même règle : **[source]**, **[inférence]**, **[non vérifié]**.
> DEC-332 : on n'emploie jamais une technique brevetée ; on s'en inspire pour faire mieux par une
> autre voie. Ce n'est pas un avis juridique : le conseil de DEC-172 lit les revendications
> complètes avant tout design.

### 15.1 Brevets : revendication 1 lue sur chaque brevet cité

Les dates d'expiration viennent de l'estimation de Google Patents (« pas une analyse juridique »).
Seule la revendication 1 de chaque brevet est lue ; les autres revendications indépendantes ne le
sont pas **[non vérifié]**.

| Brevet | Titulaire, dates | Revendication 1, résumée | Autre voie pour nous |
|---|---|---|---|
| **US 12,403,400 B2** | Electronic Arts ; déposé 2022-03-31, accordé 2025-09-02 ; expire vers 2042-10-25 | Recherche de mouvement sur une **variété de phases** : plusieurs « canaux de phase locaux », chacun pour un segment du corps ; recherche dans une base de poses locales **par canal**, **score** sur des traits de référence, choix d'une pose locale par canal, pose finale, rendu | Motion matching **sans phases** : traits de pose et de trajectoire (publiés en 2016 et 2020) |
| **US 11,562,523 B1** | Electronic Arts ; accordé 2023-01-24, déposé 2021-08-02 | Même famille avec des **phases d'os locales** liées aux **contacts** de corps rigides avec l'environnement ; recherche locale par phase d'os | Idem ; les contacts annotés au cuiseur servent au verrouillage de l'orteil, pas à la recherche |
| **Demande US 2026/0260388 A1** (WO 2025/103573) | Proxima Beta (Tencent) ; déposée 2026-04-22, publiée 2026-09-03 ; **pas accordée** | Codage de mouvement par réseau : un encodeur à couches « continues » (Lipschitz en revendication 2) ; un décodeur qui envoie la donnée à **plusieurs sous-réseaux individuels** puis **combine** leurs sorties ; une couche de décompression (le mélange d'experts épars en revendication 4) | **Un seul décodeur** à poids partagés en demi-précision, par lots ; pas de sous-réseaux sélectionnés par un routeur. Le conseil dit si un décodeur unique reste à distance |
| **US 12,154,204 B2** | Samsung ; accordé 2024-11-26 ; expire vers 2043-01-15 | Synchronisation des lèvres : traits **indépendants** et **dépendants du contexte**, un premier visème décodé des premiers, un second des seconds et du premier, visème final par **somme pondérée de probabilités** puis le plus probable | Visèmes **cuits par alignement de phonèmes et dictionnaire**, sans réseau (Rhubarb, MIT, ou notre outil) ; un modèle appris sur l'outil de cuisson est **aussi** couvert (l'outil est un dispositif électronique) |
| **US 12,518,455 B2** | Samsung ; accordé 2026-01-06 ; expire vers 2044-01-17 | Audio vers avatar : extracteur partagé, encodeurs et décodeurs de **contenu** et de **style**, **embeddings dissociés** entraînés par pertes croisées | Idem ; aucun modèle appris de voix vers visage dans le moteur avant lecture par le conseil |
| **US 8,786,610 B1** | Lucasfilm ; accordé 2014-07-22, déposé 2010-06-03 ; **échéance vers 2030** **[inférence : vingt ans après le dépôt]** | Compression d'animation : on **pèse des sommets** de la forme avant la compression pour donner une priorité, puis on comprime en gardant d'abord les sommets lourds (la PCA en revendication 10) | Notre erreur est une **distance de coque virtuelle par os**, sans poids posés sur des sommets ; pour les formes de mélange : factorisation creuse avec pertes uniformes, à faire lire |
| **US 10,403,018 B1** | Electronic Arts ; accordé 2019-09-03, déposé 2016-07-12 ; **échéance vers 2036** **[inférence]** | Rendu de foule : tableaux de **contrôle, maillage, animation, tenue, texture, couleur et décalage d'animation** ; **règles à poids** pour tirer tenue et animation ; **regroupement en lots par similarité de maillage** | Variation tirée d'une **graine** par colonnes de l'ECS ; pas de règles à poids sur tenue et animation avant lecture par le conseil (chantier P6) |
| **US 9,652,879 B2** | NaturalMotion ; accordé 2017-05-16 ; expire vers 2035-08-25 | Espaces de mélange : un point hors de la zone est **projeté** sur la zone la plus proche, puis une **fonction de déplacement** donne un second point, dont les **coordonnées barycentriques** donnent les poids | Entrée **bornée à l'enveloppe convexe** et triangulation de Delaunay à coordonnées barycentriques, sans fonction de déplacement ; à faire lire |
| **US 8,228,336 B2** | Lucasfilm ; accordé 2012-07-24, déposé 2011 | Synthèse de mouvement et physique : détecter des parties de personnage **inter-pénétrées**, **désactiver leurs collisions et celles des parties plus loin de la racine**, animer par physique un temps fixé, **réactiver** | **Ragdoll actif** (P5, `027-physique`) : sortir de la pénétration par limites d'articulation et contacts mous, **sans** désactiver une branche de la hiérarchie puis la réactiver |
| **Demande US 2021/0405739 A1** | Sony ; publiée 2021-12-30 ; octroi **non lu** | Au plus N capteurs de mouvement sur le corps ; cadre le plus proche dans une base d'animations de squelettes complets ; lecture à partir de ce cadre | Chantier réalité virtuelle : à lire avant P9 ; le moteur n'en a pas besoin pour le motion matching de jeu |
| **US 8,284,197** | AMD ; accordé 2012-10-09, déposé 2009-03-16 ; **échéance vers 2029** **[inférence]** | Rendu d'instances : filtrage de flux sur GPU ; type de filtre ; niveau de détail ; tampons par niveau | Hors animation ; à ajouter à la liste du conseil pour la visibilité GPU des foules |
| **EP 1 392 556 B1** | NaturalMotion | Marcheur à plusieurs pattes avec contrôleur neuronal à oscillateurs couplés | **Expiré** (échéance 2022-01-25 d'après Google) : libre |

**Rien trouvé** (recherche du 2026-12-18) : brevet sur l'**inertialisation** (technique publiée par
Microsoft à la GDC 2018 et à SIGGRAPH 2017), sur le **Learned Motion Matching**, sur le codec
**ACL** ou sur les **quaternions duaux**. **L'absence n'est pas prouvée.** Les brevets du même
auteur que Dem Bones (US 2018/0096510 A1, « virtual entity animation », avec Disney) : **titre
seul lu, revendications non lues**.

**À ajouter à la liste du conseil (DEC-172)** : les onze lignes ci-dessus ; à ajouter à
`06-a-ne-pas-faire.md` après décision : un décodeur à sous-réseaux sélectionnés (T-NON-16 bis), la
désactivation de branche pour sortir d'une pénétration, les règles à poids de tenue et
d'animation de foule **[inférence ; proposition, pas une décision]**.

### 15.2 Visages : OpenRigLogic, QMF-Blend et ce que coûte un humain numérique

- **OpenRigLogic** (dépôt GitHub d'Epic, créé le 2026-06-05) : bibliothèques d'évaluation des rigs
  et de lecture des fichiers de définition (« DNA »), **MIT**, C++ avec liaisons Python ; « même
  évaluation de rig qu'à l'exécution de l'app de référence » **[source : page GitHub ; page « MetaHuman
  Devkit », documentation 5.8]**. Une instance de rig partage ses données et garde un état par
  personnage ; la documentation dit qu'elle « ne tient aucun état propre à une instance » et peut
  être partagée entre fils **[source : documentation de l'API]**. **Pour nous :** la licence entre
  dans la liste blanche, mais le **format** et les noms viennent de l'app de référence (DEC-060,
  DEC-071). **Usage possible : comparateur de banc** (µs par visage, mémoire), comme ACL pour les
  clips (DEC-179). Un importeur serait une décision de produit : question Q-D (15.9).
- **QMF-Blend** (Fedotov, Budge, Kavan ; SIGGRAPH Asia 2025, 2025-12-14) : factorisation creuse
  et quantifiée des formes de mélange. **Jusqu'à 100 fois moins d'octets que les formes de mélange
  creuses**, **3,2 à 4,6 fois mieux** que la décomposition de peau compressée (CSFB), calcul
  **jusqu'à 3 fois plus rapide sur CPU et 70 % plus rapide sur GPU** que l'état de l'art ;
  mesuré sur un Jetson Orin Nano 8 Go à 15 W, **un seul cœur** pour le CPU, six visages publics
  (5 944 à 23 735 sommets, 253 à 319 formes) ; **dix visages en parallèle** testés sur GPU ;
  quantification 8, 10,66 ou 16 bits (**la 10,66 bits coûte environ 30 % de plus sur CPU, 15 % sur
  GPU**) ; erreur maximale 0,153 à 0,386 cm **[source : article]**. Code d'optimisation sur
  `facebookresearch/qmf` : **licence non lue** ; code d'exécution seulement en annexe **[non
  vérifié]**. **Pour nous [inférence] :** c'est la meilleure donnée publiée pour la mémoire et le
  temps des morphs de visage (T-ANI-8, EX-14) ; le cuiseur factorise, le runtime fait deux produits
  creux. Le banc `prep-face-qmf` (15.6) le compare à des morphs creux simples.
- **Coût d'un humain numérique chez Unreal [source secondaire, 2026-05-10]** : environ 700 à
  800 os, 710 formes de mélange, **3 à 6 ms de GPU par héros** ; **800 Mo** de poils pour 50
  personnages sur 8 Go. Notre cible : un visage de foule rapproché **sans poils par brins** et
  **sans os correctifs évalués à chaque image**, avec les correctifs de pose cuits en morphs
  creux **[inférence]**.

### 15.3 Données de mouvement : licences relues à la source

| Jeu de données | Licence lue | Usage pour nous (DEC-178, T-NON-17) |
|---|---|---|
| **100STYLE** : 4 055 978 images à 60 Hz (18,8 h), un acteur, 100 styles, capture inertielle (Xsens) | **CC BY 4.0** (page Zenodo, 2022-05-04) | **Admise** : mention d'auteur. Un seul acteur : la variété d'un humain, pas d'une population |
| **CMU** (2 605 prises) | « Libre pour la recherche. On peut inclure ces données dans des produits vendus, mais **on ne peut pas les revendre directement, même converties** » (page de CMU) | **À admettre par le mainteneur** : le cuiseur transforme les données en clips compressés **dans** le produit ; il ne distribue pas la base. Question Q-C |
| **ACCAD Open Motion** | **CC BY 3.0** (pied de page vérifié le 2026-08-24 par un catalogue tiers) | Admissible avec mention ; **relire à la source** avant usage |
| **BONES-SEED** (142 000 séquences) | Réservée aux **universités** et aux sociétés de **moins d'un million de dollars de revenu** ; pas de redistribution ; **interdit d'entraîner un modèle génératif de mouvement** concurrent | **Écartée** (T-NON-17 déjà) |
| Clips d'exemple de MotionBricks | « Licence d'évaluation de données d'exemple » de NVIDIA | **Écartés** |
| Mixamo | Usage royalty-free dans un projet ; fichiers bruts non redistribuables ; **interdit d'entraîner un modèle** d'après une FAQ d'Adobe citée par un catalogue | **Écarté** pour l'apprentissage |
| LAFAN1, AMASS | non commerciales | **Écartées** (DEC-178) |

**Sources** : Zenodo (record 8127870), page CMU, page BONES-SEED, dépôt MotionBricks,
`awesome-animation-datasets` (catalogue tiers). Reste vrai : la meilleure base est la nôtre
(captures propres ou sous licence lue par le conseil).

### 15.4 Les huit techniques qui battent Unreal

Pour chaque technique : ce que fait Unreal, ce que nous faisons, le gain **visé** et sa preuve.
Aucun gain n'est une mesure de notre moteur.

**T1. Un seul format de clip évalué sur GPU, du héros à la foule.**
- *Unreal :* textures d'animation cuites pour la foule, recommandées par son équipe (2025-08-05),
  sans mélange ; 10 + 20 personnages complets et jusqu'à 500 « textures » dans la ville de
  démonstration ; peau de squelette dans la géométrie virtualisée toujours expérimentale (14.5).
- *Nous :* le clip compressé de la partie 3 est lu par un calcul GPU (un fil par os feuille,
  remontée de la chaîne, ou préfixes parallèles pour les hiérarchies profondes) ; mélange, couches
  et phase graine ; **nombre d'envois fixe, indépendant du nombre de personnages** (14.4).
- *Gain visé :* **zéro CPU par figurant** ; mélange possible ; mémoire = clips compressés, pas
  clips × images × os en texture ; passage progressif héros-foule sans changer de données
  (défaut ANI-F12). *Preuve :* 14.4 (Remedy 137 envois vers 8, 3 fois plus rapide ; Traverse 7 envois ;
  arXiv 2505.06703). *Pari :* ms GPU à 10 000 figurants (`prep-foule-anim`).

**T2. Codec à deux niveaux : accès aléatoire en mémoire, entropie sur disque.**
- *Unreal :* ACL seul (parité en mémoire).
- *Nous :* un format à accès aléatoire de la famille d'ACL 2.2 (rotation « sans la plus grande
  composante », erreur mesurée avec l'arithmétique de l'exécution) **et** un format d'archive codé
  par entropie qui se transcode au chargement (14.3).
- *Gain visé :* **0,37 fois les octets d'ACL** au même seuil (annonce des auteurs de CurveCodec 2,
  à reproduire) pour disque, téléchargement et streaming ; en mémoire, **parité** avec ACL 2.2
  (**25,74 pour 1** sur 6 558 clips de jeu, **49,38 pour 1** sur 8 000 clips de production).

**T3. Contrôleurs appris évalués par lots, partageant leurs poids.**
- *Unreal :* plugin expérimental 5.8 : **1 ms de CPU par personnage et par image** au meilleur niveau,
  200 µs au plus bas, poids 15 à 20 Mo partagés (14.5).
- *Nous :* Learned Motion Matching **à décodeur unique** (213 µs de CPU par pas en réseaux
  entièrement connectés, 12,40 Mo, un fil) en **lots de N personnages** (matrice-matrice), CPU SIMD
  ou GPU ; niveaux de réseaux plus petits par distance ; **pas de mélange d'experts** (15.1).
- *Gain visé :* **au moins 4 fois moins de CPU par personnage** que le meilleur niveau de l'app de
  référence avant le lot ; le lot vise un ordre de grandeur de plus **[inférence]** ; mémoire 12 Mo
  contre 52 Mo pour un motion matching classique (14.6). *Pari :* aucun chiffre publié de lots de
  contrôleurs de personnage de jeu.

**T4. Cadence d'animation réduite, interpolation de pose au rythme de l'image.**
- *Unreal :* réduction de fréquence par accumulation de temps ; interpolation coupée au-delà d'un
  taux de 4 (ANI-F9) ; machines d'état qui voient de grands pas.
- *Nous :* les personnages de classe B évaluent à 30 ou 60 Hz avec des pas **fixes**, et la pose
  locale précédente et courante est interpolée à chaque image de 120 Hz, sur GPU, avec les
  événements tirés **entre** deux échantillons (16.3).
- *Gain visé :* **2 à 4 fois moins d'évaluation** par personnage de classe B à 120 Hz, sans pas
  visibles. *Preuve :* l'interpolation de rendu entre deux pas fixes est le comportement par défaut
  de plusieurs moteurs (Photon Fusion : « décalage d'un pas » en contrepartie, documentation
  2025 ; Godot : animation « saccadée » quand le pas est plus lent que l'image, proposition #10770,
  2024). *Pari :* l'erreur d'interpolation des rotations rapides (bras de combat) : `prep-anim-interp-rendu`.

**T5. Reciblage cuit avec contacts, verrouillage d'orteil à l'exécution.**
- *Unreal :* reciblage à l'exécution avec double évaluation (ANI-F18) ou export ; 5.7 améliore
  le contact pied-sol.
- *Nous :* reciblage **au cuiseur** par optimisation sous contraintes de contact et d'auto-collision
  (ReConForM, Eurographics 2025 : **70 % de pénétration du sol en moins** que l'état de l'art,
  67 images par seconde en régime sur RTX 3060, hors ligne chez nous donc sans coût d'exécution) ;
  à l'exécution : un verrouillage d'orteil (Holden, 2026-07-30) sur contacts annotés.
- *Gain visé :* **0 µs de reciblage par personnage** ; glissement de pied sous les seuils perçus
  (21 mm de glissement avant dans les conditions les plus tolérantes d'un test de 2011 ;
  « tout glissement est vu » sur un sol quadrillé) (17.3 pour la précision).

**T6. Visages : morphs factorisés et quantifiés, visèmes cuits.**
- *Unreal :* 700 à 800 os, 710 formes, 3 à 6 ms de GPU par héros ; os correctifs dominants.
- *Nous :* QMF-Blend pour les formes (15.2), calcul creux sur GPU ou CPU SIMD, visèmes cuits sans
  réseau (15.1), évaluation du rig de visage séparée des solveurs (17.2).
- *Gain visé :* **mémoire des formes divisée par 3 à 4** à qualité égale et jusqu'à ×3 de CPU
  (annonces de QMF-Blend, un cœur Arm, 15 W). *Pari :* sur M2 Max et sur GPU de bureau.

**T7. Contrôle physique appris en option, mélange de politiques par poids.**
- *Unreal :* Control Rig Physics en bêta, solveur de particules 5 fois plus rapide (5.8) ;
  **aucun contrôleur physique appris** livré.
- *Nous :* ragdoll actif par moteurs (P5, déjà décidé) ; en option après P8, des politiques
  apprises avec **style imposé par un discriminateur** et **un réseau par tâche** (ARC Raiders, GDC
  2026-03-11) ; **interpolation des poids** pour des variantes à une inférence par personnage
  (CGIT 2025).
- *Gain visé :* mouvement **réactif à la physique** sans animation de chute ; N variantes pour le coût
  d'une. *Preuve et limites :* ARC Raiders a demandé « 5 à 10 personnes pendant des années » ;
  l'interpolation de poids ne gagne que 6 % de temps d'image à doubler les politiques, car 90 %
  du temps d'image est la lecture des observations (7,3 ms par image, dont 5,0 ms d'observations).
  **Pari de recherche**, jamais sur le chemin critique.

**T8. Décomposition de peau au cuiseur pour les déformations coûteuses.**
- *Unreal :* déformeurs appris, simulation de tissus et muscles en direct, coût par personnage.
- *Nous :* convertir au cuiseur les caches de tissu, de muscle et de formes de mélange en **os
  rigides et poids creux** (décomposition de peau ; Dem Bones, **BSD-3**, utilisé chez EA depuis
  2015) ; le runtime ne voit que du skinning (T-ANI-10, EX-13, EX-15).
- *Gain visé :* coût GPU d'un personnage **identique à un personnage sans déformation** ; une
  seule voie de peau (ANI-F11). *Limite :* un gain d'évaluation de **1,2 à 2 fois** seulement pour
  des rigs de production complets avec un déformeur appris (Golaem, DigiPro 2024) : ne pas choisir un
  déformeur appris pour la vitesse.

### 15.5 Outils du cuiseur à lire (jamais liés au moteur)

Le cuiseur est un programme à part (DEC-332) ; les encodeurs C ou C++ passent par un pont natif
(crate-frontière, DEC-083, DEC-086). Candidats : **Dem Bones** (BSD-3, C++ à en-têtes seuls, Eigen et
OpenMP ; EA SEED, 2019-10-08), **Rhubarb** (MIT), **QMF** (licence non lue), code de ReConForM
(licence non lue), **OpenRigLogic** (MIT, comparateur). Aucun n'est une dépendance du moteur livré.

### 15.6 Bancs de préparation nouveaux (en plus de la section 10 de la partie 3)

| Banc | Mesure |
|---|---|
| `prep-anim-codec-disque` | octets sur disque à erreur égale : ACL 2.2 contre prédicteur à contexte sans réseau, contre CurveCodec ; temps de transcodage au chargement par clip |
| `prep-anim-gpu-arbre` | ms GPU et nombre d'envois : remontée par fil contre préfixes parallèles ; profondeurs 12, 30, 60, 120 ; 1 000 à 100 000 personnages ; M2 Max |
| `prep-anim-appris-lot` | µs par personnage à 1, 64, 1 024 par lot : réseaux entièrement connectés, CPU SIMD et GPU ; mémoire des poids |
| `prep-anim-interp-rendu` | erreur de pose en cm de coque virtuelle d'une interpolation de 30 à 120 Hz, par os |
| `prep-face-qmf` | octets et µs par visage : morphs creux contre QMF 8, 10,66 et 16 bits ; CPU et GPU ; comparateur OpenRigLogic |
| `prep-foule-vs-textures` | ms GPU et Mo : évaluation du clip compressé contre texture d'animation cuite à 1 000 et 10 000 |

Les bancs des courbes, des événements, des solveurs et du sol sont en 16.4 et 17.5.

### 15.7 Ce que les designs doivent prévoir (sans doublon avec la partie 3, section 6)

| Design | À prévoir **[inférence]** |
|---|---|
| Format de clips (P4, P6) | trois formats nommés : archive (entropie), mémoire (accès aléatoire), GPU (même contenu, mise en page pour fils) ; erreur mesurée avec l'arithmétique d'exécution |
| Inférence (P8, P2) | une interface « réseau partagé, lot de N » avec repli CPU ; aucune promesse sur les vecteurs coopératifs |
| Boucle d'images (P1) | pose à pas fixe 30 ou 60 Hz plus interpolation au rythme de l'image pour la classe B |
| Visage (P3, P6) | un évaluateur creux séparé du moteur de solveurs (17.2) ; correspondance de noms à l'import |
| Cuiseur (P4) | reciblage avec contacts, factorisation de formes, décomposition de peau, visèmes par alignement |

### 15.8 Ce qui n'est pas vérifié

- **CurveCodec 2** : préimpression ; date, matériel de mesure et reproduction par un tiers non lus.
- **Plugin de contrôleurs appris de l'app de référence** : chiffres (1 ms, 200 µs, 15 à 20 Mo, 4 à 18 h)
  lus en traduction automatique ; matériel non dit ; page anglaise non relue.
- **GTA 6** : aucune source primaire. **The Last of Us Part II, Fort Solis, « Motion Matching at EA »** :
  résumés de GDC Vault seulement ; **Assassin's Creed Shadows** non lu.
- **MotionBricks** : 15 000 images par seconde sans matériel. **ARDY** : licence du code non lue.
- **Brevets** : revendications 2 et suivantes non lues ; échéances = estimation de Google ou calcul
  de vingt ans ; octroi du brevet Sony non lu ; titulaire exact de plusieurs brevets cédés par
  garantie bancaire (EA, 2026-08-04) non étudié.
- **Dem Bones, QMF, ReConForM** : brevets possibles des mêmes auteurs non lus.
- **Nanite squelettique** : « expérimental » en 5.7 d'après l'équipe de l'app de référence, « bêta » d'après un
  blog tiers ; je retiens l'équipe.
- Budget : environ 45 recherches et lectures sur 90 ; Unity, Godot et Bevy lus seulement pour
  les courbes, événements et IK (sections 16 et 17).

### 15.9 Questions pour le mainteneur (la recommandation en premier, DEC-088)

1. **Q-A. Le codec garde-t-il un second niveau codé par entropie pour le disque ?** A (recommandé) :
   oui, deux niveaux (mémoire à accès aléatoire, archive entropique) — jusqu'à 0,37 fois les octets
   d'ACL, CurveCodec 2 (à reproduire) ; B : un seul niveau, parité avec ACL 2.2.
2. **Q-B. Prévoit-on dès P6 l'interface d'inférence par lots (poids partagés) ?** A (recommandé) :
   oui, repli CPU SIMD, modèles après P8 — 213 µs par pas sans lot contre 1 ms chez Unreal, MIG 2023
   et page 5.8 ; B : aucune interface avant P8.
3. **Q-C. Admet-on la base CMU et ACCAD (en plus de 100STYLE) dans DEC-178 ?** A (recommandé) : oui
   avec mention d'auteur, jamais redistribuées brutes — CMU permet l'inclusion dans un produit vendu,
   pas la revente ; B : 100STYLE seule.
4. **Q-D. Que fait-on d'OpenRigLogic (MIT) ?** A (recommandé) : comparateur de banc seulement, aucun
   import du format — mesure la mémoire et les µs sans emprunter les noms (DEC-060, DEC-071) ;
   B : importeur facultatif de ses fichiers de définition en module éteint ; C : rien.
5. **Q-E. Les personnages de classe B évaluent-ils à 30 ou 60 Hz avec interpolation à 120 Hz ?**
   A (recommandé) : oui, réglage par niveau de détail — 2 à 4 fois moins d'évaluation ; B : tout à
   120 Hz.
