# Étude R&D : la physique d'un jeu à 120 images par seconde — partie 2/6
Index : [etude-physique.md](002-etudes-etude-physique.md)

## 2. L'état de l'art, technique par technique

### 2.1 Les bibliothèques : qui existe, quelle licence, quel état

Voici l'état des lieux au 2026-11-18. « Licence admise » veut dire : présente dans la liste
blanche de `deny.toml`.

| Bibliothèque | Version, date | Licence | Langage | Licence admise ? | Remarque |
|---|---|---|---|:---:|---|
| Jolt Physics | 5.7.0, publiée le 2026-11-14 ; 5.6.0 le 2026-07-11 ; 5.5.0 le 2025-12-28 **[source : API publique de GitHub]** | MIT **[source : dépôt]** | C++ | oui | utilisée dans Horizon Forbidden West et Death Stranding 2 **[source : dépôt]** |
| Box3D | 0.1.0, 2026 (date exacte non lue) | MIT **[source : dépôt]** | C17 | oui | solveur Soft Step, détection continue, sommeil, « cross platform determinism », enregistrement et rejeu, contrôleur de personnage expérimental **[source : dépôt, article du 2026-07-06]** ; très jeune |
| Box2D | 3.2.0, publiée le 2026-10-19 ; 3.1.0 le 2025-04-20 **[source : API publique de GitHub]** | MIT **[non vérifié : de mémoire]** | C | oui | 2D seulement ; source des idées du solveur et des îlots |
| Rapier | 0.36.1, mise à jour le 2026-10-10 **[source : crates.io]** | Apache-2.0 **[source : crates.io]** | Rust | oui | 2D et 3D, versions `f64`, SIMD toujours actif, option `parallel` par `rayon` **[source : dépôt]** |
| Avian | 0.8.0, mise à jour le 2026-10-20 **[source : crates.io]** | MIT ou Apache-2.0 **[source : crates.io]** | Rust | oui | physique pour Bevy, XPBD, collision par Parry, `f32` ou `f64` ; le moteur de jeu Bevy n'est pas le nôtre **[source : dépôt]** |
| PhysX 5 | 5.9.1 (étiquette « 110.3-omni-and-physx-5.9.1 » du 2026-10-27) **[source : API publique de GitHub]** | BSD-3-Clause **[source : article CG Channel du 2025-04-22]** | C++ | oui | depuis 5.6, tout le code GPU est ouvert ; il tourne sur CUDA seulement ; en-têtes de 2026 : `Apache-2.0` (partie 6, 6.1) |
| Newton (avec MuJoCo Warp) | 1.x, projet de la Linux Foundation (annonce du 29 septembre) | Apache-2.0 **[source : Linux Journal]** | Python et Warp | oui, mais inutilisable chez nous | GPU NVIDIA, robotique ; macOS sur processeur seulement **[source : PyPI]** |
| MuJoCo | 3.9.x | Apache-2.0 **[non vérifié : de mémoire]** | C | oui | robotique ; MJX et « MuJoCo Warp » demandent CUDA **[source : documentation MuJoCo 3.3.6 et 3.9.0]** |
| Bepu | 2.4 puis 2.5 en préversion | Apache-2.0 **[non vérifié]** | C# | — | cité pour ses idées (arbres, sous-pas) ; ne se lie pas à du Rust sans passer par .NET |
| Havok | — | propriétaire | C++ | non | « 50 000 $ par titre » pour un budget sous 20 M$, selon la page de tarifs de Havok **[source : havok.com, date non lue]** ; **comparaison seulement**, DEC-134 |

**Ponts vers Rust pour Jolt.** Il existe `joltc-sys` et `rolt` (« bindings sûrs, ou presque »),
tous deux à la version `0.3.1+Jolt-5.0.0`, publiés le 2024-05-19 **[source : crates.io]**. Jolt
en est à 5.7 : ces ponts retardent de plus de deux ans et de plusieurs versions, dont 5.6 (gain
de vitesse, correction du déterminisme ARM64 et x64) et 5.7 (déterminisme toujours actif). La
licence de ces ponts n'était pas affichée par l'interface lue **[non vérifié]** (le tableau de
`04-stack-imposee.md` dit MIT ou Apache-2.0, sans date de contrôle). **[inférence]** : le brief
de P5 doit prévoir que l'on écrive nos propres liens vers une version récente de Jolt, dans la
crate-frontière, ou que l'on choisisse un moteur en Rust.

**Pour PhysX.** Les ponts Rust (`physx-sys`, `physx`) datent d'octobre 2023 **[source :
crates.io]** : plus vieux encore. PhysX est utilisable chez nous (BSD-3), mais pas en Rust sûr, et
son plus gros atout, le calcul sur carte graphique, ne marche que sur CUDA (2.8).

### 2.2 Les solveurs : comment le moteur règle les contacts et les liaisons

**Ce que c'est, en mots simples.** Quand deux objets se touchent ou qu'une charnière les lie,
le solveur calcule les forces qui les empêchent de se traverser. Il le fait en plusieurs
passages, car chaque contrainte change les autres. La famille dominante est la « Gauss-Seidel
projetée » : on règle les contraintes une par une, en boucle.

