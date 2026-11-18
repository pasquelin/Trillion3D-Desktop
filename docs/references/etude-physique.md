# Étude R&D : la physique d'un jeu à 120 images par seconde

> **Date : 2026-11-18.** Étude de recherche et développement (DEC-150, vague 3), faite sur
> internet. Elle nourrit la spec `docs/specs/physique.md` et le chantier P5. Elle ne contient ni
> design, ni spec, ni code. Chaque affirmation porte une marque : **[source]** (page,
> présentation ou publication nommée, avec sa date quand je l'ai), **[inférence]** (mon
> raisonnement pour notre moteur) ou **[non vérifié]** (vu dans un résumé, de mémoire, ou page
> illisible). Aucun chiffre n'est une mesure de notre moteur : ce sont des chiffres publiés par
> d'autres, avec leur matériel quand il est connu.
>
> **Comment la recherche s'est faite.** Une quarantaine de recherches web et de lectures de
> pages sont passées (brevets d'abord : solveurs, destruction, véhicules, tissu), plus la
> lecture directe de pages connues : les notes de version de Jolt, la page de Box3D, les
> interfaces publiques de crates.io et de GitHub (versions, dates), le PDF de mise à l'échelle
> de Jolt, des pages de Google Patents. L'outil n'a refusé aucune recherche. Les pages de
> certains blogs (Box2D, 2023 et 2024) n'ont été lues qu'en partie ; une page de bancs de
> Box2D n'existe plus (erreur 404). Aucune requête ne contenait le nom du mainteneur ni du
> projet.

## 1. Ce qui est décidé, et la question que l'étude tranche

**Décidé.** Le monde d'un nouveau jeu avance 120 fois par seconde (`docs/design/frame.md`,
DEC-116) : à 120 images par seconde, une image dure 8,33 ms, et la physique en prend une
part **[inférence]**. La machine du mainteneur n'est pas une référence (DEC-148) ; aucune
fonction n'est absente, un chemin qui manque de matériel est écrit et bloqué, visible
(DEC-142). Tout est multijoueur par défaut : un serveur fait foi, le client prédit puis revient
en arrière et resimule (DEC-136) ; le calcul identique sur toutes les machines reste une option
(`math.deterministic`), pas le défaut, et DEC-172 retient « même binaire, même machine » par
défaut. Les positions du monde sont en `f64` ordinaire, avec les seules maths de `t3dd_math`
dans les systèmes prédits (DEC-154, T-ECS-6). Les PNJ arrivent en P6d (DEC-170) et demandent des
requêtes de scène en lots et un contrôleur léger (T-IA-7). Un ragdoll actif à nous est prévu en
P6b (DEC-133, DEC-134). Le choix de P5 : Jolt, branché sur notre ordonnanceur, mesuré d'abord
contre PhysX 5 et Rapier (DEC-134). Les licences sont permissives seulement : MIT, Apache-2.0,
BSD-2/3, ISC, Zlib, BSL-1.0, CC0, Unicode (`deny.toml`, DEC-061). Tout ce qui est écrit en C ou
C++ demande une crate-frontière autorisée à la main (DEC-042, DEC-083, DEC-086).

**La question de cette étude.** Quelle est la meilleure solution connue pour tenir 120 images
par seconde avec des mondes très physiques et crédibles, sur toutes les machines, et que doit
changer le brief de P5 (et ceux qui l'entourent) pour l'atteindre ? Elle porte sur : les
solveurs, la détection de collision, le déterminisme et le retour en arrière, le parallélisme
(processeur et carte graphique), le personnage, les véhicules, la destruction, le tissu et les
corps mous, les fluides, le ragdoll, les requêtes en lots et le débogage.

**Un fait nouveau pour le banc de P5.** Le brief compare Jolt, PhysX 5 et Rapier. Il manque un
concurrent qui existe depuis juillet 2026 : **Box3D**, le moteur 3D d'Erin Catto (l'auteur de
Box2D), licence MIT, C17, solveur « Soft Step », annoncé avec le déterminisme entre
plates-formes **[source : dépôt de Box3D et article de GameFromScratch du 2026-07-06]** (voir 2.1).
Je propose de l'ajouter au banc.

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
| PhysX 5 | 5.9.1 (étiquette « 110.3-omni-and-physx-5.9.1 » du 2026-10-27) **[source : API publique de GitHub]** | BSD-3-Clause **[source : article CG Channel du 2025-04-22]** | C++ | oui | depuis 5.6, tout le code GPU est ouvert ; il tourne sur CUDA seulement |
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
d'un moteur physique vu à travers Chaos ; elle pose la question Q-6 (« qui possède l'accélérateur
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
spec, Flux E, vu chez Chaos). **[inférence]** À 120 Hz, resimuler 6 pas (50 ms de latence) coûte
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
La partie visuelle (poussière, éclats) revient à `etude-effets-visuels.md` (à lancer).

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
rare, au choix du projet. Le tissu et les cheveux se rangent à P6b (animation et effets), pas à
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
l'eau (module d'eau de P6c, `etude-monde-ouvert.md`) sous quelques points du corps, et on applique
force d'Archimède et traînée ; coût proportionnel au nombre de corps dans l'eau, rien pour les
autres. Les fluides en particules sont des **effets GPU** (2.8), jamais de la physique de jeu ;
un jeu qui veut de l'eau qui pousse des objets passe par la flottaison et des courants dans un
champ de vitesses, pas par des particules qui reviennent au processeur.

