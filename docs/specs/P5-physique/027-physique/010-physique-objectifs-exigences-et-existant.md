# physique — 1. Objectifs (détail) ; 2. Exigences reprises ; ce qui existe déjà ; qui possède quoi
Index : [physique](009-physique-sommaire-et-validation.md)

## 1. Objectifs et non-objectifs (détail)

### 1.1 Ce que ce design fait

- Il donne au moteur une **physique de jeu** : corps fixes, cinématiques, dynamiques et capteurs,
  formes, liaisons, matériaux, filtrage, sommeil, détection continue.
- Il place cette physique **dans le pas fixe** de la boucle de P1, comme un ensemble de systèmes de
  l'ECS. Aucun fil à elle. Aucun rappel de jeu dans le pas.
- Il branche **la bibliothèque Trillion3D-Physics**, le module Jolt partagé avec le web (DEC-296,
  DEC-346), par une seule crate-frontière. La bibliothèque fait la physique : pas, contacts, filtres,
  requêtes, personnage, liaisons, poupées actives, véhicules, terrain, flottaison, corps mous, cuisson
  (§3.1.1). Ce qui lui manque s'ajoute dans son dépôt (demandes D-1 à D-17). Le banc
  `prep-physique-moteurs` en donne les chiffres.
- Il écrit **en Rust** seulement la couche ECS : composants, ordre dans le pas, commandes, réglages,
  porte des requêtes (lots, budget, tri), rejeu par îlot, destruction d'objets.
- Il rend la physique **rejouable** : ordre canonique, photo sans état caché, empreinte d'état,
  rejeu par îlot pour la prédiction du client (DEC-136, DEC-296, DEC-330).
- Il rend la physique **pilotable** (règle n°3) et **réglable** (règle n°4).
- Il fixe le **contrat** de la physique d'effets sur GPU : ce qu'elle lit, ce qu'elle n'écrit jamais.

### 1.2 Ce que ce design ne fait pas, et où c'est traité

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Le pas fixe, le rattrapage, la pause, le pas à pas, l'interpolation, la présentation tardive | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (P1) ; ce design s'en sert |
| La photo du monde, la fenêtre de rejeu, les rafales de resimulation | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (P1) ; ce design y range ses composants et ses ressources |
| Le transport, la réplication de l'état, la synchronisation des numéros de pas, le lissage visuel d'une correction | réseau (P9) ; ce design donne les comparaisons et le rejeu par îlot |
| Le champ de hauteur du terrain, ses tuiles, ses trous, sa modification | terrain (P6) ; ce design possède le corps de collision et sa mise à jour en place |
| Le champ de hauteur de l'eau | eau (P6) ; ce design lit la hauteur pour la flottaison |
| L'évaluation de l'animation, le mélange final, le reciblage | animation (P6) ; ce design donne la pose physique et reçoit la pose cible |
| Les solveurs de tissu, de cheveux, de fluides sur GPU | effets (P6) ; ce design fixe leur contrat |
| La grille de perception des foules | P6 (DEC-334) ; c'est l'index de cases unique du monde (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, P6) |
| La cuisson des assets en général | P4 (spec 018) ; ce design donne la sorte de cuisson `physics` (`CookKind`) |
| L'éditeur d'asset de poupée | P8 ; sur les commandes de ce design |

### 1.3 Ce qui est mieux qu'Unreal, mesurable

La table du §1 de la tête dit chaque gain, sa cause et son banc. Elle repose sur les constats de la
spec, sections 11 et 13. Trois gains portent l'essentiel :

1. **Le repos ne coûte rien.** Unreal recopie son accélérateur à chaque pas (PHY-F7). Ici, un monde
   endormi ne planifie aucun système de physique : la piste peut dormir (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10).
2. **Rien n'attend.** Unreal suspend sa simulation sur le fil du jeu (PHY-F3) et verrouille sa scène
   (PHY-F4, PHY-F5). Ici, aucun rappel, aucun verrou, des lots parallèles.
3. **Le rejeu est natif.** Unreal greffe un rejeu éteint par défaut (PHY-F13, PHY-F19). Ici, le rejeu
   par îlot est conçu dès P5 et actif dans les modules réseau.

## 2. Exigences reprises des specs

### 2.1 Exigences de la spec (`001-etude-reference.md` §14)