**Les variantes qui comptent.** Erin Catto a comparé huit solveurs dans son banc « Solver2D »
(février 2024) : PGS à la Baumgarte, PGS avec NGS (correction de position), PGS_NGS par blocs,
PGS_Soft, TGS_Sticky, TGS_Soft, TGS_NGS et XPBD **[source : box2d.org/posts/2024/02/solver2d/]**.
Son résultat : les petits pas de temps sont plus efficaces que des itérations en plus. Les
contraintes « molles » (un ressort amorti, réglé par une fréquence et un taux d'amortissement)
permettent de garder un solveur stable et très souple quand on fait des sous-pas. Il recommande
de borner l'impulsion cumulée plutôt que celle de chaque itération, et de stocker des
écarts de position plutôt que des positions absolues pour éviter les erreurs d'arrondi loin de
l'origine ; il l'a testé à plus de 30 km de l'origine **[source : même page]**. « Soft Step »
(ancien TGS_Soft) est le solveur de Box2D 3.0 (août 2024) : plus stable que la 2.4 pour les
grands rapports de masse, les longues chaînes et les grandes piles, un peu moins bon sur les
piles verticales de boîtes **[source : box2d.org/posts/2024/08/releasing-box2d-3.0]**. Box3D le
reprend **[source : dépôt de Box3D]**.

**Le papier derrière les sous-pas.** « Small Steps in Physics Simulation » (Macklin et autres,
NVIDIA et université de Copenhague, SCA 2019) étudie l'intégration implicite approchée avec de
petits pas **[source : bibliothèque numérique d'Eurographics]** ; un papier de Müller et autres
(SCA 2020) combine sous-pas et une seule itération par sous-pas et le juge compétitif avec des
solveurs globaux **[source : PDF de Matthias Müller]**. Les diapositives « Ten Minute Physics »
disent qu'un budget de temps fixe vaut mieux dépensé en sous-pas qu'en itérations **[source :
diapositives de Müller, résumé reçu ; non vérifié dans le texte complet]**.

**Jolt.** Jolt utilise un solveur d'impulsions séquentielles avec démarrage à chaud ; un pas peut
se couper en plusieurs « pas de collision » ; la documentation le dit stable à 60 Hz avec un seul
pas de collision ; les grands îlots sont découpés en groupes résolus en parallèle **[source :
documentation de Jolt]**. La version 5.6 apporte un nouveau modèle de frottement, environ 15 %
plus rapide et 40 % moins gourmand en mémoire sur le banc « pyramide », et jusqu'à 40 % de
vitesse en plus et 70 % de mémoire en moins selon la scène **[source : notes de version de Jolt]**.

**La relève : VBD et AVBD.** « Vertex Block Descent » (Chen, Liu, Yang, Yuksel ; SIGGRAPH 2024)
résout les corps élastiques sommet par sommet, parallèle, stable quel que soit le pas **[source :
publication Roblox, arXiv 2403.06321]**. « Augmented VBD » (Giles, Diaz, Yuksel ; SIGGRAPH 2025,
ACM TOG 44(4), article 90) l'étend aux corps rigides, aux liaisons et aux piles **[source :
page du projet à l'université de l'Utah]** ; la démonstration annonce « des millions d'objets en
temps réel » **[non vérifié : texte de démonstration, sans matériel ni durée]**. Une
réimplémentation WebGPU rapporte 10,4 ms pour une scène de 110 000 briques, contre 9,8 ms dans le
papier sur une RTX 4090 **[source : wiki de three-avbd ; chiffre de l'implémenteur, pas du papier]**.
Newton intègre AVBD dans son solveur `SolverVBD` **[source : documentation de Newton]**. **Mais :**
un brevet de Roblox couvre « un solveur primal à deux étapes » pour corps rigides
(US 12 412 328 B2, déposé le 2023-07-31, accordé le 2025-09-09, échéance estimée 2044)
**[source : Google Patents ; statut non juridique]** : voir 3.

**Ce qui ne convient pas.** XPBD pur est élégant mais Catto dit lui-même, dans le même banc, que
le comportement des ragdolls et des piles est moins bon et que la stabilité dépend de
l'attention portée aux arrondis **[source : Solver2D, lecture partielle]**. Avian, qui l'emploie
pour les corps rigides, n'a pas encore les moteurs d'articulations ni les articulations
réduites **[source : documentation d'Avian lue par recherche]**.

**Ce que prévoit notre brief.** P5 : « Jolt, un pas fixe, interpolation » ; l'état de l'art dit
que le choix du solveur (impulsions séquentielles chez Jolt, Soft Step chez Box2D et Box3D)
change peu l'interface mais beaucoup le coût par corps et la stabilité à 120 Hz. **L'écart :**
rien ne dit combien de sous-pas ni d'itérations par pas, ni comment les régler par îlot. À 120 Hz,
un pas fait 8,33 ms ; avec deux sous-pas, la physique tourne à 240 Hz effectifs **[inférence]**.

**Recommandation.** Un pas de physique par image à 120 Hz, un sous-pas par défaut, deux ou
quatre sous-pas **réglables par îlot** pour ce qui est difficile (ragdolls, chaînes, grands
rapports de masse, véhicules). Aucune itération ne se dépense sur un îlot calme. Mesure : le
banc de solveurs de 9.

### 2.3 La phase large : trouver vite les paires proches dans un très grand monde

**Ce que c'est.** Avant de tester finement deux formes, on trie rapidement celles dont les boîtes
englobantes se recouvrent. C'est la « phase large ».

**Ce qui se fait.** Jolt range les corps dans un arbre à quatre enfants par nœud (adapté au
calcul 4 en parallèle), avec **un arbre par couche** (au moins deux couches : statique et
dynamique) ; ajouter les corps un par un donne un arbre peu efficace, et la documentation conseille
d'ajouter par lots ou d'appeler `OptimizeBroadPhase` **[source : documentation de Jolt]**. Pour
le « grand monde figé » dont parle DEC-134 : un utilisateur a signalé qu'avec environ 10 000
colliders statiques et 2 000 balles à 50 Hz, Jolt dépassait 200 ms par pas, alors que PhysX 4,
PhysX 5 et Bepu tenaient de très gros nombres ; le mainteneur de Jolt a répondu que les corps
statiques doivent vivre dans un arbre qui change rarement, et que Horizon avait environ 100 000
colliders statiques actifs avec des mises à jour de quelques ms ; le rapporteur a clos l'affaire le
lendemain **[source : GitHub, JoltPhysics #1081, ouvert le 2024-04-29]**. Un autre utilisateur de
Rapier a signalé un désaccord entre clients en retour en arrière, parce qu'un espace de travail de
l'arbre (`BvhWorkspace`) n'était pas sauvegardé **[source : GitHub, Rapier #910, version 0.30.1 ;
résolution non vérifiée]**.

**Box2D.** Box2D v3 réécrit son arbre dynamique, sa gestion de paires, son découpage en îlots et sa
phase large en tâches parallèles **[source : box2d.org, 2024-08]**.

**L'écart avec notre brief.** Le brief ne parle pas de la phase large. La spec décrit le contrat
d'un moteur physique vu à travers le moteur physique de l'app de référence ; elle pose la question Q-6 (« qui possède l'accélérateur
de requêtes ? »).

**Recommandation.** **[inférence]** (a) Jamais un seul arbre pour tout : un arbre « statique » par
cellule du monde, construit en arrière-plan et publié d'un bloc quand il est prêt, plus un arbre
« dynamique » qui se met à jour chaque pas. Rien ne bloque une image. (b) Ajout et retrait par
**lots**, jamais corps par corps pendant une image : le chargement d'une cellule est une tâche.
(c) Les positions du monde sont en `f64` (DEC-154), mais la physique reçoit des coordonnées
**locales à la cellule** en `f32` : Jolt n'est précis que jusqu'à environ 5 km de l'origine en
`f32` et son mode double coûte 5 à 10 % **[source : documentation de Jolt]** ; les requêtes de
Jolt prennent déjà un décalage de base **[source : même page]**. Un décalage par cellule donne la
précision du `f64` sans payer le double partout. (d) Un banc « grand monde figé » avec 100 000,
puis 1 million de statiques, et un nombre de corps dynamiques croissant.

### 2.4 La phase étroite et les collisions continues

**Ce que c'est.** La phase étroite calcule le point, la normale et la profondeur d'un contact ;
les collisions « continues » évitent qu'un objet rapide traverse un mur mince entre deux pas.

**Ce qui se fait.** Jolt : mode `Discrete` par défaut ; `LinearCast` ajoute un lancer de forme après
le calcul de la nouvelle position ; si ça touche, le corps recule jusqu'au contact et y reste
jusqu'au pas suivant (« vol de temps ») ; les objets longs qui tournent vite peuvent encore passer
à travers **[source : documentation de Jolt]**. Box2D v3 combine **spéculatif** et **temps d'impact** :
plus de peau polygonale, pas de pause de temps, un solveur parallèle, et il empêche presque tout
passage dynamique contre statique ; les « balles » sont moins bien protégées contre les corps
dynamiques et cinématiques **[source : box2d.org, 2024-08]**. Comparaison de PhysX 4.1, Jolt 1.1.0
et Bullet 3.21 sur 484 formes tombant sur un maillage de 2 000 triangles : PhysX paie une pénalité
de détection continue plus forte aux nombres de fils élevés, Jolt et Bullet la paient très peu
(bureau i7-7700HK, 4 cœurs avec SMT, et instance AWS c6i.4xlarge à 8 processeurs, Ubuntu 20.04,
Clang 12 ; texte du 2022-01-22, mis à jour en mars 2023) **[source : « Jolt Physics Multicore
Scaling », J. Rouwé]**. C'est un banc d'un auteur de l'un des moteurs comparés, avec des versions
anciennes.

**À 120 Hz.** Le pas est deux fois plus court qu'à 60 Hz, donc la distance parcourue par pas est
divisée par deux **[inférence]** : l'objet qui avait tendance à passer à 60 Hz passe moins ; la
détection continue reste utile pour les projectiles et les objets minces.

**Recommandation.** Détection continue **par corps** (qualité de mouvement réglée par type), les
projectiles de jeu en lancers de rayon ou de formes dans le pas, la détection continue complète
pour les objets que le joueur peut jeter vite. Un banc « détection continue » à 60 et 120 Hz.

### 2.5 Le sommeil et les îlots : ne rien payer quand rien ne bouge (D16)

**Ce que c'est.** Un « îlot » est un groupe de corps qui se touchent ; s'ils sont tous au repos assez
longtemps, l'îlot s'endort et ne coûte plus rien.

**Ce qui se fait.** Box2D v3 garde des **îlots persistants** (fusion par union-find en série dès
qu'un contact apparaît, découpage différé, limité à un îlot par pas, sommeil toujours par îlot). Il
a choisi une fusion **en série** exprès : une version parallèle avec des opérations atomiques
rendrait l'ordre des contraintes non déterministe, ce qui nuit au démarrage à chaud ; les
changements de contacts sont enregistrés par fil dans des tableaux de bits, fusionnés sur le fil
principal. Mesure publiée : environ 0,69 ms (maximum 0,98) en moyenne avec l'ancien parcours en
profondeur, contre 0,01 ms (maximum 0,45) en îlots persistants, sur les scènes « pyramides » ;
« tumbler » : 0,43 contre 0,08 ms. Le matériel n'est pas donné dans l'extrait lu **[source :
box2d.org/posts/2023/10/simulation-islands/]**. Jolt : îlots, critères de repos réglables par
`mTimeBeforeSleep` et `mPointVelocitySleepThreshold` ; retirer un corps ne réveille pas ses voisins ;
écrire une vitesse directement sur le corps ne le réveille pas, il faut passer par l'interface
**[source : documentation de Jolt]**.

**L'écart avec notre brief.** P5 vise D16 (« les corps endormis ne coûtent rien ») mais ne dit pas
**comment** on garantit ce zéro : un moteur peut être à zéro pour le solveur et pas pour la copie
des poses, la liste des corps actifs ou la mise à jour de l'arbre dynamique.

**Recommandation.** Un corps endormi ne coûte rien à tous les étages : pas dans le solveur, pas dans
la copie vers l'ECS, pas dans la mise à jour de l'arbre dynamique (il y passe dans l'arbre
« rarement changé »). La liste des corps actifs est le **seul** chemin de copie vers l'ECS
(Jolt expose `GetActiveBodies` **[source : documentation de Jolt]**). Un test de zéro coût, comme
l'exige DEC-102 pour le zéro allocation. Mesure : C-5 « scène immobile ».

### 2.6 Le déterminisme et le retour en arrière (DEC-136, DEC-154, DEC-172)

**Ce que c'est.** Un calcul « déterministe » donne exactement le même résultat si on rejoue les
mêmes entrées. C'est ce qui permet de **revenir en arrière** (on garde une photo, on revient, on
rejoue avec la bonne entrée) et de ne répliquer que les entrées.

**Ce que disent les bibliothèques.**
- **Jolt 5.7.0** (2026-11-14) : `mDeterministicSimulation` est **retirée** ; la simulation est
  « toujours déterministe » **[source : notes de version]**. Condition : même binaire, appels
  dans le même ordre. L'option CMake `CROSS_PLATFORM_DETERMINISTIC` ajoute l'identité entre
  architectures pour environ 8 % de ralentissement ; elle a été vérifiée sur x86, ARM,
  RISC-V, PowerPC, LoongArch et WASM ; elle demande des maths précises, pas de contraction
  FMA, et les fonctions de tri, de tas, de hachage et de trigonométrie de Jolt **[source :
  documentation de Jolt]**. Jolt 5.6.0 corrige une rupture entre ARM64 et x64 en double
  précision ; 5.5.0 corrige une course dans les corps mous qui cassait le déterminisme ; 5.1.0
  rend le WASM identique à Windows et Linux **[source : notes de version, trouvées par
  recherche]**. Ne sont **pas** déterministes : les requêtes de phase large, l'ordre des
  rappels, l'ordre de `GetActiveBodies` **[source : documentation de Jolt]**.
- **Sauvegarde et restauration** : `SaveState` à chaque image, `RestoreState` pour revenir ;
  seules les données modifiées par la physique sont sauvées (positions, vitesses) ; ajouter ou
  retirer un corps ou une contrainte casse la restauration, il faut les refaire à la main ; un
  filtre évite de sauver les corps statiques et inactifs ; le client et le serveur doivent avoir
  le même ordre d'appels et les mêmes identifiants de corps (`CreateBodyWithID`) **[source :
  documentation de Jolt]**.
- **Rapier** : localement déterministe par défaut ; la fonction `enhanced-determinism` donne
  l'identité entre machines, mais ne se combine pas avec la SIMD de largeur 8 ; elle demande des
  flottants conformes IEEE 754-2008 et des sinus et cosinus de `nalgebra` pour les valeurs
  initiales **[source : rapier.rs/docs/user_guides/rust/determinism]**. Un plugin Godot a
  corrigé en v0.8.37 un défaut où cette fonction ne garantissait pas l'identité en 3D **[source :
  journal des changements du plugin, résumé de recherche]**. Les constructions officielles de
  Rapier pour Godot ont toujours la SIMD parallèle et l'identité entre plates-formes **[source :
  godot.rapier.rs, 2026-08-08]**.
- **Box3D** : « cross platform determinism », enregistrement et rejeu **[source : dépôt]** ; je n'ai
  trouvé aucune explication de la méthode ni de preuve **[non vérifié]**.
- **Bepu** : pas de promesse entre versions ; le déterminisme local dépend de l'ordre d'ajout et de
  retrait ; le mode déterministe multifil coûte des tris **[source : documentation de Bepu,
  résumé de recherche]**.

**Retour en arrière dans les jeux.** Glenn Fiedler distingue trois approches du réseau physique :
verrou déterministe (lockstep), interpolation de photos, synchronisation d'état ; sa démonstration
compresse la position d'un cube de 96 à 50 bits en quantifiant (18, 18 et 14 bits) **[source :
gafferongames.com, résumé tiers]**. Psyonix a bâti Rocket League sur Bullet à pas fixe de 120 Hz
**[source : résumé tiers du GDC 2018 « It IS Rocket Science! », Jared Cone ; je n'ai pas lu la
présentation, **non vérifié** pour tout détail de prédiction]**.