### 2.14 Ragdolls et raccord avec l'animation

**Ce qui se fait.** Jolt propose des ragdolls animés avec « clés dures » (corps cinématiques),
« clés molles » (vitesses sur des corps dynamiques), des moteurs qui tirent la pose, une
correspondance entre squelettes de détail différent, et un filtre de groupes de collision **[source :
dépôt et documentation de Jolt]**. Le banc d'échelle de Jolt est justement fait de ragdolls (3 680
corps avec moteurs actifs). En recherche, le contrôle physique de personnage par apprentissage :
DeepMimic (2018), DReCon (Bergamin et Clavet, 2019 : contrôleur cinématique plus politique
apprise de retour), SuperTrack (Ubisoft La Forge, 2021 : modèle du monde appris), MaskedMimic
(2024), « HIL » (Peng et autres, 2026) **[source : résultats de recherche ; je n'ai pas lu ces
papiers : non vérifié pour leurs chiffres]**.

**Pour nous.** **[inférence]** Le ragdoll actif de DEC-133 se bâtit sur ce que le solveur doit
déjà offrir : des **moteurs à ressort amorti** (réglage fréquence et amortissement, comme les
contraintes molles de 2.2), des sous-pas par îlot, des limites d'articulation stables et un sommeil
par îlot. Chose à prévoir dans P5 pour que P6b réussisse : (a) une interface « pose cible par
articulation » qui ne passe pas par une copie par os et par image ; (b) des **niveaux de détail**
de ragdoll (squelette réduit loin du joueur, comme la correspondance de squelettes de Jolt) ; (c)
une limite de budget de ragdolls actifs (les autres se figent ou s'endorment). Les approches
apprises (DReCon, SuperTrack) sont un pari : elles demandent un chantier d'inférence que le plan
n'a pas ; on ne les met pas au chemin critique.

### 2.15 Les requêtes de scène en lots

**Ce qui se fait.** Jolt : lancers de rayon, formes contre formes, lancers de forme, requêtes de
phase large seule ; ces requêtes de collision et le chargement par lots peuvent tourner **en
parallèle de la simulation** ; pendant `Update` tous les verrous de corps sont pris ; les rappels de
contact et d'activation s'exécutent sur plusieurs fils et doivent être en lecture seule **[source :
dépôt et documentation de Jolt]**. Pour le multifil, l'interface avec verrous est faite d'un tableau
de verrous par hachage ; deux corps verrouillés en ordre inverse peuvent bloquer, d'où
`BodyLockMultiRead` **[source : documentation de Jolt]**. Le banc du plugin Rapier mesure une
« rafale de requêtes » : Rapier 5,9 ms, Box3D 6,7 ms, Jolt 26,4 ms (2026-08-08, matériel et
nombres non donnés, voir 2.7).

**L'écart.** La spec pose Q-4 (verrou ou instantané), Q-5 (politique pour les composants de
mouvement), Q-6 (qui possède l'accélérateur). P5 liste « requêtes depuis plusieurs threads et leurs
verrous » comme point d'attention. T-IA-7 de P6d ajoute « perception en lots à budget (rayons
groupés) ».

