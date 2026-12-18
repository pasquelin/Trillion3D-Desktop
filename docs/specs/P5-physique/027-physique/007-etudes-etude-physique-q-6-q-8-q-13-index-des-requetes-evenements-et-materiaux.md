# Étude R&D : la physique d'un jeu à 120 images par seconde — partie 5/6
Index : [etude-physique.md](002-etudes-etude-physique.md)

## 5. Trois questions que le mainteneur laisse à la recherche (mise à jour du 2026-12-18)

**Décision de départ.** DEC-330 laisse trois questions de `001-etude-reference.md` à la recherche : Q-6 (index des requêtes), Q-8 (forme des événements) et Q-13 (matériaux). Le mainteneur veut « le meilleur », preuves à l'appui, même avec plus de réglages ; tout sera pilotable par une IA et par l'éditeur (DEC-330).

**Méthode.** 21 recherches web et 2 lectures de page, faites le 2026-12-18, plus la relecture des études 002 à 006 (2026-11-18) et des designs de P1. Chaque fait porte **[source]** (page, date), **[inférence]** (mon raisonnement) ou **[non vérifié]**. Aucun chiffre n'est une mesure de notre moteur. L'app de référence est nommée seulement pour comparer.

**Ce que P1 donne déjà (pas de doublon).**
- Les événements du monde sont un anneau de files par pas (rétention 2), avec un lecteur à curseur par système ; les événements de présentation portent une clé (source, type, pas, rang), gardée seulement sous l'option `rollback` **[source : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md` §3.10 ; `011-api-publique.md` précision 24 point 28]**.
- Les classes de systèmes `predicted`, `cosmetic` et `derived` existent, avec leurs refus **[source : même design, précision 24 points 27 à 35]**.
- Le monde n'a **aucun index spatial de requêtes de jeu**. La précision 27 point 17 dit que « l'index de cases » relève de P6 (§3.19) **[source : `007-placement-hierarchie-replication-et-reflexion.md`]**. La propagation du placement n'en est pas un.
- Le pas de physique est rejouable ; les commandes sont datées par pas **[source : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15]**.

Cette partie complète ces textes. Elle ne les répète pas.

### 5.1 Q-6 — Qui possède l'index des requêtes (rayons, balayages, zones) ?

**Ce que c'est.** Un « index » est la structure qui évite de tester tous les objets pour un rayon. Un arbre de boîtes englobantes (BVH, « bounding volume hierarchy ») en est la forme courante. Une grille découpe l'espace en cases égales.

**Constat sur l'app de référence.** Le solveur recopie à chaque cycle la partie dynamique de son arbre vers la copie lue par le jeu, même au repos ; le jeu l'installe sous verrou en écriture (PHY-F7, PHY-F4) **[source : `001-etude-reference.md` flux D, section 11]**. Les requêtes prennent un verrou de lecture (PHY-F5). Le coût au repos n'est pas mesuré.

**Option A — l'arbre du moteur physique.** Qui la fait, et ce qui est publié :