**Pour nous.** **[inférence]** Trois niveaux, qui se règlent :
1. *même binaire, même machine* (défaut, DEC-172) : sert au rejeu, aux tests et au solo ;
2. *identité entre architectures* (option du projet) : un hash d'état par pas, comparé en CI sur
   x86-64 et arm64 (T-ECS-6, B5 `prep-ecs-xarch`) ; Jolt le propose pour environ 8 %
   (source ci-dessus), à confirmer chez nous ;
3. *retour en arrière* : restauration complète d'un état qui ne dépend **d'aucune structure
   interne non sauvegardée**. La leçon de Rapier #910 : si l'arbre de la phase large garde un
   compteur d'optimisation hors de la photo, deux clients divergent. À prévoir : soit la photo
   contient tout, soit l'arbre est reconstruit de façon canonique à la restauration.

**Un retour en arrière peu coûteux.** Le personnage cinématique (2.9) n'a pas de corps rigide : sa
photo est de quelques valeurs. Les objets lourds hors de la zone du joueur ne reviennent pas en
arrière : on ne resimule que **les îlots touchés par une correction** (c'est le contrat de la
spec, Flux E, vu chez le moteur physique de l'app de référence). **[inférence]** À 120 Hz, resimuler 6 pas (50 ms de latence) coûte
6 fois un pas : il faut donc un pas de resimulation bon marché, un budget par image et un repli
visible quand on le dépasse (lissage de l'erreur plutôt qu'une resimulation complète).

### 2.7 Le parallélisme sur beaucoup de cœurs

**Ce que mesure Jolt (bureau et nuage, 2022-2023).** Sur la scène « 16 piles de 10 ragdolls
(3 680 corps) avec moteurs actifs », Jolt va **4,9 fois** plus vite à 8 fils qu'à 1, et 5,7 fois à
16 fils (SMT) sur une instance AWS c6i.4xlarge (Xeon de 3e génération, 8 processeurs avec SMT).
Sur 32 processeurs (c6i.16xlarge, Xeon Platinum 8375C), le gain plafonne vers 16 cœurs puis
**baisse** : « le bus mémoire devient un goulot et les opérations sans verrou du cache de contacts
dominent ». Sur un AMD EPYC de 3e génération, à 8 fils, une machine de 32 processeurs (4 groupes
de cœurs, ou CCX) est **27 % plus lente** que la même à 8 processeurs (1 CCX), parce que Jolt n'est
pas conscient des CCX ; le remède conseillé est de limiter l'affinité à quelques CCX **[source :
« Jolt Physics Multicore Scaling », texte du 2022-01-22, mis à jour le 2023-03-10]**. Sur la scène
convexe contre maillage, à 8 processeurs, Jolt 1.1.0 dépasse PhysX 4.1 à partir de 8 fils : PhysX
plafonne vers 6-7 cœurs puis recule ; mais PhysX **limite le nombre de fils selon la taille de la
scène** (mise à jour du 2022-11-13) **[source : même texte]**. **Ce banc date de 2022 et d'une scène
modeste** : ni PhysX 5.9 ni Jolt 5.7 n'y figurent.