**Recommandation.** **[inférence]** Une interface **en lots** faite pour les données : une entrée en
colonnes (origines, directions, distances, filtres), une sortie en colonnes (distance, normale,
identifiant), exécutée comme des tâches de l'ordonnanceur sur un **instantané versionné** des
arbres (publié à la fin du pas, lisible sans verrou par tous), avec un budget en rayons par image
et un indicateur « résultat de l'image précédente » quand le budget est dépassé. Pas de verrou sur
le chemin d'une image (règle `07-conventions-rust`). Les composants de mouvement, le contrôleur
léger, les roues et la perception des PNJ empruntent tous cette seule porte. Mesure : banc
« requêtes en lots » (rayons par ms et par cœur, avec 1 à N cœurs).

### 2.16 Le débogage et la visualisation

**Ce qui se fait.** Jolt a un moteur de dessin de débogage et un enregistreur d'état ;
l'application de test sort **un hash des positions et rotations finales** de la scène, qui sert de
test de déterminisme **[source : page PerformanceTest de Jolt]**. Box3D annonce enregistrement et
rejeu **[source : dépôt]**. La spec du dépôt (le contrat vu à travers Chaos) parle de visualisation par canaux
activables et d'enregistrement relisible hors du jeu (spec, section 13).

**Recommandation.** **[inférence]** Un format d'enregistrement du monde physique (état + entrées par
pas) relisible dans l'éditeur, pas à pas, en arrière ; un hash d'état par pas, publié par la
commande de diagnostic et comparé entre machines en CI (T-ECS-6) ; l'affichage de débogage
(formes, contacts, îlots, axes, vitesses, couleur « endormi ») comme un module de dessin de
débogage commun avec P3b. Tout cela se pilote par commande (règle n°3).

## 3. Les brevets : ce que j'ai trouvé, et ce qui reste à lire

**Cette partie résume des textes publics ; ce n'est pas un avis juridique.** Elle s'arrête aux
brevets que mes recherches ont fait remonter (statut tel que Google Patents l'affiche, « non
conclusion juridique »).

