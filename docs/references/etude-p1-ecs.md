# Étude — les données du monde (ECS) : l'état de l'art face au design `ecs.md`

| | |
|---|---|
| **Date** | 2026-11-18 |
| **Auteur** | agent de recherche et développement (DEC-140) ; aucune ligne de design, de spec ni de code n'est écrite ici |
| **Sujet** | le design `docs/design/ecs.md` (archétypes, blocs, requêtes, détection de changement, changements différés, réflexion, réplication et prédiction, photo et retour en arrière, positions `f64`), ses lots `ecs-L1` à `ecs-L11` (`docs/plan/P1-lots.md`, §1.4) et le banc `docs/plan/P1-bancs-preparatoires/ecs.md` |
| **Lecture du design** | lu le 2026-11-18 dans l'état « SOUMIS », pendant que l'architecte le corrige : les numéros de section cités sont ceux lus ce jour-là (§3.5, §3.6, §3.8, §3.12, §3.17, §10, §12) et peuvent bouger |
| **Règle d'or** | DEC-148 : la machine du mainteneur n'est pas une référence ; chaque plateforme et chaque matériel est une cible à égalité. Les chiffres de l'étude viennent de sources externes, avec leur matériel quand il est donné ; **aucun n'est une mesure de notre moteur** |

Marques : **[source]** = lu sur la page citée ; **[inférence]** = mon raisonnement pour notre
moteur ; **[non vérifié]** = résumé de recherche, page inaccessible, ou de mémoire. Les pages
« lues » l'ont été le 2026-11-18, sauf mention.

Mots simples. Un **archétype** est l'ensemble exact des types de composants d'une entité ; les
entités du même archétype sont rangées ensemble, en colonnes. Un **bloc** (« chunk » chez les
autres) est un morceau de taille fixe d'une colonne. Un **ensemble creux** (« sparse set ») range
chaque type de composant dans sa propre table, indexée par l'entité. Une **version** est un numéro
qui dit « quand » une donnée a changé. Un **tampon de commandes différées** garde les créations et
destructions demandées pendant un système, pour les appliquer plus tard, d'un coup.

---

## 1. Ce que le mainteneur a décidé, et la question

Décisions qui touchent ce sujet [source : `docs/plan/decisions.md`, lues ce jour] :

- DEC-101 : tout est un module ; un module éteint ne coûte rien, un module non choisi n'est pas
  dans le jeu livré. Le monde, la réflexion et le placement sont le socle.
- DEC-105, DEC-141, DEC-148 : rien ne suppose la machine ; le nombre de cœurs, la taille des
  caches, les pages se lisent sur la machine ; la machine de référence est un plancher, jamais un
  plafond ; toutes les plateformes sont des cibles.
- DEC-130 : tout gain lisible compte (pas de seuil de 10 %). DEC-114 et DEC-128 : si une
  bibliothèque stocke plus vite que notre témoin au-delà du bruit, elle prend le seul stockage.
- DEC-136 : tout est multijoueur par défaut ; un jeu solo est un monde qui fait foi dont le réseau
  est éteint ; photo du pas et retour en arrière sous l'option `rollback`.
- DEC-142 : aucune fonction n'est absente parce que la machine du mainteneur ne la porte pas ;
  elle est écrite et seulement bloquée là où le matériel manque.

**La question que l'étude tranche.** Avant de coder les lots `ecs-L1` à `ecs-L11`, le design
reprend-il les meilleures techniques connues fin 2026 ? Où l'état de l'art fait-il mieux, où
sommes-nous déjà au meilleur niveau, et quels bancs faut-il écrire avant de choisir ?

**Réponse courte.** Le design est, sur le papier, au niveau des meilleurs ECS sur la détection de
changement, l'ordre des changements différés, la création sans verrou, la photo à la ligne et
l'aléa sans état. Il est en retard ou muet sur cinq points : les **relations entre entités**, les
**opérations en masse par requête**, le **groupement de requêtes par clé**, la **contention sur
beaucoup de cœurs**, et le **déterminisme d'une architecture à l'autre**. Deux points restent des
paris : le stockage lui-même (notre témoin est derrière `hecs`) et la forme des positions `f64`.

---

## 2. L'état de l'art, technique par technique

### 2.1 Les moteurs ECS et leur état fin 2026