**Box2D v3 :** coloration de graphe (des contraintes qui ne partagent aucun corps se résolvent en
même temps), planificateur de tâches enkiTS, solveur en AVX2 ; l'état d'un corps 2D tient en
32 octets ; « il passe bien à l'échelle quand les cœurs partagent un cache L2/L3 » **[source :
box2d.org, 2024-08]**. La version 3.2 (2026-10-19) ajoute un système de tâches natif utilisé quand
aucune fonction de tâche n'est fournie, ce qui montre que **des fonctions de tâche peuvent être
branchées** **[source : notes de version 3.2, résumé]**.

**Rapier :** l'option `parallel` multi-threade tout le pas par `rayon` ; sur processeurs hybrides,
`set_dedicated_thread_pool(None)` limite le pas aux cœurs performants **[source : dépôt]**. L'auteur
du plugin Godot note que l'option `experimental-threads` coûtait 7 à 51 % selon la scène, donc elle
n'est plus activée **[source : godot.rapier.rs, 2026-08-08]**. **Pour nous**, `rayon` crée son propre
groupe de fils : D2 l'interdit ; il faudrait brancher Rapier sur notre ordonnanceur **[inférence]**.

**Bancs de scène complète publiés.** Le banc du plugin Rapier pour Godot (2026-08-08, **matériel
non indiqué**), versions Rapier 0.35, Jolt 5.5.0 et Box3D 0.1 (godot-box3d 0.2.4), mesure le temps par
pas et le nombre de cœurs utilisés :