| Exigence | Prise en compte | Où |
|----------|-----------------|-----|
| `EX-1` écrire sans attendre, modifications datées | toute écriture passe par une commande datée ou une écriture de composant ; `physics.intake` les écrit en mots de commande au pas visé | §3.4, §3.7.2 |
| `EX-2` résultats datés, jamais plus vieux qu'une écriture du jeu | la sortie du pas écrit l'ECS **après** l'entrée du même pas ; une écriture datée d'un pas futur n'est pas écrasée : elle reste en file jusqu'à son pas | §3.7.2, §3.7.6 |
| `EX-3` pas fixe découplé, interpolation | pas fixe de P1 ; interpolation de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9 | §3.7 |
| `EX-4` monde au repos quasi gratuit | sommeil à coût nul à chaque étage ; systèmes non planifiés | §3.7.8 |
| `EX-5` système de tâches du moteur, aucune attente du fil du jeu | adaptateur de tâches du solveur en enfants du nœud ; aucun rappel de jeu | §3.3, §3.7 |
| `EX-6` requêtes de tout fil, état entier | lots servis dans deux fenêtres du pas, sur l'état entier de la bibliothèque, sans verrou côté jeu | §3.8 |
| `EX-7` requêtes groupées, sans repasser par le fil du jeu | lots de requêtes, en tâches de l'ordonnanceur, résultat dans la tâche | §3.8 |
| `EX-8` 64 canaux, masque d'ignorance, trois réponses, profils, pré-filtre et post-filtre | filtrage à nous ; liste d'ignorance par requête ; filtre de requête en deux temps | §3.10 |
| `EX-9` types distincts, sommeil distinct, ordre du jeu prime | `BodyKind` ; sommeil réservé aux dynamiques ; l'écriture datée prime au même pas | §3.4 |
| `EX-10` cinématique poussé avec vitesse, téléportation sans vitesse | `target_pose` donne la vitesse ; `pose` téléporte et met les vitesses à zéro | §3.4 |
| `EX-11` contenu des événements de contact | point, normale, impulsion, vitesses avant et après, masses, pénétration, matériaux, capteur, formes, corps, drapeau par forme | §3.9 |
| `EX-12` jamais un objet détruit sans le dire | identifiants générationnels ; fin des paires émise à la destruction | §3.9 |
| `EX-13` déclencheurs dans la simulation, jamais manqués | capteurs, plus test de balayage | §3.10 |
| `EX-14` rappels purs et rejouables | aucun rappel de jeu ; extensions par systèmes prédits à entrées datées | §3.7.5 |
| `EX-15` forcer ou couper le déterminisme, coût annoncé | le niveau suit `math.deterministic` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, build) ; coût mesuré par `prep-physique-determinisme` et dit par `physics.status` | §3.12 |
| `EX-16` rejeu borné, par îlot, branchable par le réseau | rejeu par îlot dans les rafales de P1 ; fenêtre de P1 | §3.12 |
| `EX-17` pause, pas, couper sans arrêter | `frame.pause`, `frame.step`, `module.disable`, `system.disable` (P1) | §9 de la tête |
| `EX-18` créations en masse sans bloquer la frame | lots de création, triés, appliqués à l'entrée du pas ; formes cuites restaurées par la bibliothèque sans construire d'arbre | §3.7.2, §3.19.6 |
| `EX-19` positions `f64` sans perte | `WorldPosition` dans l'ECS ; région `f32` placée en `f64` | §3.5 |
| `EX-20` tout joignable par commande | §9 de la tête | §9 |
| `EX-21` filtrage exprimable sur les couches du solveur | filtres de la bibliothèque (canal, `stop`, `sense`) ; une seule couche de phase large (US 7,940,265, D-3) ; troisième réponse par contact de capteur | §3.10 |
| `EX-22` capacités déduites du contenu, dépassement signalé | `physics.capacity.*` à `auto` ; erreur et croissance au service | §3.7.9 |
| `EX-23` détection continue par corps, limites dites | qualité de mouvement par corps, passage automatique, limites documentées | §3.7.7 |
| `EX-24` capteurs, coût annoncé, statiques au choix, balayage pour les rapides | trois sortes de capteurs, coût dit, test de balayage | §3.10 |
| `EX-25` squelette physique par données | asset de poupée cuit ; profils nommés | §3.14 |
| `EX-26` rupture, plasticité, projection, poids de mélange | rupture, déformation (plasticité) et mélange dans le dépôt partagé du module Jolt (DEC-296, DEC-346) ; projection retirée, des sous-pas par îlot la remplacent (DEC-345, DEC-264) | §3.14, §13 |
| `EX-27` personnage à pas fixe, état entier, requêtes en lot, interpolation séparée | §3.13 | §3.13 |
| `EX-28` changer le mouvement d'un personnage sans écriture directe ; une commande par pas | le besoin est tenu par des contraintes composées et des quantités mesurées, sans table d'états (forme différente de celle relevée par la spec) ; une seule action datée par pas | §3.13.2 |
| `EX-29` données cuites séparées, adressées par contenu, identiques entre architectures | §3.19 | §3.19 |
| `EX-30` comparaison au pas enregistré, seuils globaux et par corps, profondeur par la latence | §3.12.5 | §3.12 |
| `EX-31` synchronisation des pas sans dilatation visible du temps | renvoi P9 (synchronisation) ; la physique ne dilate rien | §2.4 |
| `EX-32` instantané restaurable, identifiants stables, coût selon les corps utiles | sauvegarde filtrée par îlot ; identifiants canoniques | §3.12 |
| `EX-33` sommeil en unités physiques, corps libre jamais figé | secondes et m/s ; corps sans contact ne dort pas | §3.7.8 |
| `EX-34` ordre de résolution indépendant de l'ordre de création | identifiants du solveur donnés dans l'ordre des identités stables | §3.12.2 |
| `EX-35` monter en cœurs sur un seul îlot, ou dire la limite | découpe des grands îlots par Jolt ; régions en parallèle ; limite mesurée et dite | §3.7.4 |
| `EX-36` jamais attendre un rappel du fil du jeu | aucun rappel | §3.7.5 |
| `EX-37` contenu non cuit refusé ou cuit hors de la frame | §3.19 | §3.19 |

