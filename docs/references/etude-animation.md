# Étude R&D : animation (évaluation, mélange, motion matching, cinématique inverse, visages, déformation, foules)

> **Date : 2026-11-18.** Étude de recherche et développement (DEC-150, vague 3), faite sur
> internet. Elle nourrit la spec `docs/specs/animation.md` et le futur design `animation.md` de
> P6b. Elle ne contient ni design, ni spec, ni code. Chaque affirmation porte une marque :
> **[source]** (page, présentation ou publication nommée), **[inférence]** (mon raisonnement pour
> notre moteur) ou **[non vérifié]** (vu dans un résumé, de mémoire, ou page illisible). Aucun
> chiffre n'est une mesure de notre moteur.
>
> **Comment la recherche s'est faite.** Une quinzaine de recherches web sont passées, brevets
> d'abord (motion matching, synchronisation des lèvres, déformation apprise, foules) ; l'outil a
> ensuite refusé les suivantes (budget partagé épuisé). Le reste vient de lectures directes de
> pages connues : blog de Nicholas Frechette (ACL), blog de Daniel Holden, pages de projets de
> recherche, interface publique de crates.io, GPU Gems 3, fiches de jeux de données, pages de
> dépôts GitHub. Quand une page n'a pas pu être lue (GDC Vault demande une connexion), je le dis.
> Aucune requête ne contenait le nom du mainteneur ni du projet.

## 1. Ce qui est décidé, et la question que l'étude tranche

**Décidé.** Le moteur vise 120 images par seconde ; le monde d'un nouveau jeu avance 120 fois par
seconde (`docs/design/frame.md`, DEC-116). La machine du mainteneur n'est pas une référence
(DEC-148) : toutes les plateformes et tous les matériels à égalité. Aucune fonction n'est absente
parce qu'une machine ne la porte pas ; un chemin qui manque de matériel est écrit et bloqué,
visible (DEC-142). Tout est multijoueur par défaut, serveur qui fait foi (DEC-136). Un répartiteur
CPU/GPU déplace le travail qui sait tourner des deux côtés ; la simulation qui doit être
identique entre machines reste sur le CPU ; jamais de relecture GPU dans la même image (DEC-173).
Les licences sont permissives seulement (DEC-061 : `deny.toml` admet MIT, Apache-2.0, BSD-2/3,
ISC, Zlib, BSL-1.0, CC0, Unicode ; ni GPL, ni LGPL, ni MPL, ni CDLA). L'animation est « complète
et avancée » (DEC-024) ; le ragdoll actif est voulu (DEC-133, DEC-134) ; les modèles d'IA locaux
sont réservés à l'éditeur, au chantier P8c (DEC-135).

**Déjà traité ailleurs.** Raccord ragdoll-solveur : `etude-physique.md` §2.14. Interface IA vers animation et quatre niveaux de détail : `etude-pnj-navigation.md` §3.8 (T-IA-1). Rendu de la peau, des cheveux, des yeux : P3d.

**La question.** Quelle est la meilleure combinaison connue pour animer des personnages et des
foules d'un réalisme extrême **à 120 images par seconde**, sur tous les matériels, avec un
résultat prévisible en multijoueur ? Réponse courte, développée plus bas :

1. **Une seule donnée de pose et un seul format de clip**, évalués par lots en parallèle sur le
   CPU (SIMD) pour les personnages proches, et par le même format sur GPU pour les foules ;
2. **Des transitions par inertialisation** (un seul état évalué), pas de fondu à double
   évaluation ;
3. **Le motion matching classique** comme chemin des héros, en module, et **les modèles appris
   comme options éteintes** (brevet, données, matériel : section 3.4) ;
4. **Un budget d'animation en millisecondes** qui dégrade avant de ralentir, aligné sur le
   marché de budget de l'IA (T-IA-1) ;
5. **Deux classes d'état d'animation** pour le réseau : ce qui doit être identique (autorité) et
   ce qui est cosmétique (section 3.12).

## 2. Le cadre chiffré

- 1 s / 120 = **8,33 ms** pour toute la frame, rendu, physique, animation et IA compris
  **[inférence : arithmétique]**.