| Scène 3D | Rapier 0.35 | Jolt 5.5.0 | Box3D 0.1 |
|---|---|---|---|
| Requêtes en rafale | 5,9 ms (1,0 cœur) | 26,4 ms (1,1) | 6,7 ms (1,1) |
| Pyramide | 14,6 ms (2,8) | 26,9 ms (4,7) | 13,5 ms (2,7) |
| Tas de formes mixtes | 11,3 ms (2,1) | 13,7 ms (3,6) | 9,7 ms (2,4) |
| Grille de liaisons | 8,9 ms (1,7) | jamais terminée | 10,3 ms (1,8), instable |
| Coup de massue | 19,1 ms (2,8) | 12,1 ms (5,0) | 9,6 ms (2,9) |

**Ce que ce banc prouve et ne prouve pas** **[inférence]** : il est publié par l'auteur de l'un des
trois moteurs (l'auteur le dit lui-même : « Rapier est le seul à rester stable sur toutes les
scènes ») ; il passe par l'intégration de Godot, qui ajoute son propre travail (les « requêtes en
rafale » de Jolt à 26 ms le suggèrent) ; ni les nombres de corps ni le matériel ne sont donnés ; il
ne contient ni empilement stable de longue durée, ni ragdolls, ni scaling de 1 à N cœurs. Il
suffit pour dire que **le favori Jolt n'est pas un vainqueur évident** sur ces scènes, que Rapier
et Box3D sont dans la course, et que Jolt n'a pas fini la grille de liaisons de ce banc. Le banc de
préparation de DEC-134 doit reprendre ces scènes avec **notre** intégration, **notre** matériel de
mesure et les chiffres de cœurs.