| Moteur | Structure | Ce que disent les sources |
|---|---|---|
| Jolt | un arbre à 4 enfants par couche de phase large ; au moins un arbre statique et un dynamique | Le dynamique est reconstruit en entier à chaque pas, en tâche de fond. Le statique garde ses nœuds inchangés **[source : GDC 2022-03-27, J. Rouwe, « Architecting Jolt Physics for Horizon Forbidden West »]**. |
| Jolt, verrous | un verrou de lecture partagé par requête | Un seul verrou : 500 µs par fil perdus ; 32 verrous : 10 µs par fil. PS5, 13 fils de travail **[source : même présentation]**. |
| Rapier 0.27 et 0.28 | un seul BVH pour la phase large **et** les requêtes | Le BVH de parry remplace le QBVH et le tri par balayage hiérarchique. Fusion le 2025-07-11. Le `QueryPipeline` devient un objet éphémère prêté par la phase large **[source : CHANGELOG de Rapier ; parry PR 361 ; blog Dimforge 2026-01-09]**. |
| Rapier, vitesse | rayons jusqu'à 4 fois plus rapides que l'ancien QBVH | Affirmation de l'auteur de la PR ; ni matériel ni scène donnés **[source : parry PR 361, 2025-07-10]**. |
| Box2D 3.x | trois arbres : statique, cinématique, dynamique | Boîtes « grasses » ; reconstruction qui garde les sous-arbres inchangés, en tâche à chaque pas **[source : code de la phase large et de l'arbre dynamique de Box2D, dépôt GitHub ; DeepWiki 2026-11-16]**. |
| PhysX 5 | un arbre statique, un arbre dynamique | Le dynamique est « raffiné » (refit) à chaque commit. Un second « pruner » reçoit les objets neufs. La reconstruction s'étale sur `dynamicTreeRebuildRateHint` images (défaut 100, minimum 4), sur un autre fil **[source : documentation PhysX, 2026-05-18]**. |

Points forts : aucune structure en double, déjà mise à jour par le pas. Points faibles, tous **[source]** :
- Jolt prend un verrou partagé par requête (`shared_lock` dans `BroadPhaseQuadTree::CastRay`) **[source : code, branche principale]**.
- Jolt ne garantit ni l'ordre ni le déterminisme des requêtes de phase large **[source : `001-etude-reference.md` flux F puce 11]**.
- Jolt a eu 200 ms par pas avec 10 000 statiques et 2 000 balles (issue 1081, 2024-04-29) **[source : 004, section 2.3]**.
- Rapier a perdu un état de l'arbre dans une restauration (issue 910) **[source : 004, section 2.3]**.

**Option B — un index à nous, à deux niveaux.** Un arbre statique par cellule du monde, bâti en fond et publié d'un bloc. Un arbre dynamique mis à jour après chaque pas, à partir de la seule liste des corps actifs. Les deux sont publiés en instantané versionné, lu sans verrou. Ce que les autres font déjà, et qui soutient le plan :
- Tous les moteurs du tableau séparent statique et dynamique (4 sources ci-dessus).
- PhysX fusionne un bloc d'objets précalculé (`PxPruningStructure`) dans l'arbre sans le reconstruire. C'est le cas du monde qui se charge par blocs **[source : documentation PhysX, 2026-05-18]**.
- PhysX propose déjà un système de requêtes **externe** au simulateur (`PxSceneQuerySystem`, avec `ExtCustomSceneQuerySystem`) **[source : dépôt PhysX, 2026]**. La séparation est donc un usage prévu.
- Les constructions de BVH récentes se parallélisent : H-PLOC construit un BVH binaire jusqu'à 4,4 fois plus vite que PLOC++ **[source : HPG 2024, ACM TOG, 2024-07-17 ; GPU, matériel non relu]**. Rapier fournit déjà PLOC (sans parallélisme) et la construction « binned » **[source : parry CHANGELOG 0.22]**.
- Box2D insère par une seule descente gloutonne selon la surface (SAH) **[source : box2d.org, 2025-03-21]**.

Ce qui manque : **aucune mesure publiée ne compare un BVH à nous au BVH de Jolt** pour les rayons par ms. Ce point est **non prouvé**.

**Option C — une grille (ou table de hachage de cases).**
- Elle gagne pour les voisins dans un rayon, avec des objets de même taille et en grand nombre : mise à jour O(1) par objet, accès contigu **[source : tutoriel de physique de M. Müller, learn.physics-simulation.org, lu le 2026-12-18]**.
- Elle perd pour les rayons, les tailles variées et les zones denses **[source : même tutoriel]**.
- Un crate de foule publie ses mesures : une grille dense de 15,6 millions de cases coûtait 37 ms par image pour **un** agent ; une grille triée coûtait 78 ms pour 10 000 agents et 953 ms pour 100 000 ; une table de hachage standard casse le déterminisme (ordre d'itération) **[source : docs.rs de `bevy-flock-ecs`, date et matériel non donnés ; auteur tiers : indice faible]**.
- Une étude de foule de 2014 conclut qu'une grille régulière avec boîte orientée étendue suit bien les mises à jour **[source : Univ. de Bohême de l'Ouest, 2014-02-05 ; chiffres non relus]**.

**Recommandation : option mixte, avec une porte unique.**
1. **Porte unique** de requêtes en lots (T-PHY-10) : rayons, balayages, recouvrements, perception, roues, tissu. Les appelants ignorent la structure derrière.
2. **Derrière la porte, par défaut : option B** (arbres à nous, instantané versionné) **[inférence]**. Raisons prouvées : séparation statique et dynamique ; verrous coûteux (GDC 2022) ; recopie au repos de l'app de référence (PHY-F7) ; fusion par blocs (PhysX). Raison propre à nous : l'ordre des résultats doit être canonique (trié par identifiant stable) pour que deux machines et un rejeu donnent la même suite **[inférence]**.
3. **Repli mesuré : option A** si le banc montre qu'elle égale B à 1 et à N cœurs. Alors l'arbre du moteur sert la porte, et seule la sortie est triée.
4. **Option C** seulement comme module de **perception de foule** (P6d), au-dessus de la porte, pour les voisins dans un rayon. Cases triées par clé, jamais une table de hachage standard.

**Comment on bat l'app de référence.** Aucune recopie au repos : seuls les corps actifs mettent l'arbre à jour. Instantané sans verrou. Statique par cellule, construit hors de l'image. Ordre canonique. Mesure : µs par pas à 0 corps actif ; ns par rayon à 1 et N cœurs ; pire pas d'une publication.

**Bancs.** Étendre `prep-physique-requetes` à trois colonnes (arbre du moteur, BVH à nous, grille) : rayons/ms et balayages/ms, 1 à N cœurs, 0 %, 1 % et 100 % de corps actifs, 10⁵ statiques, rendu identique de la suite triée sur x86-64 et arm64.

### 5.2 Q-8 — Quelle forme pour les événements (contact, entrée, sortie, sommeil) ?

**Ce que c'est.** Un événement dit « ces deux formes se touchent depuis ce pas », « elles se quittent », ou « ce corps s'endort ». Le problème : plusieurs fils les produisent, leur ordre varie, et un rejeu doit les redonner à l'identique.

**Constat sur l'app de référence.** Tables de paires et tableaux de notifications alloués à chaque image ; course connue sur objet détruit (PHY-F10) **[source : `001-etude-reference.md` section 11, CL-5]**.

**Options, avec les sources :**

| Option | Qui | Ce que disent les sources |
|---|---|---|
| Rappels pendant le pas | Jolt (`OnContactAdded`, `OnContactPersisted`, `OnContactRemoved`) ; PhysX ; Rapier (trait `EventHandler`, `Send + Sync`) | Jolt : appelés avec **tous les corps verrouillés**, en lecture seule, position non lisible, corps 1 d'identifiant plus petit que corps 2 **[source : documentation Jolt, `ContactListener`]**. |
| Rappels retirés | Box2D v3 | Les rappels sauf `PreSolve` sont supprimés : risque de course, code non déterministe, coût incertain. On lit les tableaux après le pas **[source : guide de migration Box2D 3.0]**. |
| Tableaux par pas, lus après le pas | Box2D v3 (début, fin, « hit » ; capteurs à part) ; tampon de contacts d'Unity PhysX | Box2D : valides jusqu'au pas suivant ; événements de contact **éteints par défaut** depuis 3.1 **[source : notes 3.1, 2025-04-19]**. Unity : tampon en lecture seule, « beaucoup plus rapide » que les messages d'objet **[source : liaisons du contact physique du dépôt UnityCsReference]**. |
| Canaux | Rapier (`ChannelEventCollector`) | Une file par genre d'événement ; il faut activer `ActiveEvents` par collider ; les événements s'accumulent jusqu'à la lecture **[source : documentation Rapier]**. L'ordre d'arrivée entre fils n'est pas documenté **[non vérifié]**. |
| État par paire, calculé par différence | Unity Physics (DOTS), exemples 2021-02-24 | Les événements bruts sont « sans état » ; un système compare le pas précédent au pas courant et écrit Enter, Stay ou Exit dans un tampon dynamique de l'entité, par option **[source : notes de version des exemples Unity Physics, 2021-02-24 ; tutoriel Moetsi]**. |
| Observateurs et messages | Bevy 0.17 (2025-09-30) | Deux voies séparées : messages en tampon, lus par lots et en parallèle (`par_read`), et événements d'observateur, immédiats et séquentiels. Les messages sont recommandés pour les flux volumineux **[source : notes de version Bevy 0.17 ; Bevy Book]**. |

**Ce que la recherche prouve sur le déterminisme.**
- Une opération atomique ou un verrou dans le chemin chaud est « un risque pour le déterminisme ». Box2D range ses résultats par fil dans des tableaux de bits, puis les fusionne par OU sur le fil principal. La vidéo de l'auteur montre le même résultat avec plusieurs nombres de fils **[source : box2d.org, 2024-08-27]**.
- Box2D a l'identité entre plates-formes depuis 3.1, mais « pas le déterminisme de retour en arrière » **[source : FAQ Box2D]**.
- Le nouveau système de capteurs de Box2D 3.1 est « multifil et déterministe », tourne en fin de pas, et donne des événements de début et de fin fiables **[source : box2d.org, 2025-04-19]**.
- Jolt : l'ordre des rappels varie, car ils viennent de plusieurs fils **[source : `001-etude-reference.md` flux F puce 11]**.
- Unity ne produit **pas** d'événement de sortie quand on détruit ou désactive un collider **[source : documentation Unity 7000.0]**. C'est un défaut à ne pas copier.

**Recommandation : un flux par paire, produit sans rappel, trié, et dont l'état est dans la photo.**
1. **Pendant le pas :** aucun rappel de jeu. Chaque fil écrit dans son tampon local, borné. **[inférence, soutenue par Box2D et Jolt ci-dessus]**
2. **Après le pas :** fusion dans un ordre canonique. Clé = (identifiant stable de forme A, identifiant stable de forme B), A < B, tri par base (Box2D trie des clés de 64 bits par tri radix dans sa phase large) **[source : code de la phase large de Box2D]**. L'ordre ne dépend ni des fils ni du temps.
3. **État :** l'ensemble trié des paires en contact est une ressource du monde, donc dans la photo. Début = paire présente maintenant et absente au pas d'avant. Fin = l'inverse. Le calcul est la différence de deux tableaux triés, O(n), même résultat à chaque machine **[inférence ; la différence existe chez Unity Physics]**.
4. **Sommeil :** un corps qui s'endort ne finit pas ses contacts. La paire reste dans l'ensemble. L'événement de sommeil est un événement à part, par corps. Un capteur statique perd le contact au sommeil chez Jolt (CL-20) : chez nous la règle est écrite, pas subie **[inférence]**.
5. **Remise au monde :** un événement est un POD dans l'anneau de files du monde (rétention 2). Les systèmes lisent par curseur. Lecture en parallèle par lots, comme les messages de Bevy.
6. **Coût à la demande :** début et fin sont actifs par forme ou par paire de couches. « Reste » (contact persistant) est éteint par défaut. Box2D éteint tout par défaut depuis 3.1 ; Rapier demande `ActiveEvents` ; Unity demande une option par collider **[source : trois fois]**.
7. **Destruction :** détruire un corps émet les fins de ses paires, au même pas. Les identifiants sont générationnels : un identifiant périmé se détecte (EX-12). Box2D prévient que ses tableaux peuvent devenir invalides **[source : documentation Box2D, `b2ContactEvents`]**.
8. **Rejeu réseau :** la photo contient l'ensemble des paires, pas les événements. Après une restauration, la différence redonne les mêmes événements **[inférence]**. Les effets de jeu (dégâts) viennent de systèmes `predicted` qui lisent ces événements. Les effets de présentation (son, particules) portent la clé de P1 (source, type, pas, rang) : un événement déjà joué ne rejoue pas **[source : design ECS, précision 24 point 28]**.
9. **Débordement :** capacité fixe par pas, compteur de pertes et indicateur lisibles par commande. Jamais de perte silencieuse (EX-22, CL-16 de Jolt). Pour les chocs, un seuil de force filtre les événements, comme Rapier (`contact_force_event_threshold`) **[source : documentation Rapier]**.
10. **Détails à tenir pour les rapides :** un capteur traversé en un pas par un corps rapide n'émet rien chez Jolt (PHY-F30). La décision de DEC-330 (test de balayage) s'applique : le balayage écrit dans le même flux.

**Pourquoi ce choix bat les autres :** pas de verrous ni de rappels (Jolt, PhysX) ; ordre canonique (Rapier, canaux) ; état dans la photo (Box2D n'a pas le rejeu) ; lecture en parallèle (Bevy, messages) ; fin d'événement à la destruction (Unity).

**Comment on bat l'app de référence.** Zéro allocation par image ; plus de course sur objet détruit ; ordre déterministe ; coût nul quand aucune forme n'a demandé d'événement.

**Bancs.** `prep-physique-evenements` : 10⁴ débuts par pas ; hash de la suite d'événements à 1, 2, 8, 64 fils et sur x86-64 et arm64 ; rejeu de 6 pas après restauration, suite identique ; coût de la différence triée à 10⁵ paires.

### 5.3 Q-13 — Quels matériaux (frottement, rebond, sommeil, surface) ?

**Ce que c'est.** Un matériau donne frottement, rebond et propriétés de surface. Deux surfaces se touchent : il faut **une** valeur pour le contact. La règle qui la calcule est la « combinaison ».

**Options, avec les sources :**

| Option | Qui | Ce que disent les sources |
|---|---|---|
| Valeurs par corps, combinaison remplaçable | Jolt | Frottement et rebond sont sur le corps. Défaut : racine du produit (frottement), maximum (rebond). Une fonction globale remplaçable reçoit les deux corps et les deux sous-formes. Le `PhysicsMaterial` d'une sous-forme ne porte que nom et couleur, sauf sous-classe de l'application **[source : gestionnaire des contraintes de contact de Jolt (en-tête public) ; exemple « frottement par triangle » des tests de Jolt]**. Un écouteur peut aussi changer, par contact, le frottement combiné, le rebond, les échelles de masse et la vitesse de surface (tapis roulant) **[source : documentation `ContactSettings`]**. |
| Table de matériaux + mode de combinaison par matériau | PhysX | Objet matériau : frottement statique et dynamique, rebond, amortissement, drapeaux. Modes : moyenne, minimum, produit, maximum. Mode du contact = le plus grand des deux modes (ordre de l'énumération). NVIDIA écrit qu'une table de paires est « souvent impraticable ». Rebond négatif = contact souple (ressort) **[source : en-têtes publics du matériau et du combinateur de matériaux de PhysX, dépôt NVIDIA-Omniverse/PhysX, 2026]**. |
| Valeurs par collider + règle avec priorité | Rapier | Règles : moyenne, minimum, produit, maximum, somme bornée, moyenne géométrique. Priorité : moyenne géométrique > somme bornée > maximum > produit > minimum > moyenne. **Un seul** coefficient de frottement, sans statique ni dynamique **[source : docs.rs `CoefficientCombineRule` ; guide Rapier]**. |
| Petite structure par forme + identifiant de l'application | Box2D 3.1 | Frottement (0,6 par défaut), rebond, résistance au roulement, vitesse tangente (tapis, « presque gratuit dans le solveur »), identifiant 64 bits. Une chaîne a un matériau **par segment**. Défaut : racine du produit et maximum. Rappels de combinaison au niveau du monde, purs, appelés par un fil de travail. Frottement et rebond recombinés à chaque pas depuis 3.1 **[source : documentation Box2D ; notes 3.1]**. |
| Moyenne pondérée | Roblox | `(f_a · p_a + f_b · p_b) / (p_a + p_b)`, poids de 0 à 100, pour frottement et élasticité. Ordre de priorité : propriétés de la pièce > matériau personnalisé > surcharge de matériau > défaut. Exemple de table : asphalte, frottement 0,8, poids 0,3 ; carton, 0,5, poids 1 **[source : create.roblox.com, `PhysicalProperties` et `Materials`]**. |
| Table + type de surface + masque de texture | App de référence | Modes moyenne, minimum, produit, maximum, avec surcharge par matériau. Un type de surface de jeu, limité par défaut à 30 types. Un masque de matériau physique associe plusieurs matériaux à un rendu, par couleurs reconnues (8). Sur un terrain, le matériau du calque le plus lourd gagne ; deux calques qui se recouvrent demandent un contournement par soustraction (forum, 2026-02-16) **[source : documentation 5.9 de l'app de référence, dev.epicgames.com ; forum de sa communauté, 2021 et 2026]**. Sommeil par pas, avec deux jeux de défauts (PHY-F29) **[source : `001-etude-reference.md`]**. |

**Ce que la recherche prouve.**
- Aucun solveur libre lu ne sépare frottement statique et dynamique, sauf PhysX. Rapier le dit : « aucune distinction pour l'instant » **[source : guide Rapier]**. Jolt et Box2D n'ont qu'un coefficient **[source : en-têtes]**.
- Une table N × N de paires est écartée par NVIDIA **[source : en-tête public du matériau de PhysX, 2026]**. Seule une petite liste d'exceptions est défendable **[inférence]**.
- Une règle symétrique est obligatoire : Jolt exige `ShouldCollide(A,B) = ShouldCollide(B,A)` pour les couches, et trie les corps par identifiant dans les rappels **[source : documentation Jolt]**.
- Le moteur Godot remplace la règle de Jolt (minimum pour le frottement, somme bornée pour le rebond) : la règle par défaut ne convient pas à tous **[source : module Jolt de Godot 4.7, création de l'espace physique]**.
- Jolt n'enregistre pas un changement de frottement dans sa sauvegarde d'état **[source : `001-etude-reference.md` flux F puce 11]**. Il faut donc que la table soit dans notre photo.
- Unity a ajouté en 2D de bas niveau (Unity 6.3) un matériau de surface avec règle **et priorité** par forme **[source : documentation Unity 6000.3]**.

**Recommandation : une table de matériaux à poids, des zones de surface cuites, et des réglages par corps qui priment.**

1. **Table de matériaux.** Un matériau = identifiant 16 bits + champs : frottement, rebond, résistance au roulement, vitesse de surface (tapis), densité, **poids de frottement et poids de rebond**, seuils de sommeil (vitesse en m/s, vitesse angulaire en rad/s, durée en secondes), étiquette de surface de jeu (son, marque, effet ; 16 bits, sans limite à 30), drapeaux. La table est une ressource du monde, **dans la photo**. Un compteur de version la suit.
2. **Combinaison par défaut : moyenne pondérée** (Roblox). Elle est symétrique, donc indépendante de l'ordre des corps (déterminisme). Un poids fort donne « la glace gagne » sans mode spécial. Un mode explicite (moyenne, minimum, maximum, produit, moyenne géométrique) reste réglable par matériau, avec la priorité de Rapier. **[inférence ; la formule et la priorité sont celles de Roblox et de Rapier]**
3. **Exceptions par paire.** Une petite table creuse, triée par (id A < id B), donne des valeurs fixes (pneu sur glace). Jamais de table dense (NVIDIA).
4. **Un seul coefficient de frottement** par défaut, parce que les solveurs candidats n'en ont qu'un. Un second coefficient (statique) serait un champ de la table pour PhysX seulement : **non retenu**.
5. **Granularité.** Matériau par forme, par triangle (indices dans le maillage cuit), par cellule de champ de hauteur et par segment de chaîne (Box2D 3.1 : « chaque segment peut avoir un matériau »). **Zones de surface** : une carte d'identifiants cuite en P4 (par cellule de terrain ou par texel d'un atlas), lue par une requête de point. Le masque de texture de l'app de référence est le précédent ; ses défauts (8 couleurs, calques qui se recouvrent) viennent de la couleur comme codage, pas de l'idée **[inférence]**.
6. **Priorité des réglages**, du plus fort au plus faible : surcharge de contact datée par commande > réglage par corps > zone de surface ou triangle > matériau de la forme > matériau par défaut du projet. Même ordre que Roblox (de la pièce vers le défaut) **[source]**.
7. **Calcul.** Valeur combinée calculée **à la création du contact**, relue seulement si la version de la table change ou si une surcharge existe. Box2D recombine à chaque pas depuis 3.1 ; c'est un coût que la version évite **[inférence]**. La fonction est pure, sans état, et sans accès au monde (règle de Box2D : appelée d'un fil de travail).
8. **Sommeil.** En **secondes** et en m/s, jamais en pas : un seul jeu de défauts, donc la même durée à 30 ou à 120 Hz (EX-33, PHY-F29). Un îlot dort quand chaque corps tient son seuil pendant sa durée. Le multiplicateur par corps existe. **Non vérifié** : la définition du seuil de sommeil de PhysX (énergie normalisée par la masse, de mémoire).
9. **Pilotage.** Chaque champ est un réglage déclaré avec défaut. Commandes : lister, lire, écrire, ajouter, retirer un matériau ; lire la valeur combinée d'une paire (« pourquoi ce frottement ? »). Les écritures sont datées par pas, comme la règle de Q-11 (DEC-330) : le rejeu les connaît. C'est ce qu'une IA et l'éditeur utilisent.

**Pourquoi ce choix bat les autres.** Plus riche que Jolt (matériau par sous-forme réel, zones, sommeil par matériau). Symétrique et sans N² (PhysX, Rapier). Sans la limite de couleurs et de types de l'app de référence. Dans la photo, contrairement à Jolt. Une seule formule à expliquer à un utilisateur.

**Comment on bat l'app de référence.** Pas de copie de la table ni de verrou partagé à chaque image (PHY-F15). Pas de deux jeux de défauts de sommeil. Pas de limite de 30 surfaces. Zones de surface sans contournement de calques.

**Bancs.** `prep-physique-materiaux` : coût par contact de la moyenne pondérée contre la racine du produit et contre la table creuse, à 10⁵ contacts ; test de symétrie sur 10⁶ paires ; temps de sommeil identique à 30 et à 120 Hz ; zone de surface lue en lot (points par ms).