- Un seul chiffre publié de coût de motion matching par personnage est ressorti : environ
  **0,25 ms de CPU pour la seule sélection de locomotion** d'un personnage, contre 0,008 ms pour
  une machine d'état, dans une démonstration d'Unreal 5.7 ; la machine n'est pas nommée, la scène
  ne contient qu'un personnage **[source : message de forum d'un utilisateur d'Unreal, « State
  Machine vs. Motion Matching - Demo Performance Analysis Share », 2026 ; non reproductible]**.
  Cela fait 30 % d'une image de 8,33 ms pour trente personnages sur un seul cœur
  **[inférence]**. La conclusion : à 120 Hz, la recherche de motion matching doit être **étalée
  dans le temps** (5 à 20 Hz, comme la décision d'IA) et **partagée** (section 3.3).
- Le plus gros clip testé par la bibliothèque de compression ACL se décompresse en pose complète
  en **28,8 µs** (médiane, cache froid, iPad Pro 10,5 pouces, version 2.1.0) ; un petit clip en
  0,9 µs **[source : documentation d'ACL, page « decompression_performance »]**. Le nombre d'os de
  ces clips n'est pas donné sur cette page **[non vérifié]**. Si un héros fait un mélange de trois
  clips plus des transitions, on est à l'ordre de 100 µs par personnage avant toute cinématique
  inverse **[inférence]**. Mille personnages à ce prix feraient 100 ms de CPU, soit 8 ms sur
  12 cœurs : **tout le budget**. Voilà pourquoi la foule ne peut pas passer par le chemin des
  héros, et pourquoi les niveaux de détail d'animation sont obligatoires, pas facultatifs.
- Un trait connu du chemin des foules sur CPU : le travail d'animation d'un PNJ lointain ne se
  voit pas, donc le meilleur coût est zéro (D16). Ubisoft l'a dit pour Assassin's Creed Unity :
  l'animation par niveaux de détail aide parce que le mouvement coûte surtout du CPU **[source :
  compte rendu japonais de la présentation GDC 2015 « Massive Crowd on Assassin's Creed Unity : AI
  Recycling », via recherche ; la page de GDC Vault demande une connexion]**.

### Ce que nos documents prévoient aujourd'hui

La spec `animation.md` pose déjà vingt-deux exigences (EX-1 à EX-22) : évaluation par lots sans
allocation (EX-1 à EX-4), compression à erreur en distance de sommet (EX-6), machines d'état en
données et inertialisation (EX-8), solveurs de cinématique inverse (EX-11), reciblage unifié
(EX-12), skinning GPU à tampons persistants (EX-13), morphs creux (EX-14), chemin foule continu
avec le héros (EX-19, Q-10). **Écarts communs** : aucune cible chiffrée ; aucun choix de codec ni
de forme de données ; le corps des solveurs, du reciblage et des visages n'a pas été lu (spec §15) ;
rien sur la parole, la capture, le motion matching ni les modèles appris ; et rien sur ce que
l'animation décide en réseau (DEC-136 classe l'animation de pose hors de la photo, ce qui laisse
les tirs rembobinés et les fenêtres d'attaque sans réponse).

## 3. L'état de l'art, technique par technique

### 3.1 Évaluation des squelettes et compression des clips

**Ce que c'est, en mots simples.** Un clip est une suite de poses ; pour l'afficher il faut,
à un instant donné, retrouver la rotation, la position et l'échelle de chaque os (« échantillonner »)
puis les composer de la racine aux extrémités (« cinématique directe »). Stocker toutes les
valeurs coûte de la mémoire ; on compresse donc en gardant moins de valeurs et en moins de bits,
tant que l'erreur reste invisible.

**Qui le fait le mieux.**
- **ACL (Animation Compression Library)**, de Nicholas Frechette : licence **MIT**, intégrée au
  moteur le plus répandu comme codec par défaut (notre spec §13) ; en version 2.1.0 depuis
  décembre 2023 **[source : dépôt GitHub d'ACL ; article « acl v2.1.0 », 16 déc. 2023]**. Elle
  mesure l'erreur **à la distance d'un sommet virtuel**, pas sur la clé : l'erreur qui compte est
  celle qu'on voit sur la peau **[source : blog de l'auteur ; spec §13]**. Chiffres publiés :
  sur 6 558 clips du jeu Paragon, version 1.1 contre le codec d'Unreal 4.19.2 : rapport
  18,91:1 contre 10,88:1 (226,09 Mo contre 392,97 Mo), erreur au 99e centile 0,0116 cm contre
  0,0328 cm, compression 2,5 fois plus rapide ; décompression « jusqu'à 4,8 fois plus rapide »
  **[source : article « Smaller, faster », 8 sept. 2018 ; plateforme non précisée]**. La version
  2.1.0 gagne encore 10 à 15 % de mémoire en moyenne (os de pose de repos retirés : 3 à 5 % ; plus
  grosse « coque dominante » : jusqu'à 10 %), à vitesse de décompression égale ou meilleure
  **[source : article « acl v2.1.0 » ; matériel non précisé]**. Testée en continu sur Windows, Linux, macOS, ARM64 et WebAssembly avec SIMD **[source : README d'ACL]**.
  Pièges : bibliothèque en C++ ; **pas de portage Rust connu** **[source : recherche crates.io]**.
- **ozz-animation** (Guillaume Blanc), licence **MIT** pour la version C++ : échantillonnage et
  mélange en « tableaux de structures séparées » (SoA, quatre valeurs à la fois pour le SIMD), un
  cache d'échantillonnage décompressé par lecteur **[source : documentation d'ozz]**. Pas de
  chiffres de vitesse publiés **[source : recherche ; aucun trouvé]**. **Le portage Rust
  `ozz-animation-rs` 0.11.0 (14 oct. 2025) est sous MPL-2.0 : refusé par DEC-061**
  **[source : API de crates.io]** ; il demande aussi un compilateur de nuit pour le SIMD
  **[source : page docs.rs]**.

**Ce que nous prévoyons / l'écart.** EX-6 demande la décompression sélective par os et une erreur
en distance de sommet : bien. Rien n'est dit de **qui écrit le codec**. Les deux voies : lier
ACL (C++, dont la compilation et la liaison ne sont pas du Rust propre et passent par des
frontières à autoriser, DEC-083) ou écrire un codec à nous en Rust sur la même idée, avec ACL
**comme étalon de banc**, la manière dont DEC-146 traite meshoptimizer.

**Recommandation (R1).** Écrire en Rust un codec à nous : pistes de rotation, de translation et
d'échelle séparées, quantification à largeur variable, découpage en segments, erreur mesurée à
une distance de sommet par os (virtuelle, réglable), décompression par os requis, SIMD en lots de
plusieurs personnages, cache adressé par contenu au cook (EX-6). Banc `prep-anim-codec` : ACL (MIT)
en étalon sur les mêmes clips. Licence : l'idée d'ACL est publique et sa licence est permissive ;
reprendre du code exige de garder l'avis MIT **[inférence]**. Aucun brevet vu sur ACL
**[non vérifié : je n'ai pas cherché de brevet sur la compression de clips]**.

### 3.2 Mélange, machines d'état, inertialisation

**Ce que c'est.** Passer d'un clip à un autre sans saut. L'ancienne façon est le **fondu enchaîné**
(on évalue les deux clips et on les mélange : double coût pendant la transition). L'**inertialisation**
évalue seulement le nouveau clip et efface en douceur la différence de départ avec un ressort amorti :
un seul état actif.

**Qui le fait le mieux.** L'inertialisation est dans notre spec §13 comme une force du moteur le
plus répandu. Daniel Holden en a donné une variante, le **« dead blending »** (billet de blog, sans
date lue sur la page) : au lieu d'un décalage qui s'estompe, on **extrapole** l'ancien clip et on
fond depuis cette extrapolation ; l'extrapolation peut être linéaire, amortie, bornée par les
limites d'articulation, ou apprise par un petit réseau (2 couches de 128 unités, 300 Ko de poids,
environ 30 µs par image sur son ordinateur portable) **[source : billet « Dead Blending »,
theorangeduck.com ; la comparaison avec le fondu simple n'est pas chiffrée]**. Inconvénients dits
par l'auteur : amortit le détail, peut faire glisser les pieds, pas de longs fondus sans contrôle
**[source : même billet]**. Le talk de référence sur l'inertialisation en jeu est celui de
D. Bollinger (GDC 2018, Gears of War) **[non vérifié : titre connu, page GDC Vault non lue]**.

**Graphes d'états en Rust.** `bevy_animation` 0.20.1 et `bevy_animation_graph` 0.11.0 (MIT OU Apache-2.0) dépendent de l'ECS de Bevy : exemples d'organisation, pas dépendances **[source : crates.io ; inférence]**. O3DE fait de son motion matching un nœud de graphe **[source : blog d'O3DE]**.

**Ce que nous prévoyons / l'écart.** EX-8 : machines d'état en données, transitions par fondu,
inertialisation ou fonction. Le design doit choisir **l'inertialisation comme défaut**, et
imposer que la machine d'état soit **compilée en tableaux** (états, transitions, conditions dans
des colonnes) pour éviter la récursion de nœuds-objets que le spec relève comme défaut ANI-F10.

**Recommandation (R2).** Graphe d'états et de mélange compilé en tableaux plats, évalué par lots ;
transitions par inertialisation par défaut ; dead blending en option par transition ; un fondu à
double évaluation seulement si le design le demande explicitement. Banc `prep-anim-melange`
(coût par transition, erreur de position des pieds, pop) **[inférence]**.

### 3.3 Motion matching

**Ce que c'est.** À chaque instant, on cherche dans une base de captures le petit morceau de
mouvement qui ressemble le mieux à ce que l'on veut (trajectoire future, pieds, vitesse), on saute
dessus et on joue. Pas de graphe de transitions à tracer à la main.

**Qui le fait le mieux.**
- Les références sont les talks de Simon Clavet (Ubisoft, For Honor, GDC 2016) et de Kristjan
  Zadziuk (GDC 2016, « Animation Bootcamp : Motion Matching ») **[source : liste de talks trouvée
  par recherche ; pages GDC non lues, aucun chiffre repris]**.
- Une implémentation ouverte et documentée : le moteur O3DE. Une base de **1 heure à 30 Hz
  = 108 000 images** ; avec 59 dimensions de traits, la matrice fait environ **6,4 millions de
  valeurs, soit 24,3 Mo** ; les valeurs sont rangées par ligne pour le cache ; une recherche
  « large » par arbre kd, puis un calcul de coût complet sur les candidats ; elle ne tourne que
  quelques fois par seconde ; traits de départ : trajectoire passée et future, positions et
  vitesses des pieds ; « 4 échantillons passés sur 0,7 s, 6 futurs sur 1,2 s » **[source : blog
  d'O3DE, « Motion Matching in O3DE »]**.
- **Piège du coût** : plus de traits, plus de mémoire et de coût ; une base trop pauvre se voit par un coût de trait élevé ; on perd le contrôle fin de la durée des mouvements **[source : blog d'O3DE]**.
- **Brevet.** Brevet américain **accordé** US 12,403,400 B2, « Learning character motion alignment with periodic autoencoders », **Electronic Arts** (inventeurs Starke et Chaput ; publié sous US20230310998A1 ; gazette de l'office du 2 septembre 2025, date déduite du nom de la page) **[source : Google Patents et gazette de l'USPTO ; revendications lues seulement en résumé]**. Il couvre un motion matching sur une **variété de phases** à plusieurs **canaux de phase locaux** (vecteurs à deux dimensions : phase, fréquence, amplitude), avec recherche du plus proche voisin par canal puis mélange **[source : même résumé]**, donc l'usage du **DeepPhase** (2022) en motion matching **[inférence]**. Le motion matching « classique » (traits de pose et de trajectoire) est publié depuis 2016 ; sa portée face au brevet est à faire lire par le conseil **[inférence]**. Aucun brevet trouvé sur le Learned Motion Matching **[absence non prouvée]**.

**Pour nous.** Chemin des **héros** et PNJ proches, jamais de la foule. À 120 Hz : recherche à 5-20 Hz étalée en créneaux, arbre kd ou recherche exhaustive SIMD, traits en demi-flottants, inertialisation à chaque saut, trajectoire future partagée avec l'évitement (étude PNJ §3.8) **[inférence]**. Une recherche exhaustive est parallèle et sans branche, donc naturelle sur GPU ; mais son résultat arrive une image plus tard, ce que DEC-173 interdit dans la même image : seulement pour le niveau 1 **[inférence ; à mesurer]**.

**Recommandation (R3).** Module `motion_matching` en P6b : traits réglables, base de captures
cuite par P4, recherche par lots à créneaux étalés, **pas de variété de phases** tant que le
conseil n'a pas lu US 12,403,400 (T-NON à ajouter), mesure par banc `prep-mm-recherche`.

### 3.4 Variantes apprises et modèles génératifs de mouvement

**Ce que c'est.** Remplacer la base de captures et la recherche par un réseau de neurones qui
produit directement la prochaine pose.

**Qui le fait.**
- **Learned Motion Matching** (Holden, Kanoun, Perepichka, Popa, Ubisoft La Forge, SIGGRAPH 2020) :
  trois réseaux remplacent trois étapes ; au moment du jeu il ne reste que les poids ; la mémoire
  reste petite même si les données grossissent **[source : page de l'auteur ; aucun chiffre de
  mémoire ni de vitesse sur la page]**. Le code d'exemple est sous **MIT**, mais le **jeu de
  données d'entraînement (Ubisoft La Forge Animation Dataset, « LAFAN1 ») est sous CC BY-NC-ND 4.0** :
  non commercial et sans œuvres dérivées, donc inutilisable chez nous **[source : dépôt
  orangeduck/Motion-Matching ; dépôt ubisoft-laforge-animation-dataset : 77 séquences, 5 acteurs,
  environ 4,6 h]**. Pas de jeu livré connu **[non vérifié : second résumé]**.
- **DeepPhase** (2022) : un auto-encodeur périodique apprend des phases sur de grandes bases ;
  le code est « pour la recherche ou l'éducation, pas librement disponible pour un usage commercial »,
  les captures sont en CC BY-NC 4.0 **[source : dépôt AI4Animation]** ; **brevet d'Electronic Arts**
  (section 3.3). **Exclu par défaut.**
- **Modèles à diffusion ou à flux** : CAMDM (diffusion conditionnelle, entraîné sur 100STYLE, licence du code non lue) ; Control Operators (SIGGRAPH Asia 2025) ; billets de Holden sur le « flow matching » (11 nov. 2026) ; aucun chiffre de vitesse lu **[source : pages de projet et de blog]**.
- **NVIDIA MotionBricks** (SIGGRAPH 2026, arXiv 2604.24833, 27 avril 2026) : un seul modèle latent pour plus de 350 000 clips et des « primitives intelligentes » de navigation et d'interaction ; **2 ms et 15 000 images par seconde** annoncés par les auteurs, **matériel non précisé**, non reproduits par un tiers ; 5 ms sur le module Jetson d'un robot **[source : résumé arXiv ; article i-scoop du 29 oct. 2026]**. Licences contradictoires (code Apache-2.0 d'après la presse, modèles sous licence NVIDIA, échantillons en évaluation seulement, rien sur la page du projet) ; données : BONES-SEED (142 220 mouvements, 288 h, licence de Bones Studio, usage commercial non établi) ; GPU NVIDIA (TensorRT, Warp) **[source : page du projet ; fiche Hugging Face ; non vérifié]**.
- **Jeux de données utilisables.** **100STYLE** : environ 18,5 h (calcul : 4 millions d'images à
  60 Hz) d'un seul acteur, 100 styles de locomotion, **CC BY 4.0** : commercial permis avec
  mention **[source : page du jeu de données]**. **AMASS** : non commercial et interdit pour
  entraîner un produit commercial **[source : licence AMASS]**. **CMU** : décrit comme libre pour
  la recherche et les projets commerciaux **[non vérifié : site de l'université illisible
  depuis ici ; sources secondaires]**. Captures du commerce : MoCap Online annonce que sa licence
  « Standard » autorise l'usage commercial **[source : page du vendeur ; à lire par un conseil]**.
  Bilan : **pour un moteur qui livre un produit, la seule base de départ sûre est la nôtre, en
  captures à nous ou sous licence claire** ; 100STYLE (CC BY) sert à prototyper **[inférence]**.

**Pour nous.** Un réseau tourne sur CPU (`tract-onnx` 0.23.10, MIT OU Apache-2.0, 5 nov. 2026 **[source : crates.io]**) ou sur GPU ; un petit réseau coûte de l'ordre de 30 µs **[source : Holden]**. Un réseau en virgule flottante n'est pas identique entre CPU, GPU et architectures : il ne décide jamais d'une chose d'autorité **[inférence]**. Sans captures à nous, un modèle appris est un risque de licence.

**Recommandation (R4).** Les modèles appris entrent comme **modules facultatifs éteints par
défaut**, après P8c (infrastructure d'inférence), pour le niveau 0 héros : (a) Learned Motion
Matching (idée publique, aucun brevet trouvé), entraîné sur **nos** captures ; (b) un modèle à
flux ou à diffusion à l'étude ; (c) **jamais** MotionBricks comme dépendance (GPU d'un seul
fabricant, licences contradictoires, données fermées) ; il reste un comparateur de banc. Chaque
modèle est du cosmétique (classe B, section 3.12).

### 3.5 Cinématique inverse (IK)

**Ce que c'est.** Trouver les angles d'une chaîne d'os pour que la main ou le pied atteigne un but.

**Les méthodes.**
- **Deux os analytique** (hanche-genou-cheville) : solution exacte, quelques dizaines
  d'instructions ; la base des pieds au sol **[inférence : méthode classique]**.
- **FABRIK** (Aristidou et Lasenby, 2011) : itère en tirant et en poussant les points de la
  chaîne, sans matrices ; réputée plus rapide et plus naturelle que les méthodes à jacobienne
  **[non vérifié : page de l'auteur illisible ; résumé de mémoire]**. **CCD** : tourne un os à la
  fois vers le but, avec limites d'articulation ; simple, parfois raide **[non vérifié, même
  réserve]**. Notre spec §13 liste déjà FABRIK, CCD avec limites, spline, jambe, regard, ressorts.
- **Verrouillage du pied** : Holden, 30 juillet 2026, « Foot Locking IK » : on modifie la pose
  existante (et pas on la remplace) ; la jambe se résout en deux os après calcul d'une cible de
  talon ; pendant le contact, la cible d'orteil est figée au point d'appui ; les entrées et sorties
  de contact passent par une inertialisation cubique ; contacts détectés par seuil de vitesse
  d'orteil de 0,1 à 0,5 m/s et de hauteur d'environ 0,1 m, nettoyés par vote majoritaire et
  lissage ; une correction hors ligne itère 25 000 fois sur un clip **[source : billet de
  l'auteur]**. Il dit que le glissement de pied est une erreur de vitesse entre le jeu et la
  source, que c'est l'**orteil** qu'il faut verrouiller, et qu'une correction trop forte (baisser
  le bassin) est pire qu'un peu de glissement **[source : même billet]**. Aucun chiffre de coût.
- **Corps entier** : plusieurs buts à la fois (mains, pieds, tête) ; les caisses Rust de cinématique inverse vues sont peu maintenues (`k` 0.32.0, Apache-2.0, dernière mise à jour 10 sept. 2024 **[source : crates.io]**).

**Pour nous.** La cinématique inverse exige une pose locale CPU et dépend de la scène (sol, buts) :
elle reste **sur le CPU**, bornée, avec un coût déclaré par solveur, un seuil de niveau de détail
et un alpha (EX-11). Pieds au sol : une requête de sol **par pas** de physique, lancée en lot
(P5 « requêtes de scène en lots ») plutôt qu'un rayon par pied en plein milieu de l'évaluation
**[inférence]**.

**Recommandation (R5).** Solveurs écrits à nous en Rust sur la pose en SoA : deux os, FABRIK,
CCD à limites, spline, regard, visée ; **verrouillage d'orteil à contacts annotés au cook**, avec
inertialisation d'entrée et de sortie ; une pile « corps entier » à buts pondérés dans un second
temps. Chaque solveur déclare son coût, son seuil de niveau de détail, son alpha. Banc
`prep-anim-ik` : µs par solveur et par chaîne, glissement du pied en cm/s.

### 3.6 Animation procédurale et physique : ragdoll actif, contrôle appris

**Ce que c'est.** Le corps se comporte comme un corps physique tout en suivant une animation :
équilibre, réaction aux chocs, se relever, s'accrocher.

**L'état de l'art.**
- **Moteurs sur des corps dynamiques** (« clés molles ») et corps cinématiques (« clés dures ») :
  les ragdolls animés de Jolt, un banc de 3 680 corps avec moteurs actifs **[source : dépôt et
  documentation de Jolt, repris de `etude-physique.md` §2.14 ; non relu ici]**. Le raccord
  animation-physique (os cinématiques, poids par corps, moteurs, retard explicite d'une image ou
  zéro) est l'exigence EX-16.
- **Contrôle physique appris** : DReCon (Bergamin et Clavet, 2019 : contrôleur cinématique plus
  politique apprise de retour) ; **SuperTrack** (Ubisoft La Forge, 2021) : un **modèle du monde**
  (réseau qui prédit la prochaine pose d'un ragdoll) et une **politique** (réseau qui donne les
  moteurs) entraînée à travers le modèle ; sur LAFAN1, la politique suit environ 80 % des
  mouvements pendant plus de 30 s après environ 40 h d'entraînement, contre environ 5 % pour le
  PPO standard ; environ 3 h pour le contrôleur temps réel ; le modèle du monde dérive après
  environ une seconde **[source : page du projet chez Ubisoft La Forge]** ; **MaskedMimic**
  (Tessler, Guo, Nabati, Chechik, Peng, sept. 2024) : un seul contrôleur à base physique, tout
  vu comme un remplissage de mouvement masqué ; coût d'exécution non lu **[source : résumé
  arXiv 2409.14393]**. **Aucun de ces papiers n'a fourni de coût par image en jeu.** Les données
  de SuperTrack sont LAFAN1 (CC BY-NC-ND) : pas pour nous.
- **Piège** : entraîner une politique par morphologie est un pipeline lourd, hors du chemin critique **[inférence ; même verdict que l'étude de physique]**.

**Recommandation (R5, suite).** Ragdoll actif par moteurs à ressort amorti et blend par os
(niveaux de détail, budget de ragdolls actifs) en P6b ; contrôle appris en **pari de recherche** après
P8c, sur nos données, jamais au chemin critique ; l'interface « pose cible par articulation »
sans copie par os que demande l'étude de physique est l'entrée du design.

### 3.7 Animation des visages

**Ce que c'est.** Un visage s'anime par un petit nombre de contrôles (« FACS » : les unités
d'action musculaires du visage, décrites par Ekman) qui pilotent des **blendshapes** (formes de
visage mélangées) et des os. Les rigs complets du commerce combinent os, correctifs et
cartes d'animation (rides, couleur du sang).

**Qui le fait.**
- **Ensemble de 52 contrôles de visage** : l'ensemble d'ARKit d'Apple est le contrat de fait pour
  les captures sur téléphone ; MediaPipe de Google sort 52 scores de blendshapes en [0, 1] avec
  des noms de type `jawOpen` ou `eyeBlinkRight` (modèles : détection BlazeFace 128 × 128, 478
  repères de visage 256 × 256, prédiction de blendshapes ; poids en demi-flottants ; web, Android,
  iOS, Python) **[source : documentation de MediaPipe Face Landmarker ; **licence non lue**, latence
  non donnée]**. Les noms ARKit appartiennent à Apple : notre moteur aura ses noms (DEC-060) et une
  **table de correspondance à l'import** **[inférence]**.
- **Synchronisation des lèvres depuis l'audio** :
  - **Rhubarb Lip Sync** : outil hors ligne, **MIT**, deux reconnaisseurs (PocketSphinx pour
    l'anglais, un reconnaisseur de sons indépendant de la langue pour le reste) **[source :
    dépôt de Rhubarb ; licence du fichier LICENSE.md lue]**. Il sert à l'outillage au cook, pas
    lié au moteur ; aucun chiffre de vitesse publié.
  - **NVIDIA Audio2Face-3D** : modèle (transformeur et diffusion, environ **1,8 × 10⁸ paramètres**,
    entrée 16 kHz, sorties peau, langue, mâchoire, yeux) ; SDK sous **MIT** (CUDA 12.8, TensorRT 10.13,
    GPU NVIDIA, Windows et Linux) ; **poids sous la « NVIDIA Open Model License »** (usage commercial
    annoncé permis) ; entraîné sur moins de 10 000 h d'audio et de mouvement 3D de visage, dont
    l'origine exacte n'est pas dite ; testé sur T4 à RTX 5090 ; aucune latence chiffrée **[source :
    fiche Hugging Face v3.0 ; dépôt GitHub du SDK]**. **Un seul fabricant de GPU, licence propre**
    : comparateur et module facultatif, pas le chemin par défaut **[inférence]**.
  - **Brevets** : plusieurs brevets américains de synchronisation des lèvres existent, par exemple US 12,154,204 (« Light-weight machine learning models for lip sync animation on mobile devices », priorité d'octobre 2021) et US 12,518,455 (« Machine learning-based approach for audio-driven avatar animation ») **[source : titres vus dans les résultats ; titulaires et statut non vérifiés]**. Un conseil les lit avant le design du visage appris.
- **Capture de visage** : par téléphone (ARKit, MediaPipe), la voie bon marché ; latence de MediaPipe non publiée **[non vérifié]**. Le rig facial du moteur le plus répandu (spec §13) a une bibliothèque dont la licence n'est pas lue : pas une dépendance, aucun emprunt.

**Pour nous.** Rien ne vaut l'**évaluation creuse** : seuls les contrôles non nuls coûtent
(EX-14). Morphs de visage sur GPU en calcul (poids creux), avec repli CPU SIMD ; combinaison
« joints + blendshapes » où les joints portent les grands mouvements (mâchoire, yeux) et les
blendshapes les détails ; correctifs pilotés par les mêmes contrôles ; les yeux (T-RND-24) ont
leur propre animation (saccade, convergence, paupières suivent le regard) **[inférence]**.
Synchronisation des lèvres : **visèmes cuits au cook** à partir de l'audio et d'une transcription
(chemin déterministe, identique partout, classe A si un jeu en dépend) ; un modèle audio vers
visage appris est un module facultatif de classe B.

**Recommandation (R6).** Rig de visage à contrôles creux (FACS), table de correspondance
ARKit/MediaPipe à l'import, évaluation de morphs en calcul avec repli CPU ; lèvres : visèmes cuits
par défaut, modèle appris en module éteint ; données d'entraînement : à nous.

### 3.8 Déformation : skinning linéaire, quaternions duaux, correctifs, déformeurs appris

**Ce que c'est.** Le **skinning** déforme le maillage selon les os. Le skinning linéaire (LBS)
mélange les matrices d'os par sommet ; il écrase le volume quand un os tourne sur lui-même
(« effet bonbon »). Les **quaternions duaux** (DQS) mélangent des rotations plus justement et
gardent le volume.

**Les chiffres publiés.** DQS : **7 instructions de plus** dans le shader de sommets que LBS dans
l'implémentation des auteurs ; la version qui gère l'échelle et le cisaillement demande une seconde
passe de **29 instructions de plus** ; pas de coût de préparation ; défaut connu : la peau prend
toujours le chemin le plus court (retournements) **[source : page de Kavan et coll., « Skinning with
Dual Quaternions », I3D 2007]**. Cette page ne mentionne aucun brevet **[source : même page]**.
**Apprentissage.** Les **« neural blend shapes »** (Li, Aberman, Hanocka, Liu, Sorkine-Hornung,
Chen, SIGGRAPH 2021) prédisent poids de peau et correctifs dépendants de la pose pour un maillage
quelconque, sans supervision directe **[source : résumé arXiv 2105.02451]**. Les déformeurs appris
des moteurs du commerce tournent sur le GPU (notre spec §15 : « description seulement »). **Je n'ai
pas pu lire de chiffre de coût de déformeur appris dans un jeu livré** **[non vérifié]**. Je n'ai
trouvé aucun brevet de déformation par réseau lors de ma recherche **[source : résultat de
recherche : un article de recherche seulement ; absence non prouvée]**.

**Pour nous.** Les meilleurs résultats visibles viennent de la **combinaison** : LBS comme base,
quelques **os correctifs** (os de torsion, os de volume) pilotés par la pose, DQS en option par
région (épaule, avant-bras), et **morphs correctifs** déclenchés par la pose (genou, coude). Un
déformeur appris est une option de la classe B éteinte par défaut, entraînée sur des maillages
à nous. À côté, **8 influences par sommet** (EX-15) et **indices d'os sur 16 bits** suffisent
**[inférence]**.

**Recommandation (R7).** Skinning de base LBS, DQS par région déclaré dans l'asset, os de torsion
et de volume générés au cook, morphs correctifs par la pose ; déformeur appris en module éteint ;
banc `prep-skin-qualite` (écart au maillage de référence en mm, coût en ns par sommet).

### 3.9 Skinning sur GPU : une passe, pour toutes les passes

**Ce que c'est.** Le GPU calcule la position finale de chaque sommet, une seule fois, et toutes
les passes de rendu (profondeur, couleur, ombres, rayons) lisent le résultat. Sinon, chaque passe
re-déforme le maillage.

**L'état de l'art.**
- **Tampon persistant à l'échelle de la scène**, mise à jour par plages seulement quand la pose
  change, détection d'une pose inchangée, vecteurs de mouvement à partir de la pose de l'image
  précédente : EX-13 du spec. L'écart avec le moteur le plus répandu : quatre à cinq chemins de
  skinning (ANI-F11), écriture CPU de matrices à chaque image sans détection de pose inchangée
  (ANI-F5) **[source : notre spec]**.
- **Squelettes profonds sur GPU** : arXiv 2505.06703 (mai 2025, Xi Pan) propose une mise à jour
  en arbre parallèle par préfixes pour les hiérarchies profondes (vêtements, plantes), sans
  pré-calcul ; **aucun chiffre lu** **[source : résumé arXiv]**. Elle cite une présentation GDC 2024
  sur le skinning GPU à grande échelle de la végétation de Alan Wake 2 **[non vérifié : référence
  vue par un résumé ; talk non lu]**.
- **Format de la pose côté GPU (question Q-12)** : trois choix : matrice 3×4 (12 flottants, skinning
  le plus simple), quaternion plus translation plus échelle (8 flottants, mélange plus simple pour
  DQS), ou demi-flottants. GPU Gems 3 stocke trois texels par matrice **[source : GPU Gems 3,
  ch. 2]**. Choix : quaternion + translation + échelle en 32 bits pour l'évaluation, matrice 3×4 en
  sortie vers le skinning **[inférence ; à mesurer]**.
- **Frontière CPU/GPU (Q-2, Q-15)** : la physique, les sockets et le gameplay ont besoin d'une
  pose CPU ; le GPU n'a jamais le droit de renvoyer sa pose dans la même image (DEC-173). La seule
  frontière saine : **la pose CPU est la vérité des personnages qui comptent (classe A et héros)** ;
  le GPU évalue seulement ce qui est **cosmétique et sans retour** (foules, figurants, cheveux,
  vêtements) **[inférence]**.

**Recommandation (R7, suite).** Un seul chemin de skinning GPU en calcul, écrit une fois pour toutes les
passes, avec détection de pose inchangée, tampon persistant par plages, 8 influences, vecteurs de
mouvement issus de la pose précédente (T-RND-43), et le même chemin pour héros et foules.
Un **chemin CPU** écrit pour les serveurs sans GPU et les tests (DEC-142).

### 3.10 Foules animées

**Ce que c'est.** Des milliers de personnages animés, à petit prix par personnage.

**L'état de l'art.**
- **Textures d'animation** (« vertex animation textures », matrices d'os ou positions de sommets
  de chaque image de chaque clip, cuites dans une texture) : GPU Gems 3 (2007) : 9 547 personnages
  à environ 34 images par seconde sur un Intel Core 2 Duo à 2,93 GHz avec une NVIDIA GeForce 8800
  GTX à 1280 × 1024, 160 appels de dessin instanciés au lieu de 59 726 ; limites : 819 instances
  par tampon de constantes ; niveaux de détail à 20, 60, 100 **[source : GPU Gems 3, chapitre 2,
  « Animated Crowd Rendering »]**. **Matériel de 2007** : le chiffre ne vaut que comme preuve du
  principe, jamais comme cible. Pièges : un clip cuit ne se mélange pas et ne se module pas
  (arXiv 2505.06703) ; la mémoire des textures croît avec clips × images × os.
- **Assassin's Creed Unity** (2014) : jusqu'à 12 000 agents dont **120 animés** à la fois ;
  « recyclage de l'IA » par distance **[source : étude de rendu de foules, via recherche ;
  talk GDC 2015 non lu]**.
- **Évaluation GPU de séquences** (chemin foule du moteur le plus répandu, spec §13) : bien, mais sans machine d'état ni cinématique inverse (ANI-F12).
- **Mise à jour étalée, partage de pose, déphasage** : une foule qui marche **au pas** est un
  défaut connu (étude PNJ §3.8) ; le **partage de pose** (un chef, des suiveurs) est dans EX-18.

**Pour nous.** Une **échelle à quatre niveaux d'animation alignée sur les niveaux d'IA** (T-IA-1) :

| Niveau | Animation | Où | Coût visé |
|--------|-----------|----|-----------|
| 0 héros | graphe complet, motion matching, IK, visage | CPU en lots SIMD, peau GPU | de l'ordre de 100 µs CPU et quelques dizaines de µs GPU par personnage **[inférence ; à mesurer]** |
| 1 proche | graphe léger, 1 à 2 clips + inertialisation, pas d'IK sauf pieds | CPU SIMD, ou GPU | fraction du niveau 0 |
| 2 foule | un clip (ou deux) évalué sur GPU, phase déphasée, niveaux de détail d'os | GPU | nombre d'os réduit par la distance ; zéro CPU par personnage hors création |
| 3 lointain | rien (pose figée ou cachée) | — | zéro |

Le passage d'un niveau à l'autre se fait **sans saut** (inertialisation d'une pose vers l'autre) ; la
**phase** est tirée de la graine du PNJ (DEC-136) pour que la foule ne marche pas au pas et que
deux machines tirent la même. **Textures d'animation cuites** : seulement en repli sur matériel sans
calcul suffisant (très bas de gamme, mobile ancien) **[inférence ; DEC-142]**.

**Recommandation (R8).** Foules en évaluation GPU du **même format de clip** que les héros
(le clip est cuit en un format lisible par le GPU), quatre niveaux alignés sur l'IA, déphasage par
graine, niveaux de détail d'os, partage de pose, étalement des mises à jour ; le banc
`bench/animation-foule` du brief P6b sert de juge.

### 3.11 Reciblage entre squelettes

**Ce que c'est.** Faire jouer un clip fait pour un squelette sur un autre squelette (proportions
différentes).

**L'état de l'art.** Deux familles que notre spec a déjà vues (ANI-F15) : remappage par nom avec
correction de la pose de repos ; reciblage par **chaînes** (poses de reciblage, modes FK/IK par
chaîne, contraintes de pieds). La recherche ajoute **Skeleton-Aware Networks for Deep Motion
Retargeting** (Aberman et coll., SIGGRAPH 2020) : un réseau retargete sans exemples appariés, vers un
« squelette primal » commun ; **aucun code lié sur la page** **[source : résumé arXiv 2005.05732]**.
Un réseau n'est pas la voie par défaut : la variante analytique est sans donnée, déterministe, et
suffit **[inférence]**.

**Recommandation (R8, suite).** Un seul modèle de données de reciblage par chaînes (EX-12) avec trois
usages : à l'import (hors ligne), à l'exécution (CPU), pour la foule (le clip est recible au cook,
**pas** à l'exécution GPU). Le réseau appris, hors périmètre.

### 3.12 Rejeu et réseau : ce qui doit être identique entre machines (DEC-136)

**Ce que dit la décision.** Le serveur fait foi ; le client prédit et se corrige en revenant en
arrière puis en resimulant ; le calcul identique partout (`math.deterministic`) est une option du
projet, pas le défaut (DEC-136). `etude-multijoueur.md` classe « animation de pose » **hors de
la photo** du monde.

**Le problème que cette classification ne règle pas.** Dans un jeu de tir ou de combat, l'animation
**décide** des choses : où est le bras quand le coup part, quelle fenêtre d'attaque est ouverte,
où se trouve la tête au moment d'un tir rembobiné (le serveur rembobine les cibles à l'instant
que le tireur voyait, `etude-multijoueur.md` §109). Sans réponse à cette question, deux machines
voient une pose différente et se disputent un coup **[inférence]**.

**Ma proposition : deux classes.**

| Classe | Contenu | Où vit-elle | Identique entre machines ? |
|--------|---------|-------------|---------------------------|
| **A, autorité** | identifiant du clip et temps de lecture, état de la machine d'état, paramètres qui la pilotent, événements de gameplay (fenêtres d'attaque, pas qui font du bruit), mouvement issu de l'animation (« root motion »), os des boîtes de collision de combat | dans l'état répliqué ; dans la photo | oui, « même binaire, même machine » par défaut ; bit à bit seulement si le projet l'exige |
| **B, cosmétique** | cinématique inverse des pieds et du regard, motion matching appris, visage, cheveux, vêtements, foule GPU, ragdoll visuel, correctifs de déformation | local à chaque machine | non |

Conséquences **[inférence]** :
- L'état de classe A tient dans quelques valeurs par personnage (clip, temps, état, paramètres) :
  c'est ce que la photo sauve et ce que le retour en arrière restaure ; pas de pose complète.
- Les boîtes de collision de combat sont **échantillonnées sur le CPU en virgule fixe ou avec les
  maths déterministes de `t3dd_math`** à partir des clips (classe A), pas à partir de la pose finale
  de classe B.
- Le **motion matching** choisit un plus proche voisin : à égalité de coût, deux architectures
  peuvent choisir deux images différentes. S'il pilote l'autorité, on garde un chemin déterministe
  (arbre kd, départages par indice, calcul en `f32` sans FMA choisi par la machine, T-ECS-6) ; sinon
  il est de classe B. Un réseau en virgule flottante est toujours de classe B.
- Le **ragdoll** : l'autorité sur le résultat physique est celle de la physique de P5 (Jolt) ; le
  ragdoll actif est donc au plus de classe B tant que le solveur n'est pas identique (étude de
  physique : « même binaire, même machine »).
- **Rejeu** : il stocke les commandes (DEC-132) ; les poses de classe B se recalculent ; un test d'identité compare la classe A sur x86-64 et ARM64. **Serveur sans GPU** : classe A seule, sur CPU.

**Recommandation (R9).** Inscrire les deux classes dans le design
d'animation, nommer l'état de classe A comme composants prédits de l'ECS, et interdire à la classe B
de lire ou d'écrire l'état d'autorité autrement que par les événements de classe A.

### 3.13 Outils de débogage d'animation

**Ce que c'est.** Voir ce que fait l'animation : poses, poids, coûts, causes d'une transition.

**Ce qui se fait.** Un rembobinage d'animation existe dans le moteur le plus répandu (`etude-debug.md` §80) ; T-IA-10 prévoit trace et défilement pour l'IA ; O3DE affiche les coûts de traits du motion matching **[source : blog d'O3DE]**.

**Pour nous.** Les commandes minimales du brief P6b sont déjà bonnes (lister, jouer, forcer une
transition, lire un os). À ajouter **[inférence]** : trace par personnage (états, poids de clips,
coût en µs par étage), diagnostic du motion matching (coût de chaque trait, image choisie,
raison du saut), tampon circulaire de poses de classe A (rejeu), vue d'erreur de compression,
vue de glissement de pied, vue de niveau de détail d'animation. Chaque vue est une commande
(règle 3). **Recommandation (R10).** Outils de débogage d'animation inscrits dès le design (trace par personnage, diagnostic du motion matching, tampon de poses de classe A).

### 3.14 Moteurs et jeux : ce qui se fait ailleurs

Unreal (comparaison seulement) : codec ACL par défaut, inertialisation, motion matching, chemin foule GPU sans machine d'état, budget d'animation désactivé par défaut (spec §13, §15). O3DE : motion matching en nœud de graphe. Bevy : graphe intégré et graphe tiers. Unity et Godot : **non lus, non vérifié**. Assassin's Creed Unity : 12 000 agents dont 120 animés. For Honor : motion matching (titre de talk lu seulement).

## 4. Par plateforme

Rien n'est supposé de la machine ; chaque capacité se lit au démarrage (DEC-148).

| Plateforme | Ce qui compte pour l'animation | Chemin | Repli |
|------------|-------------------------------|--------|-------|
| **PC Windows, Linux (x86-64, AVX2 ou AVX-512)** | beaucoup de cœurs, GPU séparé (transfert), file de calcul asynchrone | évaluation CPU en lots SIMD larges ; skinning et foules sur GPU, tampons persistants par plages | niveau de CPU de base (T-BUILD-2), SIMD plus étroit |
| **PC avec plusieurs GPU** | un second GPU pour du calcul peu couplé | foules ou simulations de cheveux en calcul sur le second GPU (T-GPU-15), module éteint au départ | un seul GPU |
| **Apple (macOS, iOS), ARM64** | mémoire unifiée, GPU à tuiles, NEON ; ACL y est testé en continu | évaluation CPU NEON ; skinning et foules sur GPU, sans copie | — |
| **Consoles (Xbox, PlayStation)** | matériel fixe, noyaux et GPU connus ; aucun chiffre public | écrit comme le PC ; **conçu sans être mesuré** (DEC-142) | — |
| **Android** | mobile : chaleur, bande passante, GPU variables, ARM64 ou ARM ; Pixel 7 testé par ACL | mêmes chemins que le PC, niveaux de détail plus bas ; moins d'influences si le palier l'impose | foules par textures d'animation cuites si le calcul GPU manque |
| **Web (WebGPU, WASM)** | calcul oui ; SIMD WASM ; fils sous condition d'isolation **[non vérifié]** ; ACL y est testé avec et sans SIMD | évaluation CPU WASM (SIMD si présent) ; skinning GPU en calcul | CPU scalaire ; textures d'animation cuites |
| **Serveur sans GPU** | pas de rendu ; plusieurs milliers de personnages de classe A | classe A seule sur CPU, sans peau, sans visage | — |

Rien de ce tableau n'est mesuré chez nous : tout banc tourne sur la machine du moment (M2 Max),
et ce qu'elle n'exécute pas est « conçu sans être mesuré » jusqu'à une machine qui le mesure.

### 4.1 Table « capacité, chemin, repli » (DEC-142)

| Capacité lue au démarrage | Chemin | Repli (écrit, bloqué si le matériel manque) |
|---------------------------|--------|----------------------------------------------|
| Calcul GPU | évaluation de foule et skinning sur GPU | skinning sur CPU (serveurs, tests) ; textures d'animation cuites |
| File de calcul asynchrone ou priorité de file | travaux de fond du répartiteur (cheveux, foule lointaine) | tranches bornées dans la file de calcul (DEC-173) |
| Matrices coopératives | réseaux appris (Learned Motion Matching, déformeur) sur GPU | réseau sur CPU (SIMD) ; module éteint |
| Largeur SIMD (128, 256, 512 bits) | lots de 4, 8 ou 16 personnages | lot de 4 ; scalaire |
| Nombre de cœurs | créneaux d'animation par thread | 1 cœur : fréquence réduite agressive |
| Mémoire unifiée ou séparée | écriture directe ou copie par plages | copies étalées |
| GPU d'un seul fabricant (TensorRT) | audio vers visage de NVIDIA | visèmes cuits (défaut) |

### 4.2 Le répartiteur CPU/GPU (DEC-173) : quelles tâches ont les deux versions ?

| Tâche | Deux versions ? | Pourquoi | Condition |
|-------|-----------------|---------|-----------|
| Échantillonnage et mélange de clips d'une foule | **oui** | même donnée de clip ; parallèle sans branche | cosmétique (classe B), jamais relue dans la même image |
| Skinning | **oui** (GPU par défaut, CPU pour serveurs et tests) | EX-13, DEC-142 | le résultat CPU n'est pas bit à bit celui du GPU |
| Évaluation de morphs de visage | **oui** (calcul GPU, SIMD CPU) | poids creux ; surtout la fréquence | classe B |
| Recherche de motion matching | **oui, pour PNJ du niveau 1** | recherche exhaustive parallèle | retard d'une image toléré ; **pas** pour l'autorité |
| Réseau appris | **oui** (CPU `tract`, GPU) | selon matrices coopératives | classe B |
| Compression des clips, cuisson | **CPU** au cook ; GPU en travail de fond possible | une fois par contenu | sans importance pour l'image |
| Cinématique inverse, gameplay, sockets, pose de classe A | **CPU seulement** | dépend de la scène, doit être identique | DEC-173 |
| Ragdoll | **CPU** (solveur P5) | autorité | — |

## 5. Ce qui fera de nous les meilleurs, et ce qui reste un pari

**La combinaison.** (1) Un format de clip et de pose uniques de l'héros à la foule : c'est ce qui manque au moteur le plus répandu (ANI-F12) et ce qui rend le continuum possible. (2) Un coût borné : budget en ms, dégradation en niveaux avant tout ralentissement, pose inchangée gratuite. (3) Une autorité claire : classes A et B. (4) Aucun brevet, aucune donnée non commerciale, aucune dépendance MPL.

**Paris à mesurer** : codec à nous face à ACL ; recherche de motion matching à 120 Hz ; qualité de DQS par région ; 10 000 figurants GPU ; identité de la classe A entre x86-64 et ARM64 ; tout modèle appris.

## 6. Ce que les designs déjà écrits doivent prévoir dès maintenant

| Design | Section | À prévoir **[inférence]** |
|--------|---------|---------------------------|
| `docs/design/ecs.md` | colonnes et photo | une colonne « état de classe A » compacte (clip, temps, état, paramètres) ; aucune pose complète dans la photo ; la pose de classe B hors photo |
| `docs/design/frame.md` | pas fixe, rappel après délai | un créneau d'animation étalé (motion matching, IK) rappelé à 5-20 Hz ; interpolation de pose entre deux pas à 120 Hz |
| `docs/design/ordonnanceur.md` | tâches par lots, budget | tâche « lot de personnages » ; déclaration d'une version GPU (DEC-173) ; budget d'animation lu par la boucle |
| `docs/design/reglages.md`, `commandes.md`, `core.md`, `scene.md` | réglages, domaines, modules, fusion | tout réglage déclaré (fréquence de recherche, influences, tolérance du codec, budget) ; domaines `anim` et `trace` ; modules `animation`, `motion_matching`, `ik`, `face`, `anim_learned` (éteint), `crowd_anim` ; clips et graphes fusionnables |
| P2 (rhi, render-graph) | files et passes | file de calcul de fond à priorité ; tampons persistants par plages ; une passe « skinning » déclarée au graphe, pas de barrière à la main (D8) |
| P3 (visibility buffer) | positions précédentes | vecteurs de mouvement par os (T-RND-43) |

## 7. Où le reste se range dans le plan

Voir la section 9 : chaque changement y est rangé dans son chantier.

## 8. Les dix recommandations

| # | Recommandation | Chantier | Mesure |
|---|----------------|----------|--------|
| **R1** | Codec de clips à nous en Rust, erreur en distance de sommet, ACL (MIT) comme étalon de banc | P4, P6b | `prep-anim-codec` : rapport, erreur au 99e centile, µs par pose |
| **R2** | Évaluation par lots SoA en SIMD ; graphe compilé en tableaux ; inertialisation par défaut | P6b | `prep-anim-eval-lots`, `prep-anim-melange` |
| **R3** | Motion matching classique en module, recherche étalée à 5-20 Hz ; pas de variété de phases avant avis | P6b | `prep-mm-recherche` : µs par personnage, coût mémoire |
| **R4** | Modèles appris : modules éteints, après P8c ; données à nous ou CC BY ; jamais MotionBricks comme dépendance | P8c | `prep-anim-appris` (comparateur) |
| **R5** | Solveurs IK à nous, verrouillage d'orteil à contacts annotés au cook ; ragdoll actif par moteurs et blend par os, contrôle appris en pari | P5, P6b | `prep-anim-ik` ; `prep-physique-moteurs` (étude de physique) |
| **R6** | Visage : contrôles creux (FACS), correspondance ARKit/MediaPipe à l'import, visèmes cuits, audio vers visage en module éteint | P6b, P3d | `prep-face-morphs` |
| **R7** | Déformation : LBS + DQS par région + os correctifs, déformeur appris éteint ; un seul chemin de skinning GPU en calcul, tampon persistant, pose inchangée détectée, chemin CPU écrit | P2, P3, P6b | `prep-skin-qualite`, `prep-skin-gpu` |
| **R8** | Foules : évaluation GPU du même format que les héros, quatre niveaux alignés sur l'IA, déphasage par graine ; reciblage au cook | P6b, P6d | `bench/animation-foule` |
| **R9** | Classes A et B d'état d'animation ; test d'identité x86-64 / ARM64 | P1, P6b, P9 | `prep-anim-identite` |
| **R10** | Outils de débogage d'animation dès le design (trace, diagnostic du motion matching, tampon de poses de classe A) | P6b, P8 | commandes et test de rejeu |

La plus grave si on l'oublie est R9 : sans elle, le tir rembobiné peut diverger entre machines.

## 9. Changements proposés, chantier par chantier (une ligne chacun)

- **P1** : ajouter la colonne d'état d'animation de classe A et la tâche « lot de personnages » ; réglage
  et domaine `anim`.
- **P2** : file de calcul de fond et tampons persistants par plages.
- **P3 / P3c** : une passe de skinning pour toutes les passes ; vecteurs de mouvement par os.
- **P3d** : arrêter avec P6b l'interface de l'animation de l'œil et du visage.
- **P4** : cuire le codec, les os correctifs, les visèmes et les contacts de pied.
- **P5** : boîtes de combat animées déterministes ; requêtes de sol en lots ; interface de pose cible.
- **P6b** : design `animation.md` à trois étages (autorité, héros, foule) ; modules séparés.
- **P6d** : lier les quatre niveaux d'animation à T-IA-1 ; phase par graine.
- **P8 / P8c** : panneaux de coût et de motion matching ; modèles appris en modules éteints.
- **P9 / P9b** : répliquer la classe A ; foule par graine.
- **`docs/regles/03-techniques-de-pointe.md`** : ajouter, après décision, des lignes T-ANI-* et des
  lignes T-NON pour : variété de phases (US 12,403,400), jeux de données non commerciaux, dépendance
  à un portage MPL (`ozz-animation-rs`), MotionBricks comme dépendance, audio vers visage d'un seul
  fabricant comme chemin par défaut.

## 10. Bancs de préparation à écrire avant de choisir (machine de mesure du moment)

Un banc qui tourne ici ne prouve rien pour les autres plateformes : tout chiffre porte sa machine,
sa commande et son commit.

| Banc | Mesure |
|------|--------|
| `prep-anim-codec` | compression, erreur en distance de sommet, µs par pose, notre codec contre ACL (MIT) |
| `prep-anim-eval-lots` | µs par personnage de 1 à 1 000, 1 à N cœurs, SoA contre AoS, zéro allocation |
| `prep-anim-melange` | fondu double, inertialisation, dead blending : µs, pop, position des pieds |
| `prep-mm-recherche` | arbre kd, SIMD exhaustif, GPU ; base de 1 h à 30 Hz ; µs et mémoire |
| `prep-anim-ik` | µs par solveur ; glissement du pied en cm/s |
| `prep-skin-gpu`, `prep-skin-qualite` | ms GPU par million de sommets, LBS contre DQS, pose inchangée ; écart au maillage de référence en mm |
| `prep-face-morphs` | ms par visage à 50, 200, 800 morphs, GPU contre SIMD |
| `prep-foule-anim` | ms GPU par 1 000 puis 10 000 figurants ; contre une texture d'animation cuite |
| `prep-anim-identite` | état de classe A identique sur x86-64 et ARM64 ; départage du motion matching |
| `prep-anim-budget` | le budget en ms tient sous charge croissante, sans pic |

## 11. Questions pour le mainteneur (la recommandation en premier, DEC-088)

1. **Le codec de clips.** (a) **Recommandé : l'écrire en Rust à nous, ACL en étalon de banc.**
   (b) Lier ACL en C++ (frontière à autoriser, DEC-083). (c) Reprendre un portage tiers : écarté,
   MPL-2.0.
2. **Le motion matching.** (a) **Recommandé : module classique dans P6b pour les héros, sans variété
   de phases.** (b) Seulement un graphe d'états en P6b, le motion matching plus tard.
3. **Les modèles appris d'animation.** (a) **Recommandé : modules éteints, après P8c, sur nos données
   seulement.** (b) Jamais. (c) Dès P6b avec un modèle du commerce : non, licences et matériel.
4. **Les données de mouvement.** (a) **Recommandé : constituer une base de captures à nous (ou sous
   licence commerciale lue par un conseil) ; 100STYLE (CC BY 4.0) seulement pour prototyper.**
   (b) N'utiliser que des jeux ouverts : non, les meilleurs sont non commerciaux.
5. **Les brevets.** (a) **Recommandé : ajouter l'animation à la liste du conseil (DEC-172) : US
   12,403,400 (phases), les brevets de synchronisation des lèvres relevés, et tout brevet de
   déformation ou de foule à chercher.** (b) Ne pas les relire : risque.
6. **Les deux classes d'état d'animation (A et B).** (a) **Recommandé : oui, inscrites dès le design de
   P1 (colonne) et de P6b.** (b) Laisser tout l'animation hors photo : le tir rembobiné peut diverger.
7. **L'audio vers visage appris.** (a) **Recommandé : module facultatif éteint ; défaut = visèmes
   cuits.** (b) Défaut = Audio2Face de NVIDIA : écarté, un seul fabricant, licence propre.
8. **Les foules sur matériel faible.** (a) **Recommandé : évaluation GPU du format de clip, avec textures
   d'animation cuites en repli seulement.** (b) Textures cuites partout : plus simple, moins beau.

## 12. Ce qui n'est pas vérifié

- **Les revendications des brevets** : je n'ai lu que des résumés de l'office des brevets et de
  Google Patents ; **titulaires et statuts des brevets de synchronisation des lèvres**
  (US 12,154,204, 12,518,455, 11,887,238) ne sont pas lus. L'absence de brevet sur le Learned
  Motion Matching, le DQS et les foules par textures n'est pas prouvée.
- **Talks de GDC** (For Honor, Gears of War, Assassin's Creed Unity, Alan Wake 2) : GDC Vault demande une connexion ; titres connus, chiffres non lus.
- **FABRIK et CCD** : de mémoire. **CMU**, **MediaPipe**, **CAMDM** : licences non lues ou secondaires. **MotionBricks** : licences contradictoires, matériel non donné, non reproduit. **Unity, Godot** : aucune page lue.
- **Coût du motion matching** : un message de forum (matériel inconnu) et un FAQ tiers. **Déformeur appris, contrôle physique appris, lèvres apprises** : aucun chiffre de coût lu. **Limites de WebGPU** : non relues.
- **Chiffres d'ACL** : mesurés par l'auteur (Ryzen 2950X, Pixel 7, iPad Pro pour la page de performance ; plateforme non nommée pour 2018).
- **Aucun chiffre de cette étude n'est une mesure de notre moteur.** Les ordres de grandeur « de
  l'ordre de 100 µs par personnage » sont des inférences à valider par `prep-anim-eval-lots`.
- **Le texte de RigLogic et de ses licences** : non lu ; aucun emprunt prévu.

## 13. Sources principales

ACL : https://github.com/nfrechette/acl, https://nfrechette.github.io/2023/12/16/acl_v2.1.0/,
https://nfrechette.github.io/2018/09/08/acl_v1.1.0/ ; ozz-animation :
https://guillaumeblanc.github.io/ozz-animation/documentation ; caisses : API de crates.io
(`ozz-animation-rs`, `bevy_animation`, `bevy_animation_graph`, `tract-onnx`, `k`) ; brevet EA :
https://patents.google.com/patent/US12403400 ; Holden : https://theorangeduck.com/page/learned-motion-matching,
/dead-blending, /inverse-kinematics-foot-locking, /control-operators-interactive-character-animation ;
code et données : https://github.com/orangeduck/Motion-Matching,
https://github.com/ubisoft/ubisoft-laforge-animation-dataset, https://www.ianxmason.com/100style/,
https://github.com/sebastianstarke/AI4Animation, https://amass.is.tue.mpg.de/license.html ;
SuperTrack : page de Ubisoft La Forge ; MaskedMimic : https://arxiv.org/abs/2409.14393 ;
MotionBricks : https://arxiv.org/abs/2604.24833, https://nvlabs.github.io/motionbricks/,
https://www.i-scoop.eu/nvidia-motionbricks/, https://huggingface.co/datasets/bones-studio/seed ;
CAMDM : https://aiganimation.github.io/CAMDM/ ; visages : https://huggingface.co/nvidia/Audio2Face-3D-v3.0,
https://github.com/NVIDIA/Audio2Face-3D-SDK, https://github.com/DanielSWolf/rhubarb-lip-sync,
https://developers.google.com/edge/mediapipe/solutions/vision/face_landmarker ; déformation :
https://users.cs.utah.edu/~ladislav/dq/index.html, https://arxiv.org/abs/2105.02451 ; reciblage :
https://arxiv.org/abs/2005.05732 ; foules : https://developer.nvidia.com/gpugems/GPUGems3/gpugems3_ch02.html,
https://arxiv.org/abs/2505.06703 ; motion matching dans O3DE :
https://docs.o3de.org/blog/posts/blog-motionmatching/ ; coût mesuré (forum) :
https://forums.unrealengine.com/t/state-machine-vs-motion-matching-demo-performance-analysis-share/2721152