**Pour 120 Hz.** **[inférence]** Les chiffres ci-dessus sont des temps par pas à 60 Hz ou moins ;
tenir 120 Hz ne laisse que 8,33 ms pour tout ; il faut viser un budget de physique de quelques
millisecondes de temps mur et le tenir par des **réglages qui dégradent doucement** (sous-pas,
itérations, détection continue, distance de simulation, ragdolls en niveaux de détail) plutôt
que par un seul grand pas qui s'effondre. Au-delà de 16 cœurs, **plusieurs mondes ou cellules en
parallèle** (chacun avec son état séparé) montent plus haut qu'un seul grand monde, puisque
le plafond de Jolt vient du cache de contacts partagé et du bus mémoire **[inférence]**.

### 2.8 Le calcul sur carte graphique

**Ce qui existe.**
- **PhysX** : depuis la 5.6, tout le code GPU est ouvert, en BSD-3, **plus de binaires GPU** ;
  « plus de 500 noyaux » CUDA : corps rigides, fluides, déformables **[source : CG Channel,
  2025-04-22 ; guide de migration 5.5 vers 5.6]**. CUDA seulement : donc Windows et Linux avec une
  carte NVIDIA. Chez nous, **un chemin qui manque de matériel** (DEC-142).
- **Jolt 5.6** (2026-07-11) : une interface pour des shaders de calcul avec les trois mises en
  œuvre DX12, Vulkan et **Metal** ; elle ne sert pour l'instant qu'aux **cheveux** (par brins, à
  base de tiges de Cosserat, « en cours ») **[source : notes de version]**.
- **MuJoCo Warp et Newton** : CUDA, robotique ; MJX atteint environ 2,67 millions de pas par seconde
  pour un humanoïde dans la configuration par défaut de la documentation 3.9.0 (matériel de la page
  non relu) **[source : documentation de MuJoCo 3.9.0]** ; **robotique en masse, pas un jeu**.
- **Rigide sur GPU** : un brevet de NVIDIA parle de 5 à 6 ms pour 20 000 corps rigides, jusqu'à six
  fois la vitesse d'un processeur multicœur haut de gamme en PhysX logiciel ; **à lire avec la
  méfiance due à un texte de brevet** **[source : US 10 614 541 B2]**.
- **AVBD** sur GPU : voir 2.2.