### 2.2 Questions de la spec

| Question | Réponse | Où |
|----------|---------|-----|
| `Q-1` pas fixe seul ? | Oui. 120 pas par seconde (DEC-116), un sous-pas par défaut, sous-pas par îlot, budget qui dégrade doucement (DEC-176). Aucun mode variable, même pour l'éditeur : l'éditeur met la piste en pause ou la fait avancer pas à pas | §3.7 |
| `Q-2` retard d'interpolation acceptable ? | Un pas (8,3 ms à 120 Hz), et prédiction pour le joueur par la présentation tardive de P1 (DEC-330) | §3.13.5 |
| `Q-3` une copie ou deux ? | Deux copies légères, échangées par lots, lues sans verrou (DEC-330) | §3.4 |
| `Q-4` verrou, instantané ou copie à la demande ? | Aucun des trois côté jeu : la bibliothèque répond entre deux pas, dans deux fenêtres du graphe ; l'ECS est lu par ses emprunts vérifiés | §3.8 |
| `Q-5` requêtes des composants de mouvement ? | Lots parallèles par pas, avec un nombre fixe d'itérations par personnage pour le prédit ; budget pour le non prédit (DEC-330) | §3.13 |
| `Q-6` qui possède l'accélérateur ? | La bibliothèque : la phase large de Jolt, en une seule couche (D-3, brevet US 7,940,265) ; aucun index à nous, pour ne pas payer deux index | §3.8 |
| `Q-7` où détecter les déclencheurs ? | Dans la simulation : corps capteurs, plus test de balayage pour les corps rapides (DEC-330) ; reliés à l'ECS par les événements de l'anneau | §3.10 |
| `Q-8` forme des événements ? | Tableaux par pas, triés par paire, sans rappel ; ensemble des paires dans la photo (DEC-334) | §3.9 |
| `Q-9` déterminisme de Jolt ? | Option de compilation dans les modules qui prédisent ou rejouent (DEC-298) ; « même binaire » ailleurs (DEC-176) ; coût mesuré | §3.12 |
| `Q-10` resimulation dans la tâche physique ou à part ? | Dans les rafales de la boucle de P1, par îlot ; aucun fil à part | §3.12 |
| `Q-11` le jeu écrit-il la pose d'un dynamique ? | Seulement par commande datée : téléportation, correction réseau, outils de l'éditeur (DEC-330) | §3.4.4 |
| `Q-12` événements garantis une fois ? | Début, fin, sommeil, réveil, rupture : une fois par transition d'un pas qui fait foi ; contact continu agrégé et éteint par défaut ; en rafale, clés d'effet de P1 | §3.9.4 |
| `Q-13` combinaison des matériaux ? | Table à identifiants 16 bits, moyenne pondérée, modes explicites, exceptions par paire, un seul frottement, zones cuites, sommeil en secondes (DEC-334) | §3.11 |
| `Q-14` hiérarchie des horloges, pause ? | Horloges de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; la physique lit `SimClock` ; en pause, aucun pas, aucun coût | §3.7 |
| `Q-15` trois réponses ? | Oui, par canal, avec profils nommés (DEC-296 (2)) | §3.10 |
| `Q-16` rupture, plasticité, projection, mélange ? | Rupture, déformation, mélange : dans le dépôt partagé (DEC-296 (1), DEC-346). Projection : retirée, accordé par le mainteneur (DEC-345, DEC-264) ; sous-pas par îlot à la place | §3.14, §13 |
| `Q-17` un ou deux mouvements de personnage ? | Deux, un rapide à requêtes et un simulé (DEC-296 (3)), écrits par nous (DEC-176) | §3.13 |
| `Q-18` prédiction active par défaut ? | Oui dans les modules réseau (DEC-296 (4)) | §3.12 |
| `Q-19` quelle option de déterminisme ? | Celle de DEC-298 (1), avec cuisson identique partout | §3.12, §3.19 |
| `Q-20` rejeu complet ou par îlot ? | Par îlot dès P5 (DEC-330) | §3.12 |
| `Q-21` capteurs et traversant rapide ? | Non : test de balayage ajouté (DEC-330) | §3.10 |
| `Q-22` tables de face d'origine par défaut ? | Sur demande seulement ; les indices de matière par triangle, toujours | §3.19 |

### 2.3 Ce que le brief de P5 et les décisions demandent