| Brevet | Titulaire, dates | Ce qu'il semble couvrir | Pourquoi il compte chez nous |
|---|---|---|---|
| US 10 776 532 B2 « Modified effective mass for parallel rigid body simulation » | NVIDIA ; déposé le 2013-02-22, publié le 2020-09-15 ; actif ; échéance estimée 2033-09-27 **[source : Google Patents]** | Masses efficaces modifiées selon le nombre de contacts, pour résoudre des contacts en parallèle | Concerne les solveurs « Jacobi » parallèles (surtout GPU) ; le solveur par coloration de graphe de Box2D et de Jolt est une autre famille **[inférence]** |
| US 11 256 835 B2 « Parallel linear complementarity solver for rigid body dynamics » | NVIDIA ; priorité 2013-02-22, publié le 2022-02-22 ; actif ; échéance estimée 2033-03-16 **[source : Google Patents]** | Un corps coupé en sous-corps, un par contrainte, résolus isolément et contraints à la même position | Même zone : un solveur GPU « par contrainte » doit être relu avant écriture |
| US 10 614 541 B2 « Hybrid, scalable CPU/GPU rigid body pipeline » | NVIDIA ; déposé le 2017-06-29, accordé le 2020-04-07 ; échéance estimée 2037-06-30 **[source : Google Patents]** | Répartition des tâches : un sous-ensemble sur GPU (au moins phase étroite ou solveur), un sous-ensemble sur processeur (au moins génération d'îlots, filtrage de paires, déclencheurs ou contacts modifiables) | Notre chemin « physique d'effets sur GPU, physique de jeu sur processeur » doit être relu contre ce texte **[inférence : la répartition « effets / jeu » n'est pas la même que « solveur / îlots » mais ce n'est pas tranché]** |
| US 12 412 328 B2 « Primal solver for simulation and display of rigid bodies in a virtual environment » | Roblox (Christopher Giles) ; déposé le 2023-07-31, accordé le 2025-09-09 ; échéance estimée 2044-03-11 **[source : Google Patents]** | Solveur primal à deux étapes (position et vitesse, puis positions des contraintes) avec jacobiennes et hessiennes | C'est le sujet de l'AVBD pour corps rigides. **À ne pas employer pour les corps rigides sans la lecture du conseil de brevets** |

Je n'ai trouvé **aucun brevet** couvrant le Soft Step (publié dans un blog et sous licence MIT), ni de
brevet de Roblox sur VBD pour corps élastiques **[source : résultats de recherche, négatifs ; non
vérifié par une vraie base de brevets]**. Une recherche de brevets sur la destruction et les
véhicules n'a donné aucun document **[non vérifié]**. La recherche d'un brevet n'est pas
concluante tant qu'elle n'est pas faite sur les bases (Google Patents, l'office américain) avec les
bons mots-clés.

**Recommandation.** Ajouter à la liste du conseil de DEC-172 (qui relit déjà trois brevets de
l'étude PNJ) ces quatre brevets, avant le design de P5, et un deuxième tour sur la destruction, le
tissu et les véhicules.

## 4. Par plateforme

La règle d'or (DEC-148) : la machine de mesure du moment ne sert pas de modèle. Rien de ce qui
suit ne suppose un trait de la machine.

| Plate-forme | Ce que les sources disent | Ce que cela change pour la physique |
|---|---|---|
| **Windows, Linux (x86-64)** | Jolt tourne sur x86, x64, ARM64 et RISC-V, PowerPC, LoongArch, ARM32 **[source : dépôt de Jolt]**. Les plafonds de 16 cœurs et le coût d'un croisement de groupe de cœurs (CCX) viennent de bancs x86 **[source : Multicore Scaling]** | Affinité par domaine de cache, plusieurs mondes ou cellules en parallèle au-delà de 16 cœurs **[inférence]** |
| **Windows ARM, Linux ARM, macOS** | Jolt a été vérifié ARM64 ; la 5.6 corrige ARM64/x64 en double précision **[source : notes de version]** ; instance AWS Graviton 2 (c6g) mesurée sans SMT **[source : Multicore Scaling]** | Le test d'identité ARM contre x86-64 (T-ECS-6) est obligatoire en CI |
| **Consoles** (Xbox, PlayStation) | Jolt a un port sous accord de confidentialité et d'autres plates-formes fermées ; Box2D et Box3D sont en C portable **[source : dépôt de Jolt, dépôt de Box3D]** | Le code physique ne doit pas supposer le nombre de cœurs, ni les instructions vectorielles |
| **Mobile (Android, iOS)** | Jolt 5.7 : l'application d'exemple tourne sur iOS et Android ; cheveux sur GPU : gigue corrigée sur macOS et iOS **[source : notes de version]** | Peu de cœurs « gros », beaucoup d'économie d'énergie : budgets plus bas, sous-pas à 1, effets GPU en repli processeur **[inférence]** |
| **Web (WASM, WebGPU)** | Jolt a une version WASM sous forme de projet à part, et Jolt 5.1 la rend identique à Windows et Linux ; Rapier propose un paquet JavaScript qui promet l'identité entre machines et signale que `Math.sin` et `Math.cos` peuvent varier **[source : notes de version, documentation de Rapier]** | Notre moteur est un **export** vers Trillion3D (DEC-060) : la parité de comportement avec les mêmes valeurs milite pour Jolt, ce qui doit se mesurer |

**Table « capacité, chemin, repli » (DEC-142).**

| Capacité détectée au démarrage | Chemin écrit | Repli visible |
|---|---|---|
| Largeur vectorielle (SSE2, AVX2, AVX-512, NEON, SVE) | solveur et phase étroite en groupes de 4 ou 8 | autre largeur, puis scalaire ; la largeur choisie est lisible par commande |
| Nombre et topologie des cœurs (domaines de cache, cœurs performance et efficacité) | tâches regroupées par domaine de cache | un seul domaine ; rien n'est supposé |
| Atomiques et ordre mémoire faible (ARM) | structures du cache de contacts testées sous ARM | verrous courts sur un chemin lent, jamais sur le chemin chaud |
| Calcul GPU disponible et libre | tissu, cheveux, débris, fluides en shaders de calcul | même effet sur processeur à budget réduit |
| GPU rigide CUDA (PhysX) | exclu de la physique de jeu | bloqué, visible ; sans objet chez nous |
| Plusieurs GPU | pas pour la physique **[inférence]** | — |
| Identité entre architectures | option du projet | « même binaire, même machine » |
| Double précision | cellules locales en `f32` | mode double de la bibliothèque si le banc le préfère |
| WASM sans mémoire partagée | physique monofil | budgets bas, état affiché |

## 5. Ce qui fera de nous les meilleurs : la combinaison recommandée

**Contre Unreal.** La spec décrit un moteur physique à deux copies avec paquets datés, une
interpolation avec lissage d'erreur, un filtrage riche, un historique borné par la latence, des
requêtes en trois contextes **[source : `docs/specs/physique.md`, section 13]**. Ce sont les
points à égaler. Les défauts connus de la spec (section 11) sont ce qu'il faut dépasser. Ce que
j'ajoute ici, et qui n'y est pas : **un budget en millisecondes tenu par des réglages qui dégradent
doucement**, des **requêtes en lots sur un instantané** sans verrou, un **contrôleur de personnage
léger groupable**, et une **séparation nette entre physique de jeu (processeur, déterministe) et
physique d'effets (GPU, sans retour)**.

**La combinaison.**
1. *Moteur de corps rigides* : **Jolt 5.7**, favori de DEC-134 pour la parité avec le web
   (**mesuré contre Rapier 0.36 et Box3D 0.1, et PhysX 5.9**). Si un moteur écrit en Rust sûr gagne
   au-delà du bruit (DEC-103, DEC-130), il épargne la crate-frontière (DEC-083) : c'est un
   argument en plus, à chiffrer.
2. *Pas et solveur* : 120 Hz, un sous-pas, sous-pas par îlot, démarrage à chaud, détection continue
   par corps.
3. *Monde* : arbres statiques par cellule, construits en arrière-plan ; positions locales `f32` par
   cellule, `f64` pour le monde ; ajout par lots.
4. *Parallélisme* : tâches de l'ordonnanceur seulement ; domaines de cache ; plusieurs mondes ou
   cellules au-delà de 16 cœurs.
5. *Gameplay* : requêtes en lots sur instantané, contrôleur léger en Rust, véhicules à lancers de
   formes avec sous-pas, flottaison par échantillons.
6. *Réseau* : photo complète indépendante de toute structure cachée ; retour en arrière limité aux
   îlots touchés ; hash d'état par pas.
7. *Effets* : tissu, cheveux, débris, fluides sur GPU sans retour, repli processeur.
8. *Destruction* : préfracturée avec graphe de support, fracture à l'exécution limitée, débris à
   budget, événements plus graine pour le réseau.

**Ce qui reste un pari, à mesurer.** (a) Jolt contre Rapier et Box3D chez nous. (b) Le prix de
l'identité entre architectures (Jolt annonce environ 8 %). (c) Le plafond de cœurs et l'effet des
CCX (chiffres de 2022 à refaire). (d) Une fracture à l'exécution qui tienne le budget. (e) Les
ragdolls actifs appris. (f) L'AVBD, qui est séduisant mais breveté pour le rigide.

## 6. Ce que les designs déjà écrits doivent prévoir dès maintenant

Les designs de P1 (`docs/design/*.md`) sont en cours de relecture (état du dépôt : modifications non
engagées). Je propose les prévisions suivantes, sans toucher à rien :

| Design, section | À prévoir pour la physique |
|---|---|
| `ecs.md`, état prédit et photo | un composant « corps physique » qui ne copie que les corps **actifs** ; un format de photo par bloc ou par ligne (T-ECS-5) qui supporte 100 % de lignes changées sans rien casser |
| `ordonnanceur.md`, tâches et affinité | des tâches externes (la physique en fournit), regroupement par domaine de cache, plusieurs « mondes » en parallèle |
| `frame.md`, pas fixe | la physique prend **un pas par image à 120 Hz**, un budget en ms lisible, une mesure de retard ; un mode de pas variable borné pour l'éditeur (Q-1) |
| `scene.md`, cellules du monde | les cellules portent l'origine locale de la physique et l'arbre statique ; la physique reçoit des positions relatives à la cellule |
| `commandes.md`, `reglages.md` | chaque réglage de 8 (sous-pas, budgets, niveaux de ragdoll, rayons par image, débris) est déclaré avec défaut ; les commandes de pause, de pas, d'enregistrement |
| `core.md`, modules | module « véhicule », module « destruction », module « tissu », module « fluides » : au choix du projet (DEC-101), et le module physique de base lui-même |

## 7. Où le reste se range dans le plan, chantier par chantier

| Chantier | Changement proposé |
|---|---|
| **P1** | état prédit des corps ; photo qui supporte la restauration complète ; tâches externes de l'ordonnanceur ; hash d'état comparé en CI (déjà T-ECS-6) |
| **P2** | détection des capacités de calcul GPU, avec les deux chemins par effet ; module de tâches de calcul partagé avec la physique d'effets |
| **P3b** | affichage de débogage physique (formes, contacts, îlots) dans la vue 3D ; pause et pas à pas |
| **P4** | cuisson des formes (enveloppes convexes, maillages à arbre précalculé), des graphes de support de destruction, des carreaux de collision de terrain |
| **P5** | design : un banc élargi (Jolt, Rapier, Box3D, PhysX) ; budget en ms ; sous-pas par îlot ; requêtes en lots ; contrôleur léger ; véhicules ; sommeil à zéro coût ; photo complète |
| **P6** | arbres statiques par cellule, construits en arrière-plan ; décalage local de la physique |
| **P6b** | ragdoll actif (moteurs, niveaux de détail), tissu, cheveux, débris sur GPU, fluides d'effet |
| **P6c** | flottaison par hauteur d'eau, collision de terrain à carreaux |
| **P6d** | perception par lots de rayons, contrôleur léger de foule, déterminisme de la foule |
| **P7** | interface de code de jeu pour la physique : événements, requêtes, commandes de corps |
| **P8** | panneau physique de l'éditeur ; enregistrement et rejeu |
| **P9, P9b** | retour en arrière limité aux îlots touchés ; plusieurs mondes par processus de serveur ; réplication des événements de destruction |
| **P10** | bancs de comparaison, mesure à 120 Hz sur plusieurs plates-formes |

## 8. Les dix recommandations

1. **Ajouter Box3D 0.1 (MIT) et Rapier 0.36 (Apache-2.0) au banc de préparation de P5, avec Jolt 5.7
   et PhysX 5.9,** sur les scènes de DEC-134 ; chiffrer la voie en Rust sûr contre la
   crate-frontière (DEC-083).
2. **Ne pas utiliser les ponts Rust actuels de Jolt** (`joltc-sys` et `rolt`, Jolt 5.0, mai 2024) :
   la version 5.7 est sortie il y a quatre jours ; prévoir nos liens, dans la crate-frontière.
3. **Un pas par image à 120 Hz, un sous-pas par défaut, sous-pas réglables par îlot,** avec un
   budget de physique en ms que les réglages font dégrader doucement.
4. **Arbres statiques par cellule du monde, construits en arrière-plan, ajout par lots ;** positions
   locales en `f32` par cellule, positions du monde en `f64`.
5. **Sommeil par îlot, à coût nul à tous les étages** (solveur, copie vers l'ECS, arbre
   dynamique), avec un test.
6. **Photo complète sans état caché** pour le retour en arrière ; hash d'état par pas, comparé en CI
   x86-64 contre arm64 ; resimulation limitée aux îlots touchés.
7. **Physique de jeu sur processeur ; physique d'effets sur GPU sans retour, avec repli processeur
   visible** (tissu, cheveux, débris, fluides) ; jamais de GPU rigide pour le jeu.
8. **Requêtes en lots sur un instantané versionné,** sans verrou, avec un budget en rayons par
   image : une seule porte pour la perception des PNJ, le contrôleur, les roues, le tissu.
9. **Contrôleur de personnage léger écrit par nous en Rust** (lancer de capsule plus résolution de
   plans), groupable pour la foule ; **véhicules à lancers de formes** avec sous-pas et un modèle
   de pneu, en module.
10. **Destruction préfracturée avec graphe de support, plus fracture à l'exécution limitée, débris à
    budget, événements et graine pour le réseau ;** et **faire relire par le conseil de brevets**
    les quatre brevets de 3 avant le design (surtout le solveur primal de Roblox et les trois
    brevets NVIDIA sur les solveurs parallèles et le pipeline hybride).

## 9. Les bancs de préparation proposés

Un seul banc à la fois sur la machine ; chaque banc dit son matériel et ne conclut qu'avec ses
chiffres. Noms indicatifs.

| Banc | Mesure | Décide |
|---|---|---|
| `prep-physique-moteurs` | empilements, milliers de corps actifs, grand monde figé (100 000 à 2 millions de statiques), ragdolls, requêtes, détection continue, scaling de 1 à N cœurs, pour Jolt, Rapier, Box3D, PhysX | quel moteur ; coût de la perte de parité web |
| `prep-physique-solveur` | stabilité et coût : un ou plusieurs sous-pas ; piles, chaînes, grands rapports de masse, ragdolls, 60 et 120 Hz | sous-pas par défaut |
| `prep-physique-statique` | temps du pas avec 100 000, 1 M, 2 M de statiques, un arbre ou un arbre par cellule | arbres par cellule |
| `prep-physique-cellules` | précision : positions locales `f32` contre mode double, à 10, 100, 1 000 km | décalage local |
| `prep-physique-scaling` | 1 à N cœurs, domaines de cache, un monde contre plusieurs cellules ; sans supposer un nombre de cœurs | plafond et regroupement |
| `prep-physique-requetes` | rayons et formes par ms, 1 à N cœurs, instantané contre verrou | porte unique |
| `prep-physique-personnages` | capsules par ms (contrôleur à nous, Jolt, Rapier) | contrôleur léger |
| `prep-physique-determinisme` | hash par pas, x86-64 et arm64, avec et sans identité entre architectures | coût du niveau 2 |
| `prep-physique-retour` | coût d'une photo, d'une restauration, d'une resimulation de 6 pas ; 100 à 10 000 corps actifs | limite d'îlots |
| `prep-physique-sommeil` | coût d'un monde endormi de 1 M de corps, à chaque étage | D16 |
| `prep-physique-continu` | détection continue à 60 et 120 Hz | réglage par défaut |
| `prep-physique-vehicules` | stabilité à haute vitesse, temps par véhicule, sous-pas | module véhicule |
| `prep-physique-effets-gpu` | tissu, débris, fluides : GPU contre processeur ; avec et sans relecture | partage jeu et effets |
| `prep-physique-destruction` | morceaux par ms, mur de 1 000 morceaux | budget de débris |

## 10. Questions pour le mainteneur (la recommandation en premier)

1. **Ajouter Box3D 0.1 et la voie en Rust sûr au banc de P5 ?** (a) **Oui, Box3D, Rapier et
   Jolt, PhysX en repère** (recommandé : Box3D est une nouveauté de juillet 2026 qui peut changer le
   choix et épargner la frontière) ; (b) seulement Jolt, PhysX et Rapier, comme le brief ; (c)
   seulement Jolt.
2. **Le pas de physique par défaut ?** (a) **un pas par image à 120 Hz, un sous-pas, sous-pas par
   îlot** (recommandé) ; (b) deux sous-pas partout ; (c) pas variable.
3. **La physique de jeu sur carte graphique ?** (a) **non, processeur pour le jeu, GPU pour les
   effets seulement** (recommandé) ; (b) GPU rigide quand CUDA existe ; (c) tout sur GPU.
4. **Le niveau de déterminisme par défaut ?** (a) **même binaire, même machine, identité entre
   architectures en option** (recommandé, aligné sur DEC-172 ; coût annoncé par Jolt : environ
   8 %, à mesurer) ; (b) identité partout.
5. **Les brevets ?** (a) **le conseil de DEC-172 relit les quatre brevets de 3 avant le design de
   P5, et on n'emploie pas l'AVBD pour le rigide d'ici là** (recommandé) ; (b) on les ignore.
6. **La destruction ?** (a) **un module « destruction » : préfracturée plus fracture limitée à
   l'exécution** (recommandé) ; (b) préfracturée seulement ; (c) voxels à la Teardown (moteur à part,
   hors du plan).
7. **Le contrôleur de personnage ?** (a) **le nôtre, léger, en Rust, sur la couche de requêtes**
   (recommandé) ; (b) celui de Jolt (`CharacterVirtual`) enveloppé ; (c) les deux, le nôtre pour
   la foule.
8. **Les véhicules : un module qui existe dès P5 ou plus tard ?** (a) **module livré en P5 avec un
   banc, éteint par défaut** (recommandé, DEC-101 et DEC-142) ; (b) plus tard.
9. **La position de la physique dans un monde en `f64` ?** (a) **origine locale par cellule, `f32`
   dans la cellule** (recommandé) ; (b) mode double de la bibliothèque partout.
10. **Havok ?** (a) **comparaison seulement, jamais dans le moteur** (recommandé : fermé et payant,
    DEC-134) ; (b) l'ajouter au banc.

## 11. Ce qui n'est pas vérifié

- **Aucun chiffre de ce document n'est une mesure de notre moteur.** Tous viennent d'autrui, avec
  leur matériel quand il est connu ; le banc du plugin Rapier (2026-08-08) ne donne **aucun
  matériel** ni nombre de corps, et passe par Godot.
- **Le texte de « Jolt Physics Multicore Scaling »** date de 2022 (mis à jour en 2023) et compare
  PhysX 4.1, Jolt 1.1.0 et Bullet 3.21 : trois versions dépassées.
- **Les graphiques de Jolt** ont été lus sur des images : les valeurs lues sont celles du texte
  (4,9 fois à 8 fils ; 5,7 à 16 ; 27 % de perte de CCX), pas des valeurs de tableau.
- **Les brevets** : statut, échéance et résumé sont ceux de Google Patents, que le site dit n'être
  pas des conclusions juridiques ; je n'ai pas lu les revendications des deux brevets de NVIDIA
  (la page était tronquée) ni du brevet de Roblox. L'absence de brevet pour le Soft Step, pour VBD,
  pour la destruction et pour les véhicules vient de recherches **négatives**, pas d'une
  vérification dans une base de brevets.
- **La licence de Box2D, de MuJoCo, de Bepu** : de mémoire. **La licence de Blast** : non confirmée.
  **La licence des ponts `joltc-sys` et `rolt`** : non lue (l'interface n'affichait aucune licence).
- **Les notes de version de Jolt** n'ont pas de dates dans le fichier ; les dates viennent de l'API
  de GitHub. La phrase « 5.7 retire `mDeterministicSimulation` » vient des notes ; je n'ai pas
  vérifié le comportement dans le code.
- **PhysX 5.9.1** : le numéro vient d'une étiquette de version (`110.3-omni-and-physx-5.9.1`) ; je
  n'ai pas lu ses notes. Je n'ai pas trouvé de banc public récent (2026) de PhysX 5 contre Jolt.
- **Box3D** : version 0.1, date exacte non lue ; la licence est lue sur le dépôt (MIT). Sa
  promesse de déterminisme entre plates-formes n'est étayée par aucune explication lue. Un port
  Rust tiers de Box3D, qui prétendrait battre Rapier 0.32 sur huit scènes sur neuf, n'a pas été
  vérifié.
- **Véhicules** : le détail du modèle de pneu de PhysX et de Jolt n'a pas été lu ; la formule de
  Pacejka est de mémoire.
- **Destruction** : le multijoueur de Teardown vient d'une source secondaire ; le matériel du banc
  de Müller (2013) n'est pas relu.
- **Rocket League** : le résumé de la présentation est de seconde main ; rien sur la prédiction des
  corps rigides n'a été lu.
- **Ragdolls appris, fluides en particules, tissu** : papiers cités par leurs résumés, aucun chiffre
  vérifié.
- **Unreal** : tout ce que je dis de son comportement vient de la spec du dépôt (`physique.md`),
  pas d'une lecture neuve ; je n'ai rien lu de son code pour cette étude.
- **Je n'ai pas mesuré** : aucun banc, aucun build, aucun cargo.

## Sources principales

- Jolt Physics : dépôt GitHub, notes de version, documentation (jrouwe.github.io/JoltPhysics), page
  PerformanceTest, issue #1081, « Jolt Physics Multicore Scaling » (jrouwe.nl, 2022-01-22, mis à
  jour 2023-03-10) ; API publique de GitHub pour les dates des versions (consultée le 2026-11-18).
- Box2D : posts de box2d.org (2023-10 îlots ; 2024-02 Solver2D ; 2024-08 Box2D 3.0 ; 2025-04 3.1) ;
  Box3D : dépôt (MIT) et documentation du contrôleur ; article GameFromScratch du 2026-07-06.
- Rapier : dépôt, crates.io, documentation du déterminisme ; issue #910 ; blog godot.rapier.rs v0.35
  (2026-08-08).
- Avian : dépôt, crates.io. PhysX : CG Channel (2025-04-22), guide de migration 5.6, documentation
  « Vehicles ». Newton et MuJoCo : Linux Journal, PyPI, documentation MuJoCo.
- Publications : « Small Steps in Physics Simulation » (SCA 2019) ; Müller et autres (SCA 2020) ;
  « Vertex Block Descent » (SIGGRAPH 2024) ; « Augmented Vertex Block Descent » (SIGGRAPH 2025) ;
  « Real Time Dynamic Fracture with Volumetric Approximate Convex Decompositions » (SIGGRAPH 2013) ;
  GDC 2011 « Soft Constraints » (E. Catto).
- Brevets : US 10 776 532, US 11 256 835, US 10 614 541 (NVIDIA) ; US 12 412 328 (Roblox), tous via
  Google Patents.
- Havok : havok.com (tarifs). Teardown : 80.lv. Fiedler : gafferongames.com.