| Moteur | Version et date | Licence | Ce qu'il fait de remarquable | Pour nous |
|--------|-----------------|---------|------------------------------|-----------|
| `bevy_ecs` | 0.20.1, 2026-10-28 [source : https://docs.rs/crate/bevy_ecs/latest] ; Bevy 0.20 annoncé en octobre 2026 [source : https://bevy.org/news/bevy-0-20/] | MIT / Apache-2.0 [source : docs.rs] | marque de changement par colonne, **optionnelle** (`#[component(summary_tick)]`) ; `despawn_all` ; ordre « faible » entre systèmes ; mélange aléatoire des systèmes en conflit [source : bevy.org/news/bevy-0-20] | modèle à regarder ; l'accès concurrent passe par `unsafe` chez nous (§10 du design) |
| `hecs` | 0.11.2, 2026-10-04 [source : https://docs.rs/crate/hecs/latest] | Apache-2.0 / MIT [source : idem] | archétypes, colonnes contiguës, lecture par handle rapide | candidat du seul stockage (DEC-128) |
| Flecs | 4.2.0, « 04 Nov » (année non lue sur la page ; le design écrit 2026) [source : https://github.com/SanderMertens/flecs/releases/latest] | MIT [non vérifié, de mémoire] | requêtes en cache, relations (paires), composants qui ne fragmentent pas (`DontFragment`), stockage épars (`Sparse`), enfants ordonnés, `group_by`, `cascade` | la référence des relations et des requêtes |
| Unity Entities | 1.4 (page de la version 1.4) [source : https://docs.unity3d.com/Packages/com.unity.entities@1.4/manual/whats-new.html] | licence Unity, non admise par `deny.toml` [non vérifié] | blocs de 16 Kio (« chunks »), composants activables, tampons de commandes, opérations en masse par requête | référence de méthode, pas dépendance |
| EnTT | 3.16.0 [source : https://newreleases.io/project/github/skypjack/entt/release/v3.16.0] | MIT [non vérifié] | ensembles creux, « groupes » qui rangent plusieurs types côte à côte | l'autre famille (voir 2.2) |
| `legion` | dépôt non archivé, dernière activité non lue [source : https://github.com/amethyst/legion] | MIT [source : idem] | archétypes | à ne pas retenir : maintenance incertaine [inférence] |
| Photon Quantum | 3.x, doc « Frames » [source : https://doc.photonengine.com/quantum/current/manual/frames] | commerciale [non vérifié] | état déterministe copié par pas, mode « Diff » | référence de la photo (2.9) |

Un **rappel de ce que valent les bancs publiés** (c'est ce qui compte pour la partie 7) :

| Banc | Ce qu'il mesure | Matériel et date | Ce qu'il prouve et ne prouve pas |
|------|-----------------|------------------|----------------------------------|
| `rust-gamedev/ecs_bench_suite` | insertion de 10 000 entités, parcours simple, parcours fragmenté (26 types × 20 entités), ordonnancement, calcul lourd, ajout et retrait, sérialisation | **archivé le 2022-11-27**, aucun matériel ni version lus sur la page [source : https://github.com/rust-gamedev/ecs_bench_suite] | périmé : aucun ECS actuel n'y est comparé honnêtement [inférence] |
| `flecs-hub/ecs_benchmark` | EnTT contre Flecs : création, ajout et retrait, parcours | **MacBook Pro 2018, Intel i7 2,6 GHz, 16 Go** ; « seule la plus basse mesure est gardée » ; versions et date non données [source : https://github.com/flecs-hub/ecs_benchmark] | un seul matériel ancien ; le minimum montre le meilleur cas, pas le cas typique [inférence] |
| Article « The Essence of Entity Component System » (SAC '26, mars 2026 ; arXiv 2606.14919, juin 2026) | un jeu de tours, 20 000 entités ; images par seconde : objet 36,13 ; tableau de structures 61,51 ; archétype en colonnes 65,81 ; en colonnes et parallèle 109,54 (sans plafond) | **Intel i7-12650H, 32 Go DDR5** ; **une seule exécution par réglage** ; seule la variante parallèle est multi-thread [source : https://www.alphaxiv.org/abs/2606.14919.md] | l'avantage des colonnes est visible mais mêlé au parallélisme ; ne compare aucun des ECS ci-dessus [source : idem] |
| Bevy 0.20, `despawn_all` | détruire 100 à 100 000 entités | **AMD Ryzen 9 9950X3D**, médiane de 5 exécutions [source : https://bevy.org/news/bevy-0-20/] | voir 2.5 |
| Unity, « Optimize structural changes » | ajouter un composant à un million d'entités | **matériel non donné** [source : https://docs.unity3d.com/Packages/com.unity.entities@1.4/manual/optimize-structural-changes.html] | voir 2.5 |

**Conclusion sur les bancs** : il n'existe, fin 2026, aucun banc public récent, avec matériel et
versions, qui compare `bevy_ecs`, `hecs`, Flecs et EnTT sur les mêmes charges [inférence, d'après
les recherches faites ; je n'ai pas tout lu]. Notre banc `prep-ecs` et ses suites seront donc une
des rares mesures à jour — à condition d'être faits sur une machine au repos (la mesure du
2026-11-18 ne l'était pas : charge de 166 à 1 127 % selon le design, §12).

### 2.2 Archétypes en blocs, ou ensembles creux ?

**Ce que c'est.** Deux familles. Les archétypes rangent ensemble les entités qui ont les mêmes
composants : un parcours est une lecture linéaire, mais ajouter ou retirer un composant déplace
l'entité. Les ensembles creux rangent chaque type à part : ajouter est instantané, un parcours à
plusieurs types cherche dans les autres tables.

- EnTT n'a des parcours aussi rapides que les archétypes qu'avec ses **groupes** : un groupe
  « propriétaire » range les types côte à côte, mais **un type ne peut appartenir qu'à un seul
  groupe propriétaire**, donc le développeur choisit les requêtes qu'il accélère [source :
  https://skypjack.github.io/2019-03-21-ecs-baf-part-2-insights, article de 2019 ; la page décrit
  les ensembles creux, pas les archétypes].
- Flecs a mis les deux : tables d'archétypes par défaut, **plus** `Sparse` et `DontFragment` : ces
  composants vivent hors des tables, donc ne multiplient pas les archétypes, mais « sacrifient la
  vitesse des requêtes pour l'ajout et le retrait » ; limites encore listées (pas de `Or`, pas
  d'`Optional`, les « moniteurs » ne se déclenchent pas) [source :
  https://raw.githubusercontent.com/SanderMertens/flecs/master/docs/ComponentTraits.md, branche
  `master`, non datée].
- Unity ajoute les **composants activables** (un bit par entité) comme le moyen le plus rapide de
  changer un état : ajouter un composant à un million d'entités coûte 0,03 ms avec un composant
  activable, contre 3,5 ms par une requête et 35 ms entité par entité [source : page Unity ci-dessus ;
  **matériel non donné**].

**Notre design.** Archétypes en **blocs** de capacité fixe, un **magasin par type de composant**,
**plus** un magasin « par clé » (ensemble creux au choix du composant) **plus** des commutateurs
à un bit (§3.5). C'est la combinaison des trois idées ci-dessus [source : design §3.5]. **Déjà au
meilleur niveau sur le choix de famille.**

**Le piège de notre forme.** Le magasin par type coûte un accès de plus à la lecture par handle ;
le banc préparatoire a mesuré 2,37 fois `hecs` (10,26 contre 4,33 ns par lecture à 1 000 000
d'entités) [source : design §12, `prep-ecs` A3 ; témoin du banc, pas le moteur ; MacBook Pro M2 Max,
machine pas au repos]. L'architecte a déjà prévu un second tour. Les pistes que je peux ajouter
sont dans les recommandations R9.

### 2.3 Requêtes : cache, groupes, cascade

**Ce que c'est.** Une requête « en cache » garde la liste des archétypes qui correspondent ; un
parcours lit cette liste au lieu de tout retester.

- Flecs : « l'impact le plus fort sur la vitesse d'une requête est de savoir si elle est en cache » ;
  l'itération d'une requête en cache est un parcours de résultats déjà faits ; en échange, plus de
  mémoire et un coût à la création d'archétype ; tous les systèmes sont en cache par défaut
  [source : https://raw.githubusercontent.com/SanderMertens/flecs/master/docs/Queries.md].
- Flecs : `group_by` donne à chaque table un numéro de groupe ; les groupes s'itèrent dans l'ordre,
  et **on peut itérer un seul groupe** « ce qui convient aux cellules du monde » ; `cascade`
  parcourt une hiérarchie en largeur d'abord en prenant la profondeur comme groupe [source : idem].
- Flecs : le changement est suivi **par table et par composant** (« moins fin que par entité,
  mais bon marché, et saute des entités en bloc ») ; il ne se déclenche que pour les termes
  `inout`/`out` [source : idem].

**Notre design.** Liste d'archétypes tenue à jour par numéro d'archétype (§3.7) : même idée que le
cache de Flecs, sans coût de propagation à la création [source : design §3.7]. **Déjà au niveau.**
**Il manque** : le groupement par clé et l'itération d'un seul groupe. Le monde partitionné (P6)
voudra « toutes les entités de cette cellule », la propagation voudra « par profondeur » (§3.12
l'écrit à la main), le niveau de détail voudra « par classe de distance ». Voir R4.

### 2.4 Détection de changement

**Ce que c'est.** Savoir quelles données ont changé depuis la dernière fois qu'un système les a
lues, sans tout relire.

| Moteur | Niveau de suivi | Remarque |
|--------|-----------------|----------|
| Bevy 0.20 | ligne, plus, en option, une marque par colonne ; « plus coûteux à l'écriture : les deux marques sont écrites » ; annonce « 132 fois plus rapide » sur une extraction de maillages, **sans matériel ni banc donné** [source : https://bevy.org/news/bevy-0-20/] | le résumé par colonne est devenu optionnel parce qu'il a un coût d'écriture |
| Unity | bloc : « la version change même si la donnée ne change pas » [source : page `ArchetypeChunk.DidChange` citée par le design, non relue] | faux positifs |
| Flecs | table × composant [source : Queries.md ci-dessus] | pas par ligne |
| Notre design | **type, colonne, bloc, ligne**, rebasage par bloc sans passe périodique | §3.6 |

**Lecture.** Notre forme à quatre niveaux est **au niveau de Bevy 0.20 et plus fine que Unity et
Flecs** [source : comparaison des trois lignes ci-dessus ; la forme de Bevy 0.20 sans option est
décrite dans le design, §8, d'après son source]. Le piège que Bevy confirme : poser deux marques
coûte à l'écriture. Notre défaut « marque par bloc, marque par ligne seulement pour répliqué,
spatial et `authored` » est donc cohérent [source : design §3.6 ; mesure du témoin, au-delà du bruit
à 10 % de lignes changées, machine pas au repos]. **Rien à changer sur le principe.** Un point
d'exécution (contention) est en R1.

### 2.5 Changements de structure différés et opérations en masse

**Ce que c'est.** Pendant qu'un système tourne, on n'ose pas déplacer des entités : on note la
demande (tampon de commandes), et on l'applique à un point connu.

- Unity : les entités créées par un tampon sont provisoires, remplacées à l'application ; l'ordre
  déterministe d'un tampon parallèle demande une clé de tri donnée par l'auteur [source : pages
  Unity citées par le design, §8 ; non relues].
- Notre design : clé fixée par le monde (rang du système, du bloc, de la ligne), application en
  parallèle par magasin, sans allocation, entités en attente remappées [source : design §3.8].
  **Plus déterministe que Unity et que Bevy** (dont les files de threads n'ont pas d'ordre fixe,
  d'après le design §10, lecture du source de `bevy_ecs`) [non vérifié par moi : source Bevy non
  relue].
- **Opérations en masse par requête.** Unity : une requête passée au gestionnaire opère « au
  niveau du bloc, pas de l'entité » ; ajouter un composant à un million d'entités : 3,5 ms par
  requête, 17 ms par un travail par bloc, 35 ms entité par entité, 170 ms par un travail par
  entité [source : page Unity « Optimize structural changes » ; **matériel non donné**]. Bevy 0.20 :
  `despawn_all` va de 1,30 à 1,70 fois plus vite que `despawn` entité par entité (3,17 ms contre
  2,07 ms à 100 000 entités) [source : bevy.org/news/bevy-0-20 ; **Ryzen 9 9950X3D**, médiane de 5]. Flecs :
  la création par lots est plus rapide que celle de EnTT dans son banc [source : flecs-hub/ecs_benchmark ;
  MacBook Pro 2018].

**Notre design.** Il a la création par lots (`CreationBatch`) et l'application groupée par magasin,
mais **la destruction, l'ajout et le retrait sont par entité** (§3.8). Un « tout ce qui correspond à
cette requête » n'y est pas. **Écart, voir R3.**

### 2.6 Relations entre entités

**Ce que c'est.** « Cette entité est dans le sac de celle-là », « cette entité vise celle-là »,
« ce joint relie ces deux corps ». Les moteurs modernes en font une donnée de première classe, avec
un **index inverse** (qui pointe vers moi ?) et une **règle de nettoyage** (que fait-on quand la
cible meurt ?).

- Flecs : les relations sont des paires ; `ChildOf` est une relation ; les paires peuvent être
  `Exclusive` ; avec `DontFragment` elles ne multiplient pas les tables ; les enfants ordonnés
  existent ; dans 4.2, des détails de stockage du parent ont changé [source : releases/latest ci-dessus ;
  notes de 4.1.0 par le miroir https://sourceforge.net/projects/flecs.mirror/files/v4.1.0, lues
  en résumé] ; **le texte de l'annonce 4.1 était inaccessible (erreur 403)** [source : tentative de lecture].
- Bevy : depuis la 0.16, `ChildOf`/`Children` sont des **relations** : le côté « cible » tient la liste
  inverse, maintenue par des crochets ; un PR de janvier 2025 a ajouté des relations un-à-plusieurs
  qui ne fragmentent pas, le plusieurs-à-plusieurs étant « prévu » [source : résumé de recherche
  sur https://doc.qu1x.dev/bevy_trackball/src/bevy_ecs/relationship/mod.rs.html et le PR cité ;
  [non vérifié] : l'état exact en 0.20 n'est pas dans l'annonce].
- Notre design : une seule relation, `ParentLink` + `HierarchyLinks` (liens chaînés), plus des champs
  `entity_ref` dans les composants, plus `ObjectLink` entre documents [source : design §3.3, §3.12].
  Rien pour « qui me vise ? », rien pour le nettoyage quand la cible meurt (une référence devient
  `Stale`, §3.3).

**Pourquoi ça compte.** Joints de physique, cibles d'IA, objets tenus, inventaire, groupes de
réplication (`ReplicationGroup`, §3.13), appartenance à un canal serveur (P9b) sont tous des
relations [inférence]. Les écrire à la main dans chaque module donne des index inverses
incohérents au moment d'une destruction, et un ordre de nettoyage qui change avec les threads —
exactement ce que le design veut éviter. **Écart, voir R2.**

### 2.7 Hiérarchie et propagation du placement

- Bevy : le suivi des arbres immobiles par un bit « sale » qui remonte aux ancêtres, pour sauter
  les sous-arbres propres ; **coupé au-delà de 30 % d'entités en mouvement** (0.18.1), réglable ;
  activé par défaut en 0.19 ; version parallèle en trois étages avec des ensembles de bits
  atomiques [source : https://docs.rs/crate/bevy_transform/0.19.0/source/src/systems.rs et
  https://docs.rs/crate/bevy_transform/latest/source/src/systems.rs].
- Flecs : `cascade`, parcours par profondeur par groupes de requête [source : Queries.md].
- Unity : matrice 4×4 par entité, échelle non uniforme à part (`PostTransformMatrix`) [source : page
  Unity citée par le design §3.12, non relue].
- Notre design : table de hiérarchie en ordre de parcours, deux formes (arbres sales, niveaux)
  **choisies à chaque pas par un coût étalonné sur la machine**, résultat identique au bit près,
  placement global **affine** (cisaillement gardé) [source : design §3.12].

**Lecture.** Notre propagation est **au-dessus** de Bevy sur trois points : le point de croisement
est étalonné sur la machine au lieu d'un seuil de 30 % écrit en dur ; il n'y a pas de bit sale à
remonter (la table est déjà en ordre) ; le cisaillement est porté. **Déjà au meilleur niveau.**
Reste un pari de forme (positions, 2.10).

### 2.8 Réflexion

- `bevy_reflect` 0.20 : registre rempli au démarrage ; compilation par type 58,0 ms contre 11,1 ms
  pour `serde`, 12,2 ms pour `facet` (200 types, profil dev, incrémental, machine chargée) [source :
  design §12, Q-ECS8 ; banc du dépôt, MacBook Pro M2 Max, pas au repos].
- `facet` : descripteurs constants ; versions 0.x qui changent souvent (0.44.5 est la plus récente
  vue dans les résultats ; le design cite 0.46.5) [source : https://docs.rs/crate/facet/0.44.5/source/Cargo.toml ; le design
  écrit 0.46.5, **je n'ai pas vu cette version**] ; licence [non vérifié].
- Le langage lui-même : objectif de projet « réflexion et `comptime` » **accepté, 2026 à 2028, expérimental**,
  avec point de contact Oliver Scherer ; son but est la réflexion à la compilation par `const fn`, de
  sorte qu'une sérialisation marche sans macro de dérivation ; les bibliothèques `bevy_reflect` et
  `facet` seraient les cas d'essai ; à fin avril 2026, « aucun changement » depuis le rapport précédent [source :
  https://rust-lang.github.io/goals/2026/reflection-and-comptime.html et
  https://blog.rust-lang.org/2026/05/18/project-goals-2026-04/].

**Lecture.** Notre choix (descripteurs statiques à nous, aucun registre au démarrage, un seul
lecteur) est **le meilleur des quatre pour nos besoins** (versions de type, réplication, genres) et
le seul à tenir le budget de compilation de `serde` [source : design §10, §12 ; mesure du banc]. Le
risque est de **rester collé à une macro** : si la réflexion du compilateur arrive, il faut pouvoir
remplacer la dérivation sans toucher aux cinq consommateurs. Voir R10.

### 2.9 Photo du monde et retour en arrière

**Ce que c'est.** Garder de quoi revenir quelques pas en arrière et rejouer, pour corriger une
prédiction fausse (client) ou rejouer une partie.

- **GGRS** (0.10) : le moteur demande trois choses au jeu — sauver l'état, charger l'état, avancer
  d'un pas ; **c'est au jeu de savoir sauver** [source : https://docs.rs/ggrs/latest/ggrs/enum.GgrsRequest.html].
  Notre design fait déjà mieux : le monde sait photographier seul.
- **Photon Quantum** : « Quantum fait toujours un retour en arrière et re-simule » ; deux copies par
  pas, une vérifiée, une prédite ; mode de copie `Full` (**défaut**, copie tous les blocs de
  composants) ou `Diff` (copie les blocs « écrits depuis la dernière copie ») [source :
  https://doc.photonengine.com/quantum/current/manual/frames]. La page ne donne aucun chiffre. Les
  calculs de Quantum évitent les virgules flottantes divergentes d'un matériel à l'autre [source :
  https://blog.photonengine.com/the-evolution-of-deterministic-multiplayer-photon-quantum-now-a-unity-verified-solution/ ;
  la forme exacte (virgule fixe) n'est pas dans ce que j'ai lu, [non vérifié]].
- Bibliothèques « Massive » et brevets cités par la recherche : anneau d'états copiés entiers, et
  suivi de modifications pour des copies partielles [source : résumé de recherche, non relu en
  détail ; non cité dans les recommandations].
- Ce que Quantum garde en `Full` par défaut montre que **la copie partielle n'est pas toujours
  gagnante** : à partir d'une certaine part de données changées, copier tout est plus simple et
  plus régulier [inférence].

**Notre design.** Photo **à la ligne** (ombre par colonne, segments par pas, cimetière des entités
détruites), seulement pour les types `predicted`, nulle quand la fenêtre vaut zéro [source : design §3.17.2].
C'est **plus fin que le mode `Diff` de Quantum (par bloc)** et plus complet que GGRS. Le design a
écarté la copie complète et le journal d'annulation avec de bons arguments (§11). **Ce qui manque** :
le chemin « tout un bloc d'un coup » quand beaucoup de lignes ont changé, que Quantum garde par
défaut. Voir R5.

### 2.10 Grands mondes : `f64`, origine flottante, cellules entières

- **Notre choix** : positions absolues en `f64`, pas de déplacement d'origine ; surcoût du témoin
  1,67, 1,53 et 1,30 fois le `f32` sur trois boucles à 1 048 576 positions [source : design §3.12, Q-ECS7 ;
  banc du dépôt, M2 Max, pas au repos].
- `big_space` (greffon pour Bevy) : positions en **cellules entières** + décalage `f32` ; l'entier
  `i64` couvre environ 19,5 millions d'années-lumière, avec une précision au pire de 0,5 mm ; des
  « repères imbriqués » pour les surfaces de planètes [source : https://github.com/aevyrie/big_space,
  README ; chiffres repris par résumé de recherche ; le tableau de versions du README est
  incohérent avec docs.rs, **je n'ai pas vérifié la version actuelle**]. Licence [non vérifié].
- Calcul [inférence, arithmétique] : un `f64` a 53 bits de mantisse ; entre 2⁴² et 2⁴³ unités de
  l'origine, le plus petit pas est de 2⁻¹⁰, soit 0,00098 unité (juste sous le millième du design) ;
  à partir de 2⁴³ ≈ 8,8·10¹² (la plage que le design annonce), il passe à 2⁻⁹ ≈ 0,002 unité. Le
  « pas inférieur au millième » du design (§3.12) ne tient donc que si la plage est lue comme ±2⁴²,
  pas ±8,8·10¹² : **à faire vérifier par l'architecte** (le test d'exactitude à 2⁴² est, lui, juste).
- Déterminisme : l'arithmétique `f64` de base (+, −, ×, ÷, racine) est identique sur les processeurs
  conformes à la norme IEEE 754 ; ce qui diverge est la **fusion multiplication-addition**, les
  **fonctions `sin`/`cos`/`exp` de la bibliothèque de la plateforme** (une unité du dernier chiffre
  d'écart entre macOS, glibc, MSVC et wasm, selon la documentation d'une bibliothèque tierce), et les
  motifs de NaN [source : https://docs.rs/alice-det-math et https://bugnet.io/blog/how-to-debug-floating-point-determinism-across-platforms ;
  sources de qualité moyenne]. Rapier garantit un résultat identique d'une machine à l'autre
  **seulement** avec sa fonction `enhanced-determinism`, sur des plateformes IEEE 754, sans sa
  largeur SIMD 8 voies, et en n'appelant pas `sin`/`cos` du langage [source :
  https://rapier.rs/docs/user_guides/rust/determinism/]. Rust ne fusionne pas `a*b+c` de lui-même,
  la fusion étant demandée par `mul_add` [non vérifié : je n'ai pas trouvé la page de référence].
- Autre voie : la **virgule fixe** (entiers) donne le même résultat partout par construction,
  c'est le choix des moteurs de rejeu strict [source : https://github.com/mas-bandwidth/fixed, qui
  la propose en bibliothèque ; l'usage par Quantum est [non vérifié]].

**Lecture.** `f64` + fonctions mathématiques à nous reste le meilleur compromis **si** l'on prouve
le résultat identique d'une architecture à l'autre par un test en continu (R6). La cellule entière
n'est pas nécessaire pour la portée (`f64` couvre l'objectif du design), mais c'est un point de
comparaison à mesurer pour la vitesse (partie 7, B8).

### 2.11 Beaucoup de cœurs, faux partage et caches

- `CachePadded` de `crossbeam-utils` : alignement de 128 octets sur x86-64, aarch64 et powerpc64
  (« sur les Intel modernes, le préchargeur spatial tire les lignes de 64 octets **par paires** »),
  32 sur arm, mips, mips64, sparc et hexagon, 16 sur m68k, 256 sur s390x, 64 ailleurs ; « une
  estimation raisonnable, pas garantie » [source : https://docs.rs/crossbeam-utils/latest/crossbeam_utils/struct.CachePadded.html].
  **Le design (128 octets en constante sur aarch64 et x86-64) suit cette pratique** [source : design §3.5].
- Apple Silicon : `hw.cachelinesize` rend 128 [source : https://cpufun.substack.com/p/more-m1-fun-hardware-information ;
  le changement du runtime Go, https://go.googlesource.com/sys/+/20c2bfdbfe249b02ea905477d7cff52673dadfa2 ] ; mais des
  commentateurs disent que la ligne du cache L1 serait de 64 octets et que 128 vient du L2 [source : fil de
  discussion cité par les résultats, https://hn.svelte.dev/item/45216327] — **non tranché** ; le choix prudent de 128 reste bon.
- Cache de données de premier niveau par cœur : Zen 5 et Golden Cove 48 Kio ; cœur performance
  d'Apple M4 128 Kio [source : https://www.hwcooling.net/en/zen-5-amds-most-innovative-core-since-the-original-zen-analysis/5/
  et https://en.wikipedia.org/wiki/Zen_5, pour Zen 5 ; le reste par des sources secondaires, [non
  vérifié]]. La règle de taille de bloc du design (une fraction du L1 lu sur la machine) s'adapte à
  chacune.
- Nombre de cœurs : un Threadripper PRO 9995WX a 96 cœurs et 192 fils ; un EPYC 9965 a 192 cœurs et 384
  fils [source : https://www.tomshardware.com/pc-components/cpus/amd-announces-threadripper-hedt-and-pro-9000-series-cpus-96-cores-and-192-threads-for-desktops-and-workstations
  pour le premier ; comparaison de https://technical.city/en/cpu/EPYC-9965-vs-Ryzen-Threadripper-PRO-9995WX pour le second]. La
  machine du mainteneur a 8 cœurs performance et 4 cœurs efficacité : **elle ne peut pas montrer ce qui
  casse au-delà de 12 fils** [source : design §12 pour la machine ; inférence pour la conclusion].

### 2.12 Mesure du SIMD sans `unsafe`

- Le design constate de l'auto-vectorisation NEON dans le code machine d'un essai [source : design §3.5, §8].
- `std::simd` est **toujours instable** (nightly seulement) à fin 2026 [source : https://doc.rust-lang.org/std/simd et
  résumé de recherche daté de 2026, non relu entier].
- Depuis Rust 1.86, une fonction **sûre** peut porter `#[target_feature]`, mais seule une fonction qui porte la même
  option peut l'appeler sans `unsafe` ; depuis une fonction ordinaire, il faut un bloc `unsafe` « sous la
  responsabilité de l'appelant » [source : https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/].
- Des bibliothèques de portabilité existent (`wide` pour la stable ; `fearless_simd`, version 0.7 publiée
  le 2026-08-10, qui annonce une 1.0) [source : https://linebender.org/blog/fearless-simd-0-7/ ; résumé de recherche] ;
  leur `unsafe` interne et leur licence ne sont pas vérifiés [non vérifié].

**Conséquence.** Sur x86-64, le code compilé par défaut vise le niveau de base SSE2 (128 bits) : une boucle
qui se vectorise en NEON sur Apple se vectorise en SSE2, **pas en AVX2** [inférence ; le comportement du
compilateur par défaut est de notoriété publique, je n'ai pas relu la page]. Voir R7.

### 2.13 Ce que fait déjà au meilleur niveau le design (liste courte)

1. Détection de changement à quatre niveaux sans passe périodique (2.4).
2. Ordre d'application des changements différés fixé par le monde, indépendant des threads (2.5).
3. Entités en attente remplacées dans l'ordre d'application (2.5).
4. Propagation de la hiérarchie choisie par un coût étalonné, cisaillement porté (2.7).
5. Photo à la ligne et cimetière des entités détruites (2.9).
6. Aléa sans état par fonction à compteur (famille de Philox, SC11) [source : design §8, citation de Salmon et al., 2011 ; non relue].
7. Réflexion statique à nous (2.8).
8. Aucun état global dans le monde ; plusieurs mondes par processus.

Ces points sont, au mieux de ce que j'ai lu, plus avancés que chacun des moteurs du tableau 2.1 **sur le papier** ;
aucun n'est encore mesuré sur le vrai code.

---

## 3. Ce qui fera de nous les meilleurs : la combinaison recommandée

1. **Garder la colonne vertébrale du design** : archétypes en blocs, un magasin par type, versions à
   quatre niveaux, ordre d'application déterministe, photo à la ligne.
2. **Reprendre aux autres cinq idées qui manquent** : relations avec index inverse (Flecs, Bevy),
   opérations en masse par requête (Unity, Bevy 0.20), groupement par clé (Flecs), copie par bloc quand
   c'est plus simple (Quantum `Full`), `ordre faible` (Bevy 0.20).
3. **Corriger deux risques propres à notre forme** : la contention de compteurs partagés sur beaucoup de
   cœurs ; le déterminisme d'une architecture à l'autre.
4. **Rester honnête sur les paris** : le stockage (derrière `hecs` dans notre témoin) ; la forme des
   positions ; les gains sur beaucoup de cœurs, que la machine du mainteneur ne peut pas mesurer.

Ce qui reste un pari et se règle par un banc : voir la partie 7.

### Les dix recommandations

| # | Recommandation (une ligne) | Lot |
|---|----------------------------|-----|
| R1 | Ne pas faire écrire à chaque tâche la même ligne de cache : écrire la version de type **seulement si elle diffère**, et prendre l'emprunt du magasin **une fois par nœud** | L3, L4, L6 |
| R2 | Une relation entité–entité de première classe : cible unique ou liste, **index inverse** tenu par le monde, **règle de nettoyage déclarée**, sans fragmenter les archétypes | L3, L5, L7 |
| R3 | Opérations **en masse par requête** : détruire, ajouter, retirer, créer N depuis un modèle, au niveau du bloc | L5 |
| R4 | **Groupement de requêtes par clé** et itération d'un seul groupe (cellules, profondeur, classes de détail) | L4, L7 |
| R5 | Photo : choix **par bloc ou par ligne** selon une part étalonnée, avec chemin « tout le bloc » | L10, L11 |
| R6 | **Déterminisme d'une architecture à l'autre** : mathématiques à nous pour tout ce qui est prédit ou répliqué, et un test en continu qui compare les empreintes sur x86-64 et arm64 | L5, L10 |
| R7 | **SIMD par plateforme** : niveau de build plus haut sur x86-64, sans `unsafe` chez nous, avec un constat du code machine en continu | L4, L7, L9 |
| R8 | Déplacer des entités **d'un monde à un autre** (canaux serveur, hôte apparié, zones) en réutilisant `CreationBatch` et les colonnes détachées | L5 |
| R9 | Stockage : ne pas basculer à `hecs` avant d'avoir essayé **les trois astuces qui lui donnent son avance** ; ajouter un témoin « `hecs` + nos marques » | L3, L9 |
| R10 | Réflexion : fixer un **contrat de forme** indépendant de la dérivation, pour qu'une réflexion du compilateur puisse la remplacer plus tard | L1, L2 |

---

## 4. Ce que le design doit prévoir dès maintenant, lot par lot

Note : le plan n'a pas de lot `ecs-L0` ; la crate naît dans `core-L0` et `ecs-L3` (coquilles) [source :
`docs/plan/P1-lots.md` §1.4]. Les lots sont donc `ecs-L1` à `ecs-L11`. Pour chaque lot : ce qu'il fait, ce que
l'état de l'art ferait mieux, le changement proposé, sa preuve. « Déjà au niveau » quand rien ne manque.

### ecs-L1 — réflexion (`t3dd_reflect`)

- **Ce que le lot fait.** Descriptions statiques de types, lecteur à événements, écrivain, adaptateurs `serde` [source : design §3.14].
- **Ce que l'état de l'art ferait mieux.** Rien aujourd'hui (2.8) : la nôtre est la plus rapide à compiler et la seule à porter les versions
  de type et la réplication. Un seul risque : être collée à la macro.
- **Changement proposé (R10).** Écrire au design que `TypeDesc` est un **contrat de données** (versions, forme, genres) dont
  la source peut être la macro, **ou plus tard** la réflexion du compilateur ; interdire que `ReflectReader` ou l'écrivain lisent autre chose que `TypeDesc`.
- **Preuve.** Test : un `TypeDesc` écrit à la main (sans dérivation) passe les tests du lecteur et de l'écrivain ; bancs `bench/reflect` et `bench/macros-expansion`
  [source : design §12]. Suivi de l'objectif de projet de Rust (2.8) à chaque fin de chantier [source : page des objectifs].

### ecs-L2 — `#[derive(Reflect)]`

- **Ce que le lot fait.** La dérivation (syn 3, quote, proc-macro2).
- **État de l'art.** `syn` 3 est déjà dans l'arbre par `serde_derive` [source : design §10 ; versions lues sur le registre le 2026-11-17, non relues].
  **Déjà au niveau.**
- **Changement proposé.** Aucun. Garder le budget de 11,1 ms par type (celui de `serde`, banc, machine chargée) et le refaire sur machine
  au repos avant de l'écrire comme seuil.
- **Preuve.** `bench/macros-expansion`.

### ecs-L3 — monde, entités, stockage, identités, empreintes

- **Ce que le lot fait.** Table des entités, entités en attente, archétypes, magasins par type, magasin par clé, commutateurs, colonnes
  détachées, empreintes, `WorldCells`, manifeste complet [source : design §14, L3].
- **Ce que l'état de l'art ferait mieux.**
  1. La lecture par handle : `hecs` ne fait que deux niveaux d'accès là où le témoin en fait plus (2,37 fois à 1 000 000, [source : design §12 ;
     témoin du banc, M2 Max, pas au repos]). Piste (R9) : une « vue préparée » par requête (table archétype → bloc, résolue une
     fois par exécution) ; mettre dans l'entrée de la table des entités, **à la place de** `archetype`, un index d'archétype dense
     et rendre la table archétype → colonne contiguë par type ; c'est ce que le second tour prévoit déjà [source : design §12, « second tour »].
  2. Les relations (R2) : prévoir dès L3 le magasin « par clé » qui porte l'index inverse et un genre de réflexion `relation`
     (comme `entity_ref`), pour que L5 et L7 n'aient pas à rouvrir le registre.
  3. Les entités entre mondes (R8) : dire que `CreationBatch` et les colonnes détachées sont aussi la forme de **sortie** d'un
     monde (extraction).
- **Changement proposé.** (a) R9 ; (b) un genre `relation` dans `TypeDesc` ; (c) `World::extract` en plus de `apply_creation_batch`.
- **Preuve.** Second tour de `prep-ecs` (lecture par handle, A3) ; test `extract_apply_roundtrip` (deux mondes, mêmes empreintes) ;
  banc `bench/ecs-structure` (extraction de 10⁵ entités).

### ecs-L4 — changements et requêtes

- **Ce que le lot fait.** Versions à quatre niveaux, tranches suivies, rebasage, activations, `written_in`, journal, requêtes à
  correspondance incrémentale [source : design §14, L4].
- **Ce que l'état de l'art ferait mieux.**
  1. **R1 — contention.** La version de type est « écrite par une tâche qui a vraiment changé une ligne, sur la ligne de cache du compteur
     d'emprunt » (§3.6). Avec 96 ou 192 fils qui écrivent la même ligne, chaque écriture invalide la ligne chez tous les autres. Toutes les
     tâches d'un même nœud écrivent **la même valeur** (le rang du nœud) : on peut lire d'abord, et écrire seulement si la valeur diffère —
     une seule invalidation par nœud et par type au lieu d'une par tâche [inférence, fondée sur le fait que les écritures sont identiques ;
     la contention sur beaucoup de cœurs est un phénomène connu, non mesuré ici].
  2. **R4 — groupement.** Requête avec `group_by(clé)` : les tables sont rangées par numéro de groupe, l'itération peut viser un seul groupe
     (source : Flecs, 2.3). Sert la propagation par niveaux (§3.12), les cellules (P6), les classes de détail.
  3. Marque par colonne : Bevy 0.20 en fait une option par composant parce qu'elle coûte à l'écriture ; notre type, colonne, bloc, ligne
     est déjà plus fin, avec le niveau « type » qui évite de lire les colonnes. **Déjà au niveau.**
- **Changement proposé.** R1 (lecture avant écriture sur la version de type) ; R4 (`group_by`).
- **Preuve.** B1 (contention) et B4 (groupes) de la partie 7 ; `written_in_allocates_nothing` et les tests de marquage existants restent.

### ecs-L5 — différé, `CreationBatch`, ressources, événements, commandes envoyées, aléa

- **Ce que le lot fait.** Voies par participant, clé par rang de bloc, entités en attente, trois nœuds d'application, `ReduceInOrder`,
  `WorldSeed` et `Random` [source : design §14, L5].
- **Ce que l'état de l'art ferait mieux.**
  1. **R3 — masse.** Unity : requête au niveau du bloc ; Bevy 0.20 : `despawn_all` (1,3 à 1,7 fois sur Ryzen 9 9950X3D) (2.5).
     Ajouter : `destroy_matching(query)`, `add_tag_matching`, `remove_matching`, et `spawn_n_from(template, n)`. Destruction d'un
     archétype entier : rendre les blocs sans échange par ligne ; ajout ou retrait d'un composant **de taille zéro** (marqueur) :
     déplacer des blocs entiers, sans copier, quand les colonnes sont les mêmes (inférence : la taille d'un bloc dépend de l'archétype
     dans notre design, donc le déplacement de blocs ne marche que pour les marqueurs et les destructions).
  2. **R2 — nettoyage.** L'application d'une destruction doit appliquer la règle de nettoyage de chaque relation qui vise l'entité,
     **dans l'ordre fixé** (par clé), au même point d'application, sans rappel au milieu.
  3. **R8 — déplacement entre mondes.**
  4. **R6 — mathématiques de l'aléa et des sommes.** `Random` est une fonction à compteur : indépendante de l'architecture si elle
     n'emploie que des entiers (à vérifier dans `t3dd_math`, §3.8 de `core.md`).
- **Changement proposé.** R2, R3, R8 ajoutés à la liste des contenus ; un test `bulk_matches_per_entity` (même empreinte par masse et
  par entité).
- **Preuve.** `same_world_any_machine` étendu aux opérations en masse et aux relations ; B2 et B7 de la partie 7.

### ecs-L6 — systèmes, accès, nœuds, macros

- **Ce que le lot fait.** `SystemDecl`, accès, `conflicts`, nœuds, macros, attributs `predicted` [source : design §14, L6].
- **Ce que l'état de l'art ferait mieux.**
  1. **R1 — emprunt par nœud.** Le design a déjà prévu la variante « la prise du magasin passe au nœud, une fois par exécution » (Q-ECS10,
     DEC-130). Sur beaucoup de cœurs, c'est la bonne : chaque tâche qui prend l'emprunt partagé fait une écriture atomique sur la
     même ligne [inférence]. Je recommande de l'écrire comme **défaut** et de garder la forme actuelle comme repli mesuré.
  2. **Ordre faible.** Bevy 0.20 offre `before_weak`/`after_weak` : l'ordre ne vaut que si les deux systèmes ont des accès en conflit
     [source : bevy.org/news/bevy-0-20]. Notre ordonnanceur ordonne déjà selon les conflits ; ajouter un `order` « faible » évite de
     sérialiser sans raison deux systèmes indépendants que l'auteur a ordonnés « pour être sûr ».
  3. Mélange aléatoire de l'ordre : **déjà présent** (`tasks.test.shuffle_seed`) [source : design §8].
- **Changement proposé.** R1 (prise au nœud par défaut) ; `order = weak` en option.
- **Preuve.** B1 ; test `weak_order_keeps_independent_systems_parallel` ; `bench/ecs-scaling` (C-4).

### ecs-L7 — placement, hiérarchie, propagation

- **Ce que le lot fait.** `Placement`, `GlobalPlacement` affine, table de hiérarchie, deux formes de propagation étalonnées [source : design §3.12].
- **État de l'art.** Plus avancé que Bevy 0.19 (2.7). **Déjà au niveau.**
- **Ce que l'état de l'art ferait mieux.** (1) `group_by` pour la forme « par niveaux » : la profondeur devient la clé de groupe (R4), au lieu d'un
  parcours à écrire à la main. (2) Pour le SIMD sur x86-64, voir R7 : la multiplication de matrices 3×3 en `f32` est la boucle chaude de
  la propagation. (3) Un point de comparaison honnête : la forme de Bevy (bit sale remontant) comme **troisième forme témoin** dans le banc
  `ecs-hierarchie`.
- **Changement proposé.** R4 et R7 ; un témoin « bit sale » dans le banc.
- **Preuve.** `propagation_forms_agree` (existant) ; `bench/ecs-hierarchie` avec la forme de Bevy en témoin ; B8 pour la forme des positions.

### ecs-L8 — commandes, réglages, démonstration

- **Ce que le lot fait.** Commandes `entity.*`, `component.*`, `world.*`, `system.*` ; `WorldRead`, `WorldAccess` [source : design §3.16].
- **État de l'art.** Sans objet côté moteurs ECS.
- **Changement proposé.** Les ajouts de R2, R3 et R8 sont des actions du moteur : règle 3 (tout est pilotable) exige leur commande
  (`entity.relate`, `entity.unrelate`, `world.destroy_matching`, `world.extract`) et leur réglage (règle de nettoyage par type de
  relation, règle 4).
- **Preuve.** Test de parité (C-8) et de couverture (C-9) [source : design §12].

### ecs-L9 — six bancs

- **Ce que le lot fait.** `ecs-scaling`, `ecs-structure`, `ecs-changement`, `ecs-hierarchie`, `reflect`, `macros-expansion` [source : P1-lots].
- **Ce que l'état de l'art ferait mieux.** Les bancs publics sont périmés (2.1). Il faut **publier une table complète** avec matériel, versions et
  commande, et le dire.
- **Changement proposé.** Ajouter les charges de la partie 7 : contention (B1), opérations en masse (B2), groupes (B4), formes de positions
  (B8), comparateurs `hecs` et `bevy_ecs` sur les **mêmes charges** que `ecs_bench_suite` pour garder un lien avec la littérature
  (insertion, parcours simple, parcours fragmenté, ajout et retrait).
- **Preuve.** Le banc lui-même ; condition : **machine au repos** (la mesure du 2026-11-18 ne l'était pas).

### ecs-L10 — photo du pas et retour en arrière (option `rollback`)

- **Ce que le lot fait.** Ombre par colonne prédite, segments par pas, cimetière, `rollback_to`, plancher [source : design §3.17.2].
- **Ce que l'état de l'art ferait mieux.** Quantum garde la copie **complète** par défaut et offre la copie par blocs ; nous n'avons que la
  copie par ligne. À partir d'une certaine part de lignes marquées, copier le bloc entier est plus rapide (un `memcpy` linéaire) que de
  comparer et pousser ligne par ligne [inférence].
- **Changement proposé (R5).** Au nœud de photo, choisir par bloc : si la part de lignes marquées dépasse un seuil **étalonné au démarrage**
  (comme la propagation, §3.12), copier le bloc ; sinon copier les lignes. Écrire aussi **R6** : la photo ne sert qu'à la condition
  que la resimulation redonne le même résultat sur toutes les architectures.
- **Preuve.** `snapshot_restore_roundtrip` (existant) + `bench/ecs-instantane` avec les trois formes (L11) ; test inter-architectures (R6).

### ecs-L11 — banc de la photo

- **Ce que le lot fait.** `bench/ecs-instantane`, cibles de §3.17 [source : P1-lots].
- **Changement proposé.** Les axes : 0,1 %, 1 %, 10 %, 50 %, 100 % de lignes prédites changées ; formes : ligne (design), bloc, hybride,
  copie complète (Quantum `Full`) ; mesure de la bande passante mémoire de la machine comme plafond ; 2 000 à 20 000 entités prédites.
- **Preuve.** Rapport du banc, avec le point où chaque forme gagne (DEC-130 : combiner si chacune gagne ailleurs).

---

## 5. Par plateforme

| Sujet | Machine du mainteneur (exemple) | x86-64 (PC, Xbox, serveurs) | ARM serveur et mobile | Ce qu'il faut écrire |
|-------|---------------------------------|------------------------------|-----------------------|----------------------|
| **Ligne de cache** | `sysctl` rend 128 [source : cpufun et Go, 2.11] ; le L1 pourrait avoir 64 [non tranché] | 64 octets, mais le préchargeur tire des **paires** : alignement prudent de 128 [source : crossbeam] | 64 pour la plupart [non vérifié] ; 128 prudent | garder la constante de 128 ; **ne pas la prendre pour la taille d'un bloc** ; la valeur lue au démarrage sert seulement à signaler un écart (`memory.cache_line_larger`) |
| **Cache L1 de données** | 128 Kio par cœur performance (M4, [non vérifié] pour le M2 Max, le design dit 128 Kio lu) | 48 Kio sur Zen 5 et Golden Cove ; 32 Kio sur les cœurs plus anciens [source : hwcooling, 2.11] | non lu | la règle `ecs.chunk.l1_fraction` suffit ; **le banc doit être refait sur un PC** : les chiffres du M2 Max (blocs de 64 Kio) ne disent rien d'un bloc de 16 à 24 Kio |
| **SIMD** | NEON 128 bits, constaté | SSE2 par défaut ; AVX2 si le niveau de build le permet ; AVX-512 sur certains [non vérifié] | NEON ; SVE sur certains serveurs [non vérifié] | R7 : un niveau de build plus haut (x86-64-v3) **choisi au lancement**, sans `unsafe` chez nous ; la chaîne `target_feature` sûre demande `unsafe` à l'appel (1.86) ; bibliothèque de portabilité seulement après la recherche de DEC-083 |
| **Nombre de cœurs** | 8 + 4 | jusqu'à 96 cœurs (Threadripper PRO 9995WX) et 192 (EPYC 9965) [source : 2.11] | grappes de dizaines à centaines de cœurs [non vérifié] | R1 (contention) ; plages contiguës déjà conseillées ; `tasks.range_affinity` seulement sur Linux et Windows (le design le dit) |
| **Pages mémoire** | 16 Kio | 4 Kio (grandes pages en option) | 4 ou 16 Kio | le magasin par clé lit la page au démarrage (déjà) ; grandes pages pour la table des entités : [inférence] à mesurer sous Linux, non faisable sur macOS |
| **Atomiques** | rapides (extensions modernes) | `lock` : correct mais cher sous contention | **sans extension LSE, un `fetch_add` devient une boucle** [non vérifié] | R1 règle les deux ; à vérifier pour les cibles ARM sans LSE |
| **Ordre mémoire** | faible (ARM) | fort (x86-64) | faible | un test qui passe sur ARM **et** x86-64 ; l'ordre faible révèle des erreurs que x86-64 cache [inférence] |
| **Flottants** | IEEE 754 | IEEE 754, SSE2 | IEEE 754 | R6 : empreintes comparées sur x86-64 et arm64 |
| **Web (WebAssembly)** | — | — | un seul fil dans la page | déjà prévu (§8, export web) |

**Règle de lecture.** Cette table dit ce qui est écrit et ce qui est conçu sans être mesuré (DEC-148) : **la machine du
mainteneur ne mesure que la première colonne**. Tout le reste se dit « conçu, non mesuré » dans le rapport de chantier,
avec le test qui le mesurera quand un PC, un serveur ou un portable ARM sera disponible.

---

## 6. Où le reste se range dans le plan

| Recommandation | Chantier qui la porte | Remarque |
|----------------|-----------------------|----------|
| R1 | P1, `ecs-L4`, `ecs-L6` | doit être au design avant validation (écriture de la version) |
| R2 | P1 (forme), P5 (joints), P9 (groupes), P9b (canaux) | la forme dans P1 évite de rouvrir `TypeDesc` plus tard |
| R3 | P1, `ecs-L5` | utile à P3 (scènes denses), P6 (déchargement de cellules) |
| R4 | P1 (`group_by`), P6 (cellules), P3 (détail) | |
| R5 | P1, `ecs-L10`, `ecs-L11` | l'option `rollback` reste sans coût quand elle est éteinte |
| R6 | P1 (test), P9 (utilisation) | un test dans la CI, rien à coder dans le jeu |
| R7 | P1 (`t3dd_math`), P2 (rendu), P5 (physique) | la décision sur le niveau de build touche toute la livraison |
| R8 | P1 (`ecs-L5`), P9b (serveurs) | |
| R9 | P1, second tour de `prep-ecs` | décision DEC-128 déjà prise ; l'étude ne la change pas |
| R10 | P1 `ecs-L1` ; suivi à chaque chantier | |

---

## 7. Bancs de préparation à écrire avant de choisir

Chaque banc est à lancer **un seul à la fois**, sur machine au repos, avec le matériel, la commande et le commit au rapport. Je ne les
lance pas ; je ne publie aucun chiffre de moteur ici.

| Banc | Question | Charge | Règle de décision (DEC-103, DEC-130) |
|------|----------|--------|---------------------------------------|
| **B1 `prep-ecs-contention`** | R1 : lecture avant écriture de la version de type, et emprunt par nœud, gagnent-ils ? | de 1 au nombre de fils de la machine, tâches de 1 bloc et de 64 blocs ; trois formes : écriture directe, lecture puis écriture, case par participant fusionnée à la barrière | la forme la plus rapide au-delà du bruit à tous les nombres de fils ; **à publier avec le nombre de fils maximal atteint : 12 sur la machine de référence, ce qui ne dit rien de 96** |
| **B2 `prep-ecs-masse`** | R3 : destruction, ajout, retrait par requête contre par entité | 10⁵ et 10⁶ entités, 3 formes d'archétype, marqueur et composant de 16 octets | masse retenue si plus rapide au-delà du bruit ; temps du pire pas publié |
| **B3 `prep-ecs-photo-grain`** | R5 : ligne, bloc, hybride, complète | 0,1 à 100 % de lignes changées ; blocs de 16, 64, 256 Kio | seuil étalonné ; combinaison si chaque forme gagne quelque part |
| **B4 `prep-ecs-groupes`** | R4 : parcours d'un groupe contre parcours filtré | 10⁶ entités en 1 000 cellules ; profondeur de 1 à 6 | `group_by` retenu si plus rapide au-delà du bruit |
| **B5 `prep-ecs-xarch`** | R6 : empreintes identiques sur arm64, x86-64 et WebAssembly | le script du test d'invariance (100 pas) avec fonctions mathématiques de `t3dd_math` | test de CI, pas un banc de vitesse ; échec = bloquant pour tout type `predicted` |
| **B6 `prep-ecs-simd`** | R7 : code machine des boucles de bloc pour `x86-64` de base et `x86-64-v3` | tranches brute et suivie, pose `f64`, somme par paires | constat du code machine (instructions larges présentes) ; vitesse seulement sur un PC |
| **B7 `prep-ecs-relations`** | R2 : coût de l'index inverse et du nettoyage | 10⁵ entités visant la même cible puis détruite ; relation fragmentante (une paire = un archétype) contre magasin par clé | le magasin par clé retenu s'il bat la forme fragmentante au-delà du bruit ; sinon la combinaison |
| **B8 `prep-ecs-positions`** | suite de Q-ECS7 : `f64` en une colonne, trois colonnes, et « cellule `i64` + décalage `f32` » | intégration, distance, propagation, publication ; 65 536 et 1 048 576 positions ; **pas de chiffre retenu sans machine au repos** | la forme la plus rapide au-delà du bruit **sur chaque boucle** ; sinon deux formes au choix du composant |
| **B9 `prep-ecs-classique`** | lier nos mesures à la littérature | les sept charges de `ecs_bench_suite` (insertion de 10 000, parcours simple, fragmenté, ordonnancement, calcul lourd, ajout/retrait) avec `bevy_ecs`, `hecs`, le témoin | publier le tableau ; **aucun seuil**, c'est un point de référence |

---

## 8. Ce qui n'est pas vérifié

- **Flecs.** L'annonce de la 4.1 (page Medium) m'a répondu 403 ; la page des versions affiche « 04 Nov » **sans année** ; ce que j'ai lu
  de la 4.2 est une liste de changements sans chiffre ni matériel. Je n'ai pas lu le stockage `Parent` ni les enfants ordonnés de la 4.2 en
  détail. La licence de Flecs est écrite de mémoire.
- **Bevy.** L'annonce 0.20 ne parle pas des relations ; leur état en 0.20 est [non vérifié]. Les affirmations du design sur l'ordre des files de threads de
  Bevy et sur ses marques à 32 bits viennent de la lecture du source par l'architecte ; je ne les ai pas refaites. La date du 8 octobre 2026
  pour la 0.20 n'a pas été relue par moi (docs.rs donne le 28 octobre pour la 0.20.1).
- **Unity.** Les pages `ArchetypeChunk.DidChange` et du tampon de commandes (`ParallelWriter`) sont citées d'après le design, non relues. Le matériel du banc
  « Optimize structural changes » n'est pas donné ; la licence du paquet est de mémoire.
- **Photon Quantum.** Je n'ai pas lu la page du point fixe ni de la configuration « `CopyMode` » en dehors de la page « Frames » ; l'usage de la
  virgule fixe est [non vérifié] ; la licence est de mémoire.
- **EnTT.** La page du wiki n'a pas pu être lue (404 sur le fichier brut) ; je n'ai que l'article de 2019 sur les ensembles creux. Les groupes de la 3.16 sont [non vérifié].
- **Overwatch (GDC 2017).** Je n'ai pas pu lire la conférence (accès payant) ; je ne cite rien d'elle.
- **Cache et matériel.** Le L1 d'Apple M2 Max (128 Kio) est celui lu par le design ; les 128 Kio du M4 viennent de sources secondaires. La ligne de cache du L1 d'Apple est
  contestée. Les chiffres de cœurs de Threadripper et d'EPYC viennent de la presse spécialisée et d'une page de comparaison.
- **Rust et la fusion multiplication-addition** : je n'ai pas trouvé la page de référence qui dit que le langage ne fusionne jamais `a*b+c` ; c'est la
  pratique connue [non vérifié]. De même, le niveau de base de compilation x86-64 est de notoriété publique et n'a pas été relu.
- **SIMD.** L'état de `std::simd` (instable) vient de résumés de 2026, pas de la page officielle relue en entier. Le `unsafe` interne et les licences de `fearless_simd`,
  `wide`, `big_space`, `facet` ne sont pas vérifiés.
- **LSE sur ARM.** Que les atomiques deviennent des boucles sans extension est une connaissance générale, [non vérifié] ici.
- **Les contentions de beaucoup de cœurs** (R1) sont un raisonnement, pas une mesure ; elles ne se mesurent pas sur 12 fils, seulement leur tendance.
- **Mes recommandations R2 à R8** ne sont pas chiffrées pour notre moteur : aucune n'est une mesure.

---

## Questions pour le mainteneur

Chaque question a une recommandation, en premier.

### Q1 — Quatre ajouts au design avant validation : relations, opérations en masse, groupement par clé, déplacement entre mondes

Ils sont petits en code (formes déjà dans le design : magasin par clé, `CreationBatch`, colonnes détachées) mais gros en conséquences si on les
rajoute après : ils changent `TypeDesc` et le contenu de `ecs-L3`, `L4` et `L5`.

- **(a) Les ajouter tous les quatre dans P1 (recommandé).** Une relation minimale (cible unique ou liste, index inverse, nettoyage déclaré), les opérations
  en masse, `group_by`, `World::extract`. C'est ce que font Flecs et Bevy pour les relations, Unity et Bevy 0.20 pour la masse.
- (b) Seulement la masse et le groupement ; les relations et l'extraction attendent P5 et P9b. Moins de travail maintenant, mais `TypeDesc` s'ouvre plus tard.
- (c) Rien : le design reste tel quel.

### Q2 — Beaucoup de cœurs : comment prouver qu'on passe à 64 ou 192 cœurs, alors que la machine n'a que 12 ?

- **(a) Concevoir sans mesurer, avec le micro-banc B1 limité à 12 fils, la tendance publiée, et la mention « conçu, non mesuré » au rapport (recommandé).** C'est la règle de DEC-148.
- (b) Louer une machine à 64 cœurs ou plus pour une mesure ponctuelle de `bench/ecs-scaling` avant P1-fin ; un coût que le mainteneur décide.
- (c) Ne pas traiter le sujet avant P9b.

### Q3 — Déterminisme d'une architecture à l'autre pour ce qui est prédit ou répliqué

- **(a) Garder `f64` ordinaire, mais n'employer que les fonctions mathématiques de `t3dd_math` (jamais celles de la plateforme) dans les systèmes `predicted` et `replicated`, avec un
  test de CI qui compare les empreintes sur x86-64 et arm64 (recommandé).** Rapier fait ainsi.
- (b) Virgule fixe pour tout ce qui est prédit : même résultat par construction, mais un second type de position et une conversion.
- (c) Ne rien exiger : un serveur et ses clients ont la même architecture (faux dès qu'un joueur est sur console et un autre sur PC).

### Q4 — SIMD sur x86-64 : AVX2 et au-delà, sans `unsafe` chez nous

- **(a) Un niveau de build plus haut (x86-64-v3), livré à côté du niveau de base et choisi au lancement (recommandé).** Aucun `unsafe` ; coût : un second exécutable.
- (b) Une bibliothèque de portabilité enfermée dans `t3dd_math`, après la recherche écrite de DEC-083 ; plus souple, mais son `unsafe` interne et sa licence restent à vérifier.
- (c) Le niveau de base seulement : plus simple, et le moteur perd sur les PC récents ce qu'il gagne sur Apple.

---

## Sources principales (liste, avec ce qui a été lu)

- Bevy 0.20 : https://bevy.org/news/bevy-0-20/ (lue) ; `bevy_ecs` 0.20.1 : https://docs.rs/crate/bevy_ecs/latest (lue) ; `bevy_transform` : https://docs.rs/crate/bevy_transform/0.19.0/source/src/systems.rs (résumé).
- `hecs` 0.11.2 : https://docs.rs/crate/hecs/latest (lue).
- Flecs : https://github.com/SanderMertens/flecs/releases/latest, https://raw.githubusercontent.com/SanderMertens/flecs/master/docs/Queries.md, https://raw.githubusercontent.com/SanderMertens/flecs/master/docs/ComponentTraits.md (lues, partiellement) ; https://sourceforge.net/projects/flecs.mirror/files/v4.1.0 (résumé).
- Unity Entities 1.4 : https://docs.unity3d.com/Packages/com.unity.entities@1.4/manual/whats-new.html et https://docs.unity3d.com/Packages/com.unity.entities@1.4/manual/optimize-structural-changes.html (lues).
- EnTT : https://newreleases.io/project/github/skypjack/entt/release/v3.16.0 (résumé) ; https://skypjack.github.io/2019-03-21-ecs-baf-part-2-insights (lue, 2019).
- Photon Quantum : https://doc.photonengine.com/quantum/current/manual/frames (lue) ; https://blog.photonengine.com/the-evolution-of-deterministic-multiplayer-photon-quantum-now-a-unity-verified-solution/ (résumé).
- GGRS : https://docs.rs/ggrs/latest/ggrs/enum.GgrsRequest.html (lue).
- Articles : https://www.alphaxiv.org/abs/2606.14919.md (SAC '26, lu) ; https://arxiv.org/abs/2508.15264 (OOPSLA 2025, résumé seulement : les auteurs trouvent que les ECS réels laissent inexploité du parallélisme déterministe ; pas de chiffres).
- Bancs : https://github.com/rust-gamedev/ecs_bench_suite (archivé), https://github.com/flecs-hub/ecs_benchmark (lus).
- Rapier : https://rapier.rs/docs/user_guides/rust/determinism/ (lue). `big_space` : https://github.com/aevyrie/big_space (résumé).
- Rust : https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/ (lue) ; https://rust-lang.github.io/goals/2026/reflection-and-comptime.html (résumé) ; `CachePadded` : https://docs.rs/crossbeam-utils/latest/crossbeam_utils/struct.CachePadded.html (lue).
- Matériel : https://www.hwcooling.net/en/zen-5-amds-most-innovative-core-since-the-original-zen-analysis/5/ ; https://www.tomshardware.com/pc-components/cpus/amd-announces-threadripper-hedt-and-pro-9000-series-cpus-96-cores-and-192-threads-for-desktops-and-workstations (résumés).
- Hytale (cité comme exemple d'ECS en production, sans conclusion) : https://hytale.com/news/2024/6/summer-2024-technical-explainer-hytale-s-entity-component-system-oPwpCAMdI (résumé : sources divergentes sur le moteur réellement utilisé).