| Demande | Prise en compte | Où |
|---------|-----------------|-----|
| Brief : aucun fil créé par la physique | adaptateur de tâches ; test `physics_creates_no_thread` | §3.3, §12 |
| Brief : D3, interpolation lisse | celle de P1 | §3.7 |
| Brief : D4, zéro allocation | tampons à capacité gardée ; tests C-2 | §6 |
| Brief : D12, grande précision, prédiction | régions placées en `f64` ; rejeu par îlot | §3.5, §3.12 |
| Brief : D16, corps endormis gratuits | sommeil à chaque étage | §3.7.8 |
| Brief : T-CPU-4, T-CPU-5, T-CPU-6 | §8 de la tête | §8 |
| Brief : C-4, CMP-1, C-5 | `bench/physique-scaling`, `bench/cmp-objets-dynamiques`, `bench/scene-immobile-cpu` | §12 |
| Brief : exemple `examples/p5-physique` | lot `physique-exemple-et-bancs` | §14 |
| Brief : surface de commande minimale | §9 de la tête, tout compris | §9 |
| Brief : choix des liens et version de Jolt | §10 de la tête : interface, candidats, ponts | §10 |
| DEC-116 : 120 pas par seconde | pas de P1 | §3.7 |
| DEC-136 : tout est multijoueur | rejeu, ordre canonique, écritures datées | §3.12 |
| DEC-154 : maths de `t3dd_math` dans les systèmes prédits | toute notre arithmétique prédite passe par `t3dd_math` | §3.12 |
| DEC-173 : répartiteur CPU/GPU | effets sur GPU, version processeur à budget réduit | §3.17 |
| DEC-174 : jeu sur processeur, effets sur GPU sans retour | §3.17 | §3.17 |
| DEC-175 : banc avant P5 | lu sous DEC-296 et DEC-346 : le banc donne les chiffres de Jolt, Rapier et PhysX en repère | §10 de la tête |
| DEC-345 : ragdolls par sous-pas, lecture « au pas k » en P5, véhicules à chaque sous-pas, contact rejoué et non rejoué compté | §3.14, §3.12, §3.15 | — |
| DEC-346 : moteur sur toutes les plateformes ; module Jolt partagé ; Box3D hors du choix | §10 de la tête, §3.1 | — |
| DEC-355 (Q-23 du réseau) : quatre modes de corps, un seul par îlot | §3.12.9 | — |
| DEC-360 : `CombatBones` défini dans `t3dd_physics`, écrit par l'animation | §3.14.7, §4 | — |
| DEC-176 : 120 Hz, déterminisme même binaire, contrôleur à nous, véhicules en module éteint | §3.7, §3.12, §3.13 (contrôleur de la bibliothèque, complété ; DEC-362), §3.15 | DEC-362 révise le contrôleur |
| DEC-296 : dépôt partagé de Jolt, rupture, déformation, mélange ; trois réponses ; deux mouvements ; prédiction active | §3.3, §3.10, §3.13, §3.14, §3.12 | — |
| DEC-298 : déterminisme Jolt dans les modules qui prédisent ; un système en double précision (révisé par DEC-330) | §3.12 ; §3.5 | — |
| DEC-313 : état de l'art vérifié | §8 de la tête, pages lues le 2026-12-18 | §8 |
| DEC-323 : tout sourcé, aucun doublon | §2.5 et §2.6 ci-dessous | — |
| DEC-330 : dix réponses | 32 et 64 bits (§3.5) ; un pas de retard et prédiction (§3.13.5) ; deux copies légères (§3.4) ; requêtes en lots (§3.8) ; balayage (§3.10) ; rejeu par îlot (§3.12) ; déplacement par commande datée (§3.4.4) | — |
| DEC-332 : jamais une technique brevetée | §8 « Brevets » de la tête | — |
| DEC-334 : index à nous, événements triés, matériaux prouvés, grille de foule en P6 | §3.8 (l'esprit gardé, l'index de la bibliothèque ; écart §13.1), §3.9 (tri de la bibliothèque), §3.11 (table envoyée à la bibliothèque, D-8) ; renvoi P6 | écart |
| DEC-335 : aucun retard avec la physique près du joueur, une image au loin | §3.14.5 | — |

### 2.4 Exigences des specs voisines, prises ici ou renvoyées