**Le piège.** Lire le résultat depuis la carte graphique coûte de la latence : une issue d'un
projet web le note, « la latence de lecture peut annuler le gain si la réponse n'est pas aussi
sur le GPU » **[source : issue melonJS #1402 ; opinion d'un utilisateur]**. Or la physique de jeu
(les corps qui touchent le joueur, les projectiles, les requêtes de l'IA) **doit** revenir au
processeur chaque pas.

**Recommandation.** **[inférence]** *La physique de jeu reste sur processeur*, pour les raisons
suivantes : requêtes, événements et personnage ont besoin du résultat ; le déterminisme et le
retour en arrière coûtent plus cher sur GPU ; toutes les plates-formes n'ont pas un GPU de calcul
libre. *Le GPU sert à la physique « d'effets »* : débris visuels, tissu, cheveux, fluides en
particules, feuillage, foule d'ambiance, qui **ne reviennent pas** au processeur. Chaque effet a
**ses deux chemins** (DEC-142) : un chemin GPU quand la carte l'offre, un chemin processeur à
budget réduit sinon, et l'état affiché dit lequel tourne. Voir la table de 4.

### 2.9 Le contrôleur de personnage cinématique

**Ce que c'est.** Un personnage qui marche ne se pilote pas comme une caisse : il glisse le long des
murs, monte des escaliers, suit une plate-forme mobile, reste collé au sol sur une pente. On
utilise une capsule déplacée à la main avec des requêtes, pas un corps rigide.

**Ce qui se fait.**
- **Jolt `CharacterVirtual`** : n'utilise que des requêtes de collision (`NarrowPhaseQuery`) ;
  glisse sur les murs, plates-formes mobiles, pentes raides, escaliers et collage au sol
  (`ExtendedUpdate`) ; plusieurs instances se mettent à jour **en parallèle** ; il agit sur les
  autres corps par des impulsions, ce qui peut produire des artefacts d'ordre de mise à jour (un
  personnage qui flotte au-dessus d'un ascenseur qui descend) **[source : documentation de Jolt]**.
  La version 5.7 corrige des assertions de `WalkStairs` et de `StickToFloor` **[source : notes de
  version]**.
- **Box3D** : une capsule hors de la simulation, pilotée par le code : un lancer (`CastMover`) trouve
  la fraction de déplacement possible, un recouvrement (`CollideMover`) rassemble les plans de
  contact, `SolvePlanes` calcule le déplacement le plus proche de la cible qui respecte tous les
  plans, avec une limite de poussée réglable (rigide à très souple pour pousser des portes), puis
  `ClipVector` retire la vitesse vers les surfaces ; expérimental ; escaliers non traités sur cette
  page ; « coût et exécution en lots non discutés » **[source : box2d.org/documentation3d/md_character.html]**.
  Box2D 3.2 ajoute un contrôleur dynamique **[source : résultats de recherche]**.
- **Rapier** : un contrôleur « se déplacer et glisser » avec montée de marches facultative
  (`autostep`), plates-formes mobiles, mais les plates-formes qui tournent sont mal gérées dans
  l'exemple 2D **[source : rapier.rs/docs/user_guides/rust/character_controller]**.

**Pour nous, et pour les PNJ (DEC-170).** **[inférence]** Un contrôleur à nous, **écrit en Rust**
sur la couche de requêtes (lancer de forme, recouvrement), avec la résolution de plans publiée par
Catto : elle est courte, indépendante du moteur de corps rigides, et se **groupe** : mille PNJ =
mille lancers de capsule en un lot parallèle, sans corps rigides. L'état est minuscule (position,
vitesse, sol), ce qui rend le retour en arrière presque gratuit pour le joueur, et la foule
« répliquée par graine » (DEC-172) se resimule sans photo lourde. Il manque seulement ce que
Jolt traite bien et que l'on doit à son tour traiter : l'ordre de mise à jour avec les plates-formes
mobiles (on met d'abord à jour les plates-formes cinématiques, puis les personnages), la poussée
des corps dynamiques par impulsion bornée, et un mode « léger » pour la foule (sans escaliers, sans
plates-formes, un lancer par pas). Mesure : banc « personnages » (N capsules par ms).

### 2.10 Les véhicules : roues, suspension, pneus

**Ce qui se fait.** Jolt propose les véhicules à roues, à chenilles et les motos : une
`VehicleConstraint` ajoute des roues virtuelles à un corps **[source : documentation de Jolt ;
détails non lus]**. PhysX 5.1 a refondu ses véhicules en composants modulaires : chaque ligne de
suspension porte une masse suspendue, avec sa roue et son pneu ; la force de suspension donne la
charge du pneu ; les forces des pneus et des suspensions s'additionnent sur le corps rigide du
véhicule ; si la course de suspension fait quitter le sol à la roue, le frottement du pneu tombe à
zéro ; les anciens composants sont marqués pour retrait **[source : documentation PhysX 5.x
« Vehicles », résultats de recherche]**. Les pratiques courantes des communautés : « roues à lancer
de rayon » (Bullet, Unity, Rapier) contre « roues simulées par des corps rigides et des liaisons » ;
les premières sont moins chères et plus faciles à régler, les secondes sont jugées fragiles ; les
rayons ratent les marches et les bosses, une sphère est recommandée pour les roues physiques
**[source : synthèse de forums, qualité variable]**. Le modèle de pneu courant dans les jeux est
une courbe de glissement du type « formule magique » (Pacejka) **[non vérifié : de mémoire, non lu
cette fois]**.

**Pour nous.** **[inférence]** Un module « véhicule » : un corps rigide pour le châssis, une roue =
un **lancer de forme** (pas un rayon) pour mieux suivre bosses et bords, une suspension à ressort,
un pneu à courbe de glissement avec frottement latéral et longitudinal séparés, une chaîne de
transmission (moteur, embrayage, différentiel). Il se calcule en **sous-pas** : un véhicule rapide
sur un pas de 8,33 ms a besoin de plus de pas pour le ressort et le pneu ; les sous-pas se règlent
par véhicule et un véhicule non piloté, loin, s'endort. Les roues lancent leurs formes dans le
**lot de requêtes** (2.15) pour ne pas bloquer un fil. Pour le multijoueur, l'état d'un véhicule est
petit (corps, régime moteur, roues), donc facile à photographier. La route à lire : l'étude
d'animation (roues, pilote) et celle du monde ouvert (matière de la route). Mesure : banc
« véhicules » (stabilité à haute vitesse, grands rapports de masse chargement-châssis, temps par
véhicule).

### 2.11 La destruction

**Ce qui se fait.** Deux familles. **Préfracturée** : on découpe l'objet à l'avance en morceaux, on
garde un « graphe de support » (qui tient qui) et on casse en cascade à l'impact. NVIDIA Blast est
de ce type : sa documentation actuelle dit « conçue pour la destruction préfracturée de corps
rigides, les versions futures pourraient gérer la fracture à l'exécution » **[source : documentation
Omniverse de Blast]** ; son code a été promis ouvert avec PhysX 5.1 **[source : CG Channel,
2022-11-09]** ; sa licence exacte n'est **pas** confirmée par ce que j'ai lu **[non vérifié]**.
**Dynamique** : « Real Time Dynamic Fracture with Volumetric Approximate Convex Decompositions »
(Müller, Chentanez, Kim ; SIGGRAPH 2013, ACM TOG 32(4)) découpe à l'exécution selon des motifs
d'impact, avec fracture partielle ; une arène romaine d'un million de sommets et 500 000 faces tourne
à plus de 30 images par seconde avec la simulation rigide (matériel non relu, 2013)
**[source : article, résumé de recherche]**. Unigine propose des « corps de fracture »
(tranchage, craquelure, éclatement) **[source : documentation d'Unigine]**. **Teardown** (Tuxedo Labs)
fait autrement : un moteur à voxels sur mesure, des objets en volumes réguliers (un octet par voxel),
et un multijoueur qui synchronise les **événements** (un marteau qui frappe) et non l'état du monde
**[source : interviews 80.lv et blog de Wittens ; la partie multijoueur vient d'une seule source
secondaire, **non vérifié**]**. Aucun brevet de fracture n'est ressorti de ma recherche **[non
vérifié : une recherche dans une vraie base de brevets reste à faire, 3]**.

**Ce qu'on peut conclure.** **[inférence]** La meilleure combinaison actuelle pour un jeu à 120 Hz
est : (1) **préfracturée** pour les grands décors, avec un graphe de support construit à la
cuisson (P4) ; (2) **fracture à l'exécution limitée** (motifs de Voronoi, plans de découpe) pour les
objets simples ; (3) des **débris** qui sont des corps légers à **durée de vie et budget** : au-delà
du budget, les plus petits passent en effet visuel sans collision (particules, GPU) ; (4) en
multijoueur, **événements de dégâts + graine** : le serveur décide qui casse quoi, les clients
reconstruisent les morceaux de façon déterministe à partir de la graine. Un banc de préparation
« destruction » (morceaux par ms ; coût d'un mur de 1 000 morceaux qui s'effondre) décide.
La partie visuelle (poussière, éclats) revient à `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` (à lancer).

### 2.12 Tissu, corps mous, cordes

**Ce qui se fait.** Jolt a des corps mous : contraintes d'arête, de flexion dihédrale, de tiges de
Cosserat, de volume (tétraèdres), liens, pression ; collision avec les corps rigides ; **limites
affichées** : pas de collision mou contre mou, la vitesse est stockée par particule (donc
`AddImpulse` ne fait rien), **la flottaison n'est pas mise en œuvre**, les liaisons ne s'appliquent
pas aux corps mous (on fixe une particule par une masse inverse nulle) ; l'habillage sur un
squelette demande d'appeler `SkinVertices` à chaque pas **[source : documentation de Jolt]**. Les
solveurs de la famille « position » (XPBD) et VBD sont ceux de Newton (XPBD, VBD, Featherstone,
Euler) **[source : Linux Journal et documentation Newton]**. VBD vise le calcul parallèle et reste
stable à tout pas ; il vient de Roblox et de l'université de l'Utah **[source : publication Roblox]**.
Un banc amateur de tissu XPBD tient 63 001 particules à 7,4 ms de pas moyen sur un portable RTX
4060, avec le solveur de contraintes pour goulot **[source : projet GitHub XPBD-Cloth ; chiffre
anecdotique]**. Le cadre « Unified Particle Physics » (Macklin et autres, 2014) fait tout en
particules : fluides, tissu, corps rigides **[source : titre de l'article, résumé de recherche]**.

**Pour nous.** **[inférence]** (a) **Tissu et cheveux d'apparence** : sur GPU quand on peut (VBD ou
XPBD), sur processeur à petit budget sinon ; **sans retour** vers la physique de jeu. (b)
**Cordes, chaînes, câbles qui comptent pour le jeu** : tiges de Cosserat (comme Jolt) ou chaîne de
corps rigides à liaisons, dans le même solveur que les corps rigides, parce qu'un joueur peut s'y
accrocher ; (c) **corps mous de gameplay** (gelée, ballon) : modèle de pression et de volume ;
rare, au choix du projet. Le tissu et les cheveux se rangent à P6 (animation et effets), pas à
P5 ; mais P5 fixe le **contrat** : un tissu lit les formes de collision par un lot de requêtes et
n'écrit rien dans la physique de jeu.

### 2.13 Les fluides et la flottaison

**Ce qui se fait.** Jolt annonce « la flottaison dans l'eau » parmi ses fonctions (corps rigides)
**[source : dépôt de Jolt]**, mais pas pour les corps mous **[source : documentation]**. Les
fluides en particules (PBF, SPH, MPM) sont des méthodes de GPU ; le cadre unifié de 2014 les
rattache aux autres particules ; Isaac de NVIDIA emploie un système de particules « position » pour
fluides, milieux granulaires et tissu **[source : résultats de recherche]**. Je n'ai pas trouvé de
chiffre fiable de PBF contre SPH ou MPM à grande échelle **[non vérifié]**.

**Pour nous.** **[inférence]** La flottaison est une **requête** : on échantillonne la hauteur de
l'eau (module d'eau de P6, `etude-monde-ouvert.md`) sous quelques points du corps, et on applique
force d'Archimède et traînée ; coût proportionnel au nombre de corps dans l'eau, rien pour les
autres. Les fluides en particules sont des **effets GPU** (2.8), jamais de la physique de jeu ;
un jeu qui veut de l'eau qui pousse des objets passe par la flottaison et des courants dans un
champ de vitesses, pas par des particules qui reviennent au processeur.