| Exigence voisine | Prise ici | Renvoi |
|------------------|-----------|--------|
| terrain `EX-10`, `EX-65` : matière physique par point, requête de sol | la porte des requêtes rend le matériau de la cellule du champ de hauteur | la requête de sol complète (hauteur, pente, couche, trou) est au terrain (P6), qui peut lire notre porte |
| terrain `EX-11`, `EX-25` : collision mise à jour en place, terrain modifiable en jeu | `physics.heightfield.set`, datée, réveille les corps posés (§3.18) | la retouche du relief est au terrain |
| terrain `EX-12`, `EX-63` : un seul test de trou | la collision lit la même valeur de trou que le terrain (`MATERIAL_HOLE`) | la valeur est au terrain |
| terrain `Q-11` : collision du terrain modifié | §3.18 | — |
| animation `EX-16` : animation avant physique, contrat de retard | §3.14.5 | — |
| animation `EX-46` : informations de sol par lots | requêtes de sol en lot du pas, avant l'évaluation | — |
| animation `Q-4` : latence animation-physique | DEC-335, §3.14.5 | — |
| réseau `EX-38` : état physique répliqué comme un composant | l'état d'un corps actif est un composant prédit de l'ECS | réplication : P9 |
| réseau `EX-41` : synchronisation des pas | — | P9 |
| réseau `Q-23` : mode de réplication des corps | quatre modes par corps (`none`, `interpolate`, `soft_correct`, `island_replay`), un seul par îlot, choisis par P9 (DEC-355) ; la physique garde `choose_replayed_islands` et les corps suivis, et donne la liste des îlots (§3.12.9) | P9 |
| `EX-31` (spec physique) : dilatation du temps bornée | la physique suit le pas de la piste, rien de plus | P9 et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` |

## 2.5 Ce qui existe déjà et que ce design réutilise

Règle de DEC-323 : ce qui existe se référence et ne se réécrit pas. Chaque ligne dit ce que la
physique prend, d'où, et ce qu'elle n'écrit donc pas.

| Ce qui existe | Où (design validé ou crate) | Ce que la physique en fait | Ce qu'elle n'écrit donc pas |
|---------------|------------------------------|----------------------------|-----------------------------|
| Pas fixe, temps entier, rattrapage borné | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.3 à §3.6 (`t3dd_frame`) | ses systèmes tournent à chaque pas de la piste | aucun accumulateur, aucune borne de temps |
| Famille à cadence et à budget, `SubSteps(n)`, quota relevé | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9 ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`family`) | la famille `physics_solve` ; le quota sert la dégradation douce et se rejoue | aucun réglage de budget à elle ; aucun régulateur à elle |
| Publication par pas, interpolation, téléportation publiée | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9 | la physique écrit `Placement` ; la publication fait le reste | aucune interpolation, aucun état précédent gardé |
| Présentation tardive (`LatePresented`) | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.12 | le personnage du joueur porte ce commutateur ; la physique fournit sa fonction de prédiction | aucun second chemin de latence |
| Pause, pas à pas, ralenti | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9 | rien à faire : un pas qui ne part pas ne coûte rien | aucune commande de pause physique |
| Rôles des pistes, rafales de resimulation, effets datés à clé | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 | le rejeu par îlot tourne dans une rafale ; les sons de choc portent la clé | aucune boucle de rejeu à part ; aucun registre d'effets |
| Actions de jeu datées, ordre `(target_tick, player, source, seq)` | `commandes.md` §3.16 | toute écriture sur un corps simulé est une action datée | aucune file d'entrées à elle |
| Classes `predicted`, `cosmetic`, `derived`, commutateur `Predicted`, portées `all` et `marked` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17, §3.20 | corps actifs et personnages prédits ; dessin de débogage cosmétique | aucune règle de classe à elle |
| Photo par pas, photo complète, ressources `RollbackCopy` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2 | les composants et ressources prédits de la physique y entrent | aucune photo de l'ECS à elle |
| Anneau d'événements par pas, lecteurs à curseur, compteur de pertes | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.10 | les événements de physique sont des types `Event` | aucun canal d'événements à elle |
| Clé d'événement de présentation | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.20 (`#[event(presentation)]`) | sons et particules de choc | — |
| Origine de lot « cellule datée » | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.2 (`BatchOrigin::Cell`), `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17 point 1 | les corps fixes d'une cellule entrent au pas daté | aucun chargement à elle |
| Index de cases unique du monde | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19 (seconde passe), P6 `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` | la grille de perception des foules est cet index (DEC-334) | aucune grille à elle |
| La bibliothèque Trillion3D-Physics | dépôt partagé `../Trillion3D-Physics` (DEC-296, DEC-346) | toute la simulation (§3.1.1) | aucun solveur, aucun index, aucun personnage, aucune poupée, aucun véhicule à elle |
| Positions `f64`, `Placement`, `GlobalPlacement` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12 ; `t3dd_math::WorldPosition` | position canonique des corps | aucun type de position à elle |
| Boîtes, rayons, sphères, plans, tirage Philox, option `deterministic` | `t3dd_math` (`Aabb`, `Ray`, `Sphere`, `Plane`, `draw`, `transcendental`) | rayons d'entrée, vitesse libre des personnages, graines de destruction | aucune bibliothèque de maths à elle (DEC-072) |
| Tâches à charge fixe, enfants d'un nœud, bandes, vol par domaine | `ordonnanceur.md` §3.7, §3.23 | les tâches de Jolt sont des enfants du nœud (D-2) | aucun pool de fils |
| Arènes par fil et prêts par tâche (`WorkerArena`, `TaskScratch`), compteur d'allocations d'essai | `t3dd_alloc` (`crates/t3dd_alloc/src/arena.rs`) | allocateur temporaire du moteur physique ; tests C-2 | aucun allocateur à elle |
| Empreinte du monde, par composant | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`world.get_fingerprint`, `crates/t3dd_ecs/src/fingerprint/mod.rs`) | l'empreinte du moteur physique est un composant prédit, couvert par elle (§3.12.6) | aucune commande d'empreinte à elle |
| Couper un système, un module | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`system.disable`), `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`module.disable`) | couper la physique sans arrêter le monde (EX-17) | aucune commande à elle |
| Rejeu depuis un pas | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`frame.resim.run`) | provoquer un rejeu par îlot pour un essai | aucune commande à elle |
| Catégories du dessin de débogage | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (famille `debug.*`, `debug.draw.<catégorie>.enabled`) | catégories `debug.draw.physics_*` | aucun réglage de dessin à elle |
| Cuisson par sorte, clé d'action, empreinte de contenu | spec 018 (`CookKind`, `ActionKey`), `t3dd_collections` (`ContentHash`) | la sorte `physics` (§3.19) | aucune clé de cuisson à elle |
| Lecture « au pas k » du monde, un seul historique | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, avancée de P9 à P5 (DEC-345) | état des corps suivis et état interne du moteur au pas k | aucun historique à elle |
| Registre de réglages, relevé des réglages `simulation` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (`t3dd_settings`) | tous les réglages `physics.*` | aucun fichier de réglages à elle |
| Registre de commandes, trois surfaces, essai à blanc, annulation | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`t3dd_command`) | toutes les commandes `physics.*` | aucune console à elle |
| Modules au choix, faits du matériel, modules bloqués | `core.md` §3.2, §3.6 | modules `physics`, `vehicle`, `destruction` ; effets GPU bloqués sans le matériel | — |
| Rejeu d'une partie, empreintes tous les M pas | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.11, §3.16 point 10 | l'empreinte d'état physique s'ajoute aux empreintes | aucun enregistreur à elle |
| Dessin de débogage commun | P3 (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`) | canaux physiques | aucun dessin à elle |
| Chargement et cache adressé par contenu | P4 (DEC-328) | formes cuites chargées comme tout asset | aucun cache à elle |

## 2.6 Qui possède quoi

| Donnée ou action | Propriétaire unique | Lecteurs | Écrivain |
|------------------|---------------------|----------|----------|
| position canonique d'un corps (`Placement`, `f64`) | ECS (P1) | rendu, son, IA, réseau, physique | système prédit `physics.collect` pour les corps dynamiques actifs ; le jeu, par commande datée, pour les cinématiques et les téléportations |
| vitesses, sommeil d'un corps (`BodyMotion`) | `t3dd_physics_bodies` (composant de l'ECS) | jeu, réseau, animation | `physics.collect` |
| état complet de la simulation (masses, inerties, contacts, démarrage à chaud) | la bibliothèque Trillion3D-Physics, par `t3dd_physics_backend` | la physique seule | `jolt_step` |
| formes cuites | P4 (spec 018), sorte `physics` écrite dans `t3dd_physics_cook`, qui appelle `joltCook` | la bibliothèque | le cuiseur de P4 |
| porte des requêtes | `t3dd_physics_query` (l'index est celui de la bibliothèque) | tout fil, par lot | fenêtres W1 et W2 |
| table de matériaux, exceptions par paire | `t3dd_physics_rules` (ressource prédite du monde), envoyée à la bibliothèque (D-8) | bibliothèque (combinaison), son, effets | commandes datées |
| canaux, profils | `t3dd_physics_rules` (ressource prédite), envoyés en filtres | bibliothèque | commandes datées |
| ensemble des paires en contact | la bibliothèque (`PairIndex`), sauvé dans `SolverState` (D-5) | événements | `jolt_step` |
| files d'événements | ECS (anneau, P1) | tout système, commandes | `physics.events` |
| régions de simulation | `t3dd_physics_bodies` | commandes, éditeur | `physics.regions` (daté) |
| état interne du moteur des îlots actifs d'un pas | ressource prédite du monde `SolverState`, gardée par la photo du monde (DEC-345) | rejeu par îlot | `physics.solver_state` |
| état d'un personnage | `t3dd_physics_character` (composant prédit) | animation, caméra, réseau | `physics.characters` |
| poses cibles, profils par partie d'une poupée | animation (P6) écrit, `t3dd_physics_ragdoll` déclare le composant | `physics.ragdoll_drive` | animation |
| pilotage, réflexes, mélange d'une poupée | la bibliothèque | — | `jolt_step` |
| pose mélangée d'une poupée (`RagdollBlendedPose`) | `t3dd_physics_ragdoll` | animation (lit seulement) | `physics.collect` |
| os de combat (`CombatBones`) | défini dans `t3dd_physics` (DEC-360) | `physics.kinematic_targets` | animation |
| collision du terrain | la bibliothèque ; composants dans `t3dd_physics_bodies` | Jolt | commande datée `physics.heightfield.set` |
| paramètres des vagues | eau (P6) | `physics.buoyancy`, puis la bibliothèque (modèle de vagues) | eau |
| liste des collisionneurs d'effets | `t3dd_physics_bodies` | effets GPU (P6) | `physics.effects_colliders` |
| état d'un véhicule | la bibliothèque ; composant lu dans `t3dd_physics_vehicle` | jeu, son, réseau | `jolt_step` ; commandes `vehicle.*` |
| graphe de soutien et morceaux | `t3dd_physics_destruction` | jeu, effets | `destruction.fracture` |
| budget de la physique | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (réglage de famille) | la famille `physics_solve` | réglage |

## 2.7 Demandes aux autres designs

Une demande s'écrit ici ; le design concerné la prend par une précision de son texte, avec l'accord
de son propriétaire. Aucune n'est un changement de promesse.

| Design | Demande | Pourquoi |
|--------|---------|----------|
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (P1) | la **lecture en vue « au pas k »** d'un composant ou d'une ressource prédits, dans la fenêtre de la photo, sans toucher l'état courant : avancée de P9 à P5 par DEC-345 | le rejeu par îlot lit l'état des corps suivis et l'état interne du moteur au pas k (§3.12.4) ; un seul historique, celui du monde |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (P1) | rien d'autre : `RollbackCopy` à capacité fixe suffit pour `SolverState`, la table de matériaux et les profils | — |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (P1) | une famille `physics_solve` déclarée par le module `physics`, prédite, à quota fixe ou relevé par l'autorité (déjà prévu, §3.16 point 9) | dégradation douce rejouable |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (P1) | rien d'autre : la fonction de présentation tardive du personnage passe par le trait de §3.12 ; le rejeu d'essai passe par `frame.resim.run` | — |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (P1) | inscrire `physics` (déjà nommé), `vehicle`, `destruction` dans la table des modules avec leurs domaines (déjà dans la table §3.2) ; inscrire les nouvelles crates par `tools/crates.tsv` | — |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (P1) | rien : l'adaptateur de tâches donné à la bibliothèque (D-2) est écrit ici, sur les tâches à charge fixe et l'imbrication (§3.7, §3.23 point 9) | — |
| terrain (P6) | donner les tuiles de hauteur cuites et la valeur de trou unique ; appeler `physics.heightfield.set` pour une retouche | collision en place (EX-11) |
| eau (P6) | les paramètres du modèle de vagues, que la bibliothèque évalue (`jolt_wave_buffer`) | flottaison (§3.18) |
| animation (P6) | écrire les poses cibles et les profils de poupée dans le composant déclaré ici, et `CombatBones` (défini dans `t3dd_physics`, DEC-360) ; lire `RagdollBlendedPose` au même pas près du joueur ; actes et profils seulement, réflexes dans la bibliothèque (DEC-362) | DEC-335, DEC-360 |
| foules (P6) | la grille de perception est l'index de cases unique du monde ; elle lit notre porte pour les rayons | DEC-334 |
| effets (P6) | lire la liste des collisionneurs d'effets ; jamais écrire la physique de jeu ; écarter les brevets du §8 | DEC-174 |
| réseau (P9) | appeler `choose_replayed_islands` avant une rafale ; porter le lissage visuel des corrections ; quatre modes de corps (DEC-355) ; `run_at_step` remplace `snapshots_kept` et `run_on_leaves` (§3.8.12) | §3.12 |
| éditeur (P8) | l'éditeur d'asset de poupée, sur les commandes de §9 | — |
| cuisson (P4, spec 018) | inscrire la sorte `physics` (`CookKind`) de `t3dd_physics_cook` dans la table des sortes ; classe `Identical` (018 EX-36, DEC-298) | EX-29 |

## 2.8 Ce qui est repris de la spec comme barre à dépasser

La spec relève ce qu'Unreal fait bien (section 13). Ce design le garde **en idée**, jamais dans sa
forme, et dit comment il le dépasse.

| Ce qu'Unreal fait bien (spec §13) | Ce que nous en faisons |
|-----------------------------------|------------------------|
| deux copies et paquets datés | deux copies **légères**, sans horodatage par propriété : le pas daté suffit |
| mise à jour par propriétés modifiées | marques de ligne de l'ECS : seules les lignes écrites partent |
| résultats minimaux | cinq valeurs par corps actif |
| interpolation et lissage d'erreur | interpolation de P1 ; lissage de correction à P9 |
| filtrage riche | 64 canaux, trois réponses, profils, liste d'ignorance, plus un mot de filtre par forme |
| type de collision à six valeurs | séparé en deux décisions : simulation (trois réponses) et requête (trois réponses) |
| sonde | capteur, plus test de balayage |
| trois contextes de lecture d'une requête | deux fenêtres : W1 (systèmes prédits, début du pas) et W2 (non prédits, fin du pas) |
| pré-filtre et post-filtre | filtre par mot (pré) et filtre de résultat par requête (post), sans rappel |
| rappels purs typés | systèmes prédits à entrées datées, sans rappel |
| modification de contacts | combinaison de matériaux, échelles de masse, troisième réponse, par la table |
| commandes à usage unique | actions datées de P1 |
| cible cinématique | `target_pose` |
| historique borné, resimulation par îlot | rejeu par îlot dans la fenêtre de la photo du monde, sans historique à nous (DEC-345) |
| pause, pas à pas | P1 |
| visualisation par canaux, enregistrement | dessin commun, rejeu de P1, empreinte d'état |
| un asset physique par squelette, profils, paires sans collision | asset de ragdoll cuit, profils, table fixe de paires |
| cuisson par contenu | la sorte `physics` de la cuisson de P4 : clé d'action et empreinte de contenu de la spec 018, résultat identique entre architectures |
| successeur modulaire du mouvement | l'idée « l'état ne change que par des voies déclarées » ; la forme est à nous : vitesse libre projetée sur des contraintes composées, sans table d'états (§3.13.2) ; une action par pas |
| comparaison au pas passé, niveaux de détail, synchronisation | comparaison au pas enregistré, vitesses actives ; synchronisation à P9 |
| seuils par corps | seuils par corps, réglables |

## 2.9 Invariants et cas limites de la spec : ce que devient chacun

Les invariants de la spec (§8) décrivent Unreal et Jolt. Ce design garde l'idée quand elle sert, et
la remplace sinon.

| Invariant de la spec | Ce qu'il devient ici |
|----------------------|----------------------|
| `INV-1` jeu et simulation ne se touchent pas | gardé : l'ECS et le solveur ne se lisent que par les lots d'entrée et de sortie du pas |
| `INV-2` toute modification par paquet daté | gardé, par les actions datées de P1 |
| `INV-3` un résultat ancien n'écrase pas une écriture récente | rendu sans objet : la sortie d'un pas suit son entrée dans le même graphe ; une écriture datée d'un pas futur attend son pas |
| `INV-4` un corps détruit sort des résultats futurs | gardé ; l'identifiant reste réservé tant que la fenêtre de rejeu peut le nommer (§3.12.2) |
| `INV-5` filtre de simulation symétrique | gardé, prouvé par test sur toutes les paires de profils |
| `INV-6` filtre de requête au plus faible des deux sens | gardé pour les requêtes (§3.10) |
| `INV-7` statique immobile, cinématique non poussé | gardé |
| `INV-8` événements après la synchronisation des poses | gardé : `physics.events` suit `physics.collect` |
| `INV-9` chaîne de pas ordonnée | gardé par le graphe du pas de P1 |
| `INV-10` rappel avec entrée par défaut | rendu sans objet : aucun rappel |
| `INV-11` sous-pas qui partagent les modifications | gardé : l'entrée s'applique au premier sous-pas, les forces valent pour tout le pas |
| `INV-12` requête jamais à moitié | gardé : aucune requête pendant `jolt_step` |
| `INV-13` pas d'ajout pendant le pas du solveur | gardé : créations et destructions par mots de commande, exécutés au début de `jolt_step` seulement |
| `INV-14` filtre de couches symétrique | gardé |
| `INV-15` déterminisme sous conditions | élargi : ordre canonique de tout ce que la physique produit (§3.12) |
| `INV-16` restauration avec les mêmes corps et identifiants | gardé et outillé : identifiants canoniques, corps réservés dans la fenêtre |
| `INV-17` comparaison au pas enregistré | gardé (EX-30) |

| Cas limite de la spec | Réponse du design |
|-----------------------|-------------------|
| `CL-1` temps perdu | rattrapage borné de P1, temps perdu compté et dit (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6) |
| `CL-2` forces moyennées sur un temps variable | sans objet : pas fixe ; une force vaut pour le pas visé |
| `CL-3` cible cinématique répétée | la dernière écriture datée du pas gagne ; la vitesse se déduit de la seule cible retenue, et elle se lit (`physics.body.get`) |
| `CL-4` pose écrite pendant un pas asynchrone | sans objet : l'écriture est datée et appliquée à l'entrée de son pas |
| `CL-5` événement sur objet détruit | identifiant générationnel ; fin de paire émise au pas de la destruction |
| `CL-6` entrée d'index qui ne correspond plus | impossible par construction : les mots `REMOVE` sont exécutés avant toute requête du pas ; un test le garde |
| `CL-7` requête pendant la mise à jour | impossible : la porte n'appelle jamais la bibliothèque pendant `jolt_step` (`query_never_during_step`) |
| `CL-8` deux scènes | régions : une requête porte sa région ou sa position `f64`, jamais un verrou |
| `CL-9` recouvrements manqués à grande vitesse | capteurs et test de balayage |
| `CL-10` sommeil des non-dynamiques | pas d'état de sommeil pour un statique ni un cinématique |
| `CL-11` matériaux de requête décalés | une seule table, versionnée, lue au pas |
| `CL-12` rejeu et créations dans la fenêtre | les créations sont des actions datées rejouées ; les identifiants restent réservés |
| `CL-13` pas fixe sans rattrapage sous 30 images | rattrapage de P1, indépendant de la cadence d'écran |
| `CL-14` commande pour un pas passé | action en retard : règle de P1 (`commandes.md` §3.16) |
| `CL-15` balayage de départ en pénétration | le personnage rapide sort par la résolution de plans ; la requête le signale par un drapeau |
| `CL-16` capacités silencieuses | erreur et croissance (§3.7.9) |
| `CL-17` rayon sur une arête commune | requête « rayon épais » : balayage de sphère de rayon réglable, au choix par requête |
| `CL-18` maillage dynamique | refusé à la création, avec la raison ; enveloppes convexes proposées |
| `CL-19` limites du balayage linéaire | documentées ; sous-pas par îlot pour les objets longs qui tournent vite |
| `CL-20` capteur statique et corps endormi | règle écrite : un capteur garde ses paires quand le visiteur dort ; il ne les perd qu'à la sortie |
| `CL-21` échelle invalide | échelle corrigée à la cuisson ; une échelle changée en jeu reconstruit la forme hors du pas |
| `CL-22` personnage virtuel hors du monde | nos personnages ont un corps cinématique intérieur, vu des capteurs et des requêtes |
| `CL-23` modification hors pas pendant le rejeu | impossible : toute modification est datée, donc rejouée |
| `CL-24` unités | le moteur compte en mètres ; aucune mise à l'échelle à la frontière |
