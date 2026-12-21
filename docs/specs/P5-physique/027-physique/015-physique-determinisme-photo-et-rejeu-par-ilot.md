# physique — 3.12 Déterminisme, photo sans état caché, rejeu par îlot
Index : [physique](009-physique-sommaire-et-validation.md)

### 3.12 Déterminisme et rejeu par îlot

Décisions : tout est multijoueur par défaut, client prédictif avec retour en arrière (DEC-136) ;
« même binaire, même machine » par défaut (DEC-176) ; déterminisme entre architectures dans les
modules qui prédisent ou rejouent, cuisson identique partout (DEC-298 (1)) ; prédiction physique
active dans les modules réseau (DEC-296 (4)) ; rejeu par groupe d'objets dès P5 (DEC-330).

#### 3.12.1 Trois niveaux de déterminisme

| Niveau | Ce qu'il garantit | Quand | Comment |
|--------|-------------------|-------|---------|
| ordre canonique | même résultat quel que soit le nombre de fils, l'ordre d'arrivée des entrées, la forme de l'index | **toujours** | tri par `BodyKey` canonique à l'entrée, à la sortie, aux événements, aux requêtes |
| même binaire, même machine | même résultat d'un lancement à l'autre sur la même machine | `math.deterministic` faux (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | ordre canonique ; solveur déterministe sous mêmes appels (Jolt 5.7 : « toujours déterministe », notes du 2026-11-14) |
| entre architectures | même empreinte sur x86-64 et arm64, et entre compilateurs | `math.deterministic` vrai, ce que demandent les modules qui prédisent ou rejouent (DEC-298) | option de compilation du solveur (Jolt : déterminisme entre plateformes, environ 8 % annoncés, spec flux F point 11) ; `math.deterministic` de `t3dd_math` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; cuisson identique (§3.19) |

**Aucun réglage à nous** : le niveau suit le réglage de build `math.deterministic` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`. Quand il
est vrai, le pont construit la bibliothèque avec l'option de déterminisme entre plateformes de Jolt.

**Ce qui manque à la bibliothèque (demande D-6).** Son fichier de construction laisse
`CROSS_PLATFORM_DETERMINISTIC` à `OFF` (option de Jolt, éteinte par défaut). DEC-298 l'exige dans les
modules qui prédisent ou rejouent. Trois choses à écrire dans son dépôt :
1. une option de construction qui passe `CROSS_PLATFORM_DETERMINISTIC` à `ON`, pour la bibliothèque
   native, le module web et `joltCook` ;
2. sur le chemin d'un pas, ses propres calculs sans les fonctions transcendantes de la plateforme
   (`std::cos`, `std::asin`, `std::sqrt` d'une autre bibliothèque mathématique) : ceux de Jolt, qui sont
   déterministes sous l'option ; son code des poupées, du personnage et de la vue en emploie aujourd'hui ;
3. le **gel hors de vue** (corps au-delà de la portée gelés, décoratifs simulés en vue seulement, le
   module des poses) dépend de la vue d'une machine : un interrupteur par corps l'éteint pour tout
   corps prédit. **Coût annoncé (EX-15)** :
celui que `prep-physique-determinisme` mesure, publié dans `physics.status` (« niveau, coût mesuré sur
cette plateforme »), jamais supposé.

**Ce qui casse le déterminisme, et la parade de chaque cas** (sources : spec flux F point 11 ;
étude `004-…` §2.6 ; notes de Box3D sur sa discipline des flottants, citées par un tiers, étude
`008-…`) :

| Cause | Parade |
|-------|--------|
| fusion multiplication-addition selon la machine | aucune dans `t3dd_math` sous `deterministic` ; l'option de Jolt l'exclut (D-6) |
| fonctions transcendantes de la plateforme | `t3dd_math::transcendental` (portable) ; refus des maths de la plateforme dans un système prédit (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, attribut `predicted`) |
| tri, tas, tables de hachage de la bibliothèque standard | tris stables à nous ; aucune table de hachage parcourue dans un système prédit (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| ordre des rappels de Jolt, ordre des corps actifs | relevés rejoués dans l'ordre des paires par la bibliothèque (§3.9) ; poses dans l'ordre des identifiants (D-11) |
| ordre de création | `BodyKey` donnés dans l'ordre des identités stables (§3.12.2) |
| requêtes de phase large non déterministes | résultats triés en Rust (§3.8.7) |
| état caché d'une structure (arbre, cache de paires) | résultats indépendants de l'arbre ; état de la bibliothèque sauvé par îlot, paires comprises (§3.12.3, D-5) |
| quota de budget selon la vitesse de la machine | quota relevé par l'autorité ou compte fixe (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9) |
| réglage qui change le résultat | réglages `simulation` relevés et rejoués (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) |

#### 3.12.2 Identités et ordre canonique (EX-34)

- **Donner un `BodyKey`.** Les créations d'un pas sont triées par identité stable (`StableIdentity`,
  ou `NetIdentity` sous réseau, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) avant de recevoir leur index ; l'index pris est **le plus
  petit libre** de la région. Deux machines qui créent le même ensemble de corps au même pas, dans
  n'importe quel ordre d'appel, donnent les mêmes index.
- **Rendre un index.** Un index libéré n'est réemployé qu'après la fenêtre de rejeu de P1 : un rejeu
  ne voit jamais un index réemployé (INV-4 de la spec).
- **Ce que la règle couvre** : tout ce qui entre par une action datée ou un lot de cellule. **Ce
  qu'elle ne couvre pas, et pourquoi** : deux histoires différentes (un serveur qui crée A au pas 10
  et B au pas 11, un autre l'inverse) donnent deux tables différentes. Ce n'est pas un rejeu : c'est
  une autre partie. Unreal trie ses contacts par identifiants de particules et le code note que deux
  ensembles identiques créés dans un autre ordre divergent (spec flux K point 5, PHY-F12) ; ici,
  l'ordre dans un pas ne compte plus.
- **La bibliothèque reçoit l'identifiant moteur** de chaque corps dans le mot `ADD` (emplacement et
  génération donnés par l'appelant, le module du monde) : l'emplacement est l'index du `BodyKey`, et
  l'ordre interne suit la clé canonique.
- **Test** : `same_set_any_creation_order_same_result` (10⁴ corps créés au même pas dans 100 ordres
  tirés : une seule empreinte).

#### 3.12.3 La photo, sans état caché (T-PHY-6, EX-32)

| État | Où il vit | Dans la photo de l'ECS ? | Comment il revient |
|------|-----------|:---:|--------------------|
| pose, vitesses, éveil des corps | `Placement`, `BodyMotion`, `BodyAwake` | oui (types prédits, par ligne ou par bloc, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2) | restauration de P1 |
| ensemble des paires en contact | `PairIndex` de la bibliothèque, rangé dans `SolverState` (D-5) | oui | restauration filtrée de la bibliothèque |
| table de matériaux, profils, table des réponses | ressources prédites de `t3dd_physics_rules` | oui | restauration de P1 |
| régions (origines, cellules) | ressource prédite `Regions` | oui | restauration de P1 |
| état des personnages, des véhicules, pilotage des poupées | composants prédits ; leur état interne dans la bibliothèque, rangé dans `SolverState` (D-5) | oui | restauration de P1, puis de la bibliothèque |
| file des actions datées futures | P1 (journal des actions) | à P1 | P1 |
| **état interne du moteur** des îlots actifs (démarrage à chaud, cache de contacts, appartenance aux îlots) | ressource prédite `SolverState` (`RollbackCopy` à capacité fixe), écrite chaque pas par `physics.solver_state`, sous l'option `rollback` | **oui** : la photo du monde la garde (DEC-345 : un seul historique, celui du monde) | lue au pas N par la vue « au pas k », puis restauration filtrée du moteur (§3.12.4) |
| empreinte du moteur par région | composant prédit `RegionDigest` (`ContentHash`) d'une entité par région | oui | restauration de P1 ; couvert par `world.get_fingerprint` |
| phase large | dans la bibliothèque | non : donnée dérivée | refaite par Jolt après la restauration ; résultats triés indépendants de son état (§3.8.7) |
| files d'événements | anneau de P1 | non : dérivées | réécrites par le pas rejoué |

**Pourquoi l'état du moteur est une ressource du monde.** DEC-345 veut un seul historique, celui du
monde : la physique n'en garde pas. Le ranger par **îlot actif** fait suivre son coût aux corps utiles,
pas au monde entier (EX-32) : Jolt sauve tous les corps de sa phase large sans filtre, fixes compris
(spec flux J point 7) ; la bibliothèque sauve aujourd'hui des corps listés et l'état global, sans
contacts (le module de passation d'état). Demande D-5 : la sauvegarde filtrée de Jolt, contacts et
liaisons compris, plus les états propres à la bibliothèque (paires, personnages, poupées, corps gelés).

**Preuve qu'aucun état n'est caché** : `physics_resim_identity` restaure au pas N, rejoue jusqu'au
pas courant sans changer aucune entrée, et compare l'empreinte au premier passage : égalité exigée,
sur la bibliothèque, au banc et en CI.

#### 3.12.4 Le rejeu par îlot (DEC-330, EX-16, Q-10, Q-20)

**Ce que la boucle de P1 donne déjà.** Une rafale de resimulation rejoue le graphe du pas n fois, sans
passer par le conducteur, et seulement pour les entités prédites dans la portée `marked` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
§3.15, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17). La physique ne refait pas cette boucle : elle dit **quels corps rejouent**, et
**comment les autres se tiennent** pendant la rafale.

**Les étapes.**

1. **Réception** (P9). Un état du serveur arrive, daté du pas N, pour des corps.
2. **Comparaison** (`choose_replayed_islands`, §3.12.5). Pour chaque corps, l'état reçu se compare à
   l'état **enregistré au pas N** sur ce client, lu par la vue « au pas k » du monde (avancée en P5, DEC-345).
   Les corps hors seuil forment l'ensemble D.
3. **Fermeture par îlots.** R = l'union des îlots qui contiennent un corps de D à **un pas
   quelconque** de N au pas courant. L'appartenance aux îlots se lit dans `SolverState`, au pas k, par
   la même vue (une liste de `BodyKey` par îlot, petite).
4. **Marquage.** Les entités de R reçoivent le commutateur `Predicted` de P1 pour la rafale (portée
   `marked`) ; à la fin, il revient à sa valeur d'avant. Un corps toujours prédit (celui du joueur)
   l'a déjà.
5. **Premier pas rejoué (N).** La photo de P1 remet l'état ECS des entités marquées au pas N, puis
   écrit l'état du serveur pour les corps de D. `physics.solver_state`, en rafale, lit `SolverState` au pas N et **restaure l'état du
   moteur des îlots de R** au pas N, par la restauration filtrée de la bibliothèque (demande D-5 ; Jolt :
   sauvegarde et restauration par parties avec filtre de corps et de contacts, notes de 5.2.0).
6. **Corps suivis.** Les corps de la région qui ne sont pas dans R mais qui touchent la boîte d'un
   îlot de R sont **suivis** : pendant la rafale, ils deviennent cinématiques et prennent, à chaque pas
   rejoué k, leur pose enregistrée au pas k (vue « au pas k »). Ils poussent R, R ne les pousse pas.
   C'est le contrat d'Unreal (« les autres suivent l'historique », spec flux E point 2), rendu exact :
   une pose enregistrée, pas une valeur courante.
7. **Contact entre un corps rejoué et un corps suivi** (DEC-345). Si, pendant la rafale, un corps de R
   touche un corps suivi qu'il ne touchait pas au premier passage (paire absente de l'ensemble
   enregistré au même pas), ce contact est
   compté (`physics.resim.status`), le corps suivi garde sa trajectoire enregistrée, et il entre dans
   la liste de surveillance de la correction suivante. La rafale n'est pas recommencée : son coût
   reste borné.
8. **Fin de rafale.** Les corps suivis reprennent leur état courant (inchangé) et leur sorte ; les
   commutateurs `Predicted` reviennent ; les événements de présentation passent
   par le registre de P1.

**Budget.** Une rafale de rejeu par îlot coûte au plus `physics.resim.budget_permille` du pas. Si
(corps de R) × (pas à rejouer) dépasse l'estimation du budget, la physique ne rejoue pas : elle écrit
l'état du serveur **au pas courant** pour les corps de D (comme une téléportation datée), le compte,
et laisse le lissage visuel à P9. Le jeu reste juste ; l'écart se voit moins que l'attente. Test :
`resim_over_budget_snaps_and_says`.

**Unreal fait** un rejeu dans la tâche physique, « travail en cours », éteint par défaut, avec des
chemins non pris en charge (callbacks du fil de jeu, PHY-F13, PHY-F19, CL-12). **Nous faisons** un
rejeu par îlot dans les rafales de P1, actif en réseau, sans rappel à exclure. **Gain attendu** : coût
proportionnel aux îlots touchés. **Banc** : `prep-physique-retour` (photo, restauration, rejeu de
6 pas ; 100 à 10 000 corps actifs ; un îlot touché parmi 100).

#### 3.12.5 Le déclenchement d'une correction (EX-30)

- **Comparaison au pas enregistré**, jamais à l'état courant (INV-17 de la spec), seulement si le pas N
  est dans la fenêtre de P1, et une fois par état reçu.
- **Seuils**, tous actifs par défaut : position (`physics.resim.position_m`), rotation
  (`physics.resim.rotation_rad`), vitesse linéaire (`physics.resim.velocity_mps`), vitesse angulaire
  (`physics.resim.angular_velocity_rads`), écart de sommeil (`physics.resim.sleep_mismatch`). Unreal
  laisse les vitesses éteintes (PHY-F20) : une divergence de vitesse ne se voit qu'au pas où la
  position diverge, et le rejeu devient plus long. Ici, elle se voit tout de suite.
- **Par corps** : le composant `ResimThresholds` (facultatif) surcharge les seuils d'un corps.
- **Profondeur de l'historique** : celle de la fenêtre de rejeu de P1 (`ecs.rollback.*`,
  `frame.resim.*`), qui découle de la latence prise en charge : la physique n'a pas de réglage de
  profondeur à elle.
- **« Correction répartie sur les pas prédits »** (EX-30) : notre rejeu exact la rend inutile pour la
  simulation. La répartition **visuelle** de l'écart affiché est le lissage générique de P9, pour tout
  composant répliqué. L'option n'est donc pas écrite ici.
- **Niveaux de détail de la prédiction** (spec flux J point 4) : la portée `marked` de P1 et le choix
  des îlots les rendent inutiles pour le coût ; les corps loin du joueur qui ne sont pas prédits
  suivent l'état reçu (P9). C'est une décision de P9, pas un réglage ici.

#### 3.12.6 L'empreinte d'état

- **Aucune commande ni fonction d'empreinte à nous.** L'empreinte de l'état est celle du monde,
  `world.get_fingerprint` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `crates/t3dd_ecs/src/fingerprint/mod.rs`, forme `by_component`) :
  elle couvre déjà les composants prédits des corps (`Placement`, `BodyMotion`, `BodyAwake`).
- **Ce que la physique y ajoute** : l'empreinte **interne** du moteur, que seul le moteur connaît
  (démarrage à chaud, cache de contacts). `physics.solver_state` la calcule chaque pas par région
  (`World::digest` du pont, sur les corps actifs, demande D-5 ; Jolt : son banc sait calculer une empreinte de
  l'état final, spec flux F point 11) et la range dans le composant prédit `RegionDigest` (un
  `ContentHash` de `t3dd_collections`) d'une entité par région. `world.get_fingerprint` la couvre
  donc, comme tout composant.
- Les empreintes tous les M pas du rejeu de P1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 10) la voient : un désaccord
  entre deux machines se voit au premier pas qui diverge, y compris dans l'état caché du moteur.
- La CI compare l'empreinte du monde de 10⁴ pas d'une scène de banc sur x86-64 et sur arm64
  (`prep-physique-determinisme`, puis `fingerprint_same_on_x86_and_arm`).

#### 3.12.7 L'état du moteur dans la photo du monde : mémoire et coût

| Élément de `SolverState` | Taille | Combien | Remarque |
|--------------------------|-------:|---------|----------|
| état du moteur d'un corps actif | ≈ 64 o (pose, vitesses, données de mouvement ; taille exacte mesurée sur Jolt) | par corps actif et par pas | les corps endormis et fixes ne sont jamais rangés |
| contacts d'un îlot actif (démarrage à chaud) | ≈ 32 o par point de contact (mesuré) | par contact actif et par pas | — |
| appartenance aux îlots | 8 o par corps actif et par pas | — | sert la fermeture (§3.12.4 point 3) |

Exemple de la règle : 1 000 corps actifs, 3 000 contacts : 1 000 × 72 + 3 000 × 32 ≈ 170 Kio par pas ;
sur une fenêtre de 30 pas (250 ms à 120 Hz), ≈ 5 Mo dans les segments de la photo du monde. La capacité
de la ressource, `physics.solver_state.max_bytes`, est réservée au démarrage ; elle compte dans la borne
de la photo (`ecs.rollback.max_bytes`). Un pas qui la dépasse range les îlots dans l'ordre canonique
jusqu'à la capacité, marque les autres « non rejouables », le compte et le dit ; une correction qui les
touche s'applique au pas courant (§3.12.4, budget). Ces tailles sont des ordres de grandeur ; le banc
les remplace par des mesures.

#### 3.12.8 Tests

| Test | Ce qu'il prouve |
|------|-----------------|
| `physics_resim_identity` | restaurer puis rejouer sans changement redonne la même empreinte |
| `island_resim_touches_only_its_bodies` | un rejeu d'un îlot ne change aucun corps hors de R (empreinte des autres inchangée) |
| `followed_bodies_take_recorded_poses` | un corps suivi a, à chaque pas rejoué, sa pose enregistrée |
| `replayed_followed_contact_counted_and_watched` | un contact entre un corps rejoué et un corps suivi est compté ; la rafale finit ; la correction suivante surveille le corps |
| `resim_trigger_sees_velocity` | un écart de vitesse seul déclenche la correction |
| `resim_over_budget_snaps_and_says` | une correction trop chère s'applique au pas courant et le compte |
| `same_set_any_creation_order_same_result` | l'ordre d'appel des créations d'un pas ne change rien |
| `fingerprint_same_on_x86_and_arm` | même `world.get_fingerprint` (avec `RegionDigest`) sur deux architectures, `math.deterministic` vrai |
| `solver_state_empty_at_rest` | aucun octet rangé dans `SolverState` quand aucun îlot n'est actif |
| `solver_state_full_marks_and_says` | une ressource pleine marque les îlots non rangés et le dit |
| `bridge_follows_math_deterministic` | le pont construit la bibliothèque avec l'option entre plateformes (D-6) si et seulement si `math.deterministic` est vrai |
| `island_has_one_body_mode` | tous les corps d'un îlot ont le même mode réseau effectif (DEC-355) |
| `solo_game_has_no_solver_state` | sans option `rollback`, ni `physics.solver_state` dans le graphe ni ressource `SolverState` |

#### 3.12.9 Ce que le réseau (P9) écrit, et ce que la physique lui donne

| P9 écrit | La physique donne |
|----------|-------------------|
| la réception des états datés, leur quantification, leur redondance | `choose_replayed_islands(states, step) -> ReplaySet` (§4) |
| le déclenchement de la rafale (crochet de piste de P1) | le marquage `Predicted` de R et la restauration filtrée |
| la synchronisation des numéros de pas, sans dilatation visible au-delà d'une borne (EX-31) | rien : la physique suit le pas de la piste |
| le lissage visuel d'une correction | l'écart, par corps, en sortie de rafale |
| la pertinence (qui reçoit quoi) | rien |
| la compensation de latence d'un serveur | `QueryGate::run_at_step(k)` (§3.8.12) |
| le **mode réseau de chaque corps** (DEC-355, Q-23) : `none`, `interpolate`, `soft_correct`, `island_replay`, un seul par îlot, le plus fort ; la promotion d'un corps qui entre dans un îlot plus fort | la liste des îlots du pas (D-5), lue par la vue « au pas k » ; `choose_replayed_islands` ne prend que les îlots en `island_replay` ; un corps `interpolate` est cinématique (mot `MOVE_KINEMATIC`) ; un corps `soft_correct` reçoit une téléportation datée de correction (§3.4.4) |

#### 3.12.10 Un serveur, un client, un jeu solo

| Hôte | `math.deterministic` | `SolverState` dans la photo du monde | Rejeu |
|------|----------------------|--------------------------------------|-------|
| jeu solo sans module réseau | selon le projet | aucun | aucun |
| serveur (P9) | vrai (un module qui prédit est pris) | aucun : l'autorité ne rejoue pas | aucun |
| client prédictif | vrai | oui | par îlot |
| pistes appariées (P1) | vrai | oui pour le miroir | par îlot, en test |

#### 3.12.11 Une correction, pas à pas (exemple de la règle, pas une mesure)

Un client à 120 pas par seconde est au pas 1 000. Il reçoit l'état du serveur daté du pas 994 pour
une caisse que le joueur a poussée.

1. La comparaison lit l'état enregistré de la caisse au pas 994 : 3 cm d'écart, au-dessus de
   `physics.resim.position_m`. D = { caisse }.
2. `SolverState`, lu par la vue « au pas k », dit que la caisse était, de 994 à 1 000, dans un îlot de 12 corps (la caisse, une pile
   de 10 planches, le personnage du joueur par son corps intérieur). R = ces 12 corps.
3. Trois corps fixes et deux caisses voisines, endormies, touchent la boîte de l'îlot : les deux
   caisses sont suivies (pose enregistrée à chaque pas) ; les fixes n'ont rien à suivre.
4. La rafale rejoue 6 pas pour 12 corps. Estimation : 6 × 12 corps × le coût d'un corps actif au pas.
   Si elle tient dans `physics.resim.budget_permille`, elle part ; sinon, la caisse prend l'état du
   serveur au pas 1 000, et P9 lisse l'affichage.
5. À la fin, la caisse et les planches ont leur nouvel état ; les deux caisses suivies n'ont pas bougé ;
   les 10⁴ autres corps actifs du monde n'ont rien payé.

Le même cas, en rejeu du monde entier, aurait coûté 6 pas de tout le monde actif. C'est l'écart que
DEC-330 demande de prendre dès P5.

#### 3.12.12 Ce que la bibliothèque doit offrir pour le rejeu (demande D-5)

| Opération | Ce qu'elle fait | La bibliothèque aujourd'hui | Demande |
|-----------|-----------------|-----------------------------|---------|
| sauver un ensemble de corps | état de simulation des corps et de leurs contacts | corps listés et état global, **sans contacts** (`jolt_carry_save`) | filtre par corps **et** par contact (`StateRecorderFilter` de Jolt, sauvegarde par parties depuis 5.2.0), liaisons, `PairIndex`, personnages, poupées, corps gelés |
| restaurer cet ensemble | remet cet état sans toucher les autres corps | `jolt_carry_load`, au pas suivant, après les commandes | restauration immédiate, filtrée, hors du pas |
| suivre des corps | rendre des corps cinématiques le temps d'une rafale, à une pose donnée | `MOVE_KINEMATIC` sur un corps cinématique ; pas de passage temporaire d'un dynamique | passage temporaire en cinématique, et retour exact |
| empreinte | empreinte de l'état interne | aucune | empreinte de l'état filtré (celle du banc de Jolt, spec flux F point 11) |
| îlots | îlots actifs et leurs corps | aucune | liste des îlots du dernier pas (`IslandBuilder` de Jolt) |

Le coût de ces opérations se mesure par `prep-physique-retour`. Le choix des îlots, les corps suivis et
la fermeture restent en Rust (§3.12.4) : c'est la couche ECS.

#### 3.12.13 Pourquoi pas la sauvegarde complète du solveur à chaque pas

- Elle coûte le monde entier à chaque pas : Jolt sauve tous les corps de sa phase large, fixes compris,
  sans filtre (spec flux J point 7). EX-32 demande un coût selon les corps utiles.
- Elle rejoue le monde entier : DEC-330 demande le rejeu par îlot.
- Elle double la photo de l'ECS pour la pose et les vitesses, qui y sont déjà : doublon.
La sauvegarde par îlot actif ne range que ce que l'ECS n'a pas : l'état interne du moteur, dans la photo
du monde.

#### 3.12.14 Risques du rejeu par îlot, et comment on les lève

| Risque | Effet | Moyen de le lever |
|--------|-------|-------------------|
| contacts fréquents entre corps rejoués et suivis (îlots qui se rencontrent pendant la rafale) | corrections en chaîne | compteur publié ; banc avec des tas qui se touchent ; **règle d'élargissement** : un corps suivi qui a eu un contact avec un corps rejoué entre dans la liste de surveillance ; à la correction suivante, la fermeture (§3.12.4 point 3) ajoute à R tout îlot qui contient un corps de cette liste, puis le retire de la liste. R grandit donc d'un îlot par contact constaté, jamais au hasard ; le budget de rafale borne le tout |
| un îlot qui se scinde ou fusionne entre N et le pas courant | R trop petit | la fermeture prend l'union sur **tous** les pas de la fenêtre (§3.12.4 point 3) |
| restauration par parties trop chère sur Jolt | rafales plus chères | mesuré par `prep-physique-retour` ; le budget de rafale s'applique (§3.12.4) |
| corps suivi qui devrait réagir | écart jusqu'à la correction suivante | accepté et compté ; c'est la borne de coût |
| fenêtre de P1 trop courte pour la latence | état du pas N absent | P1 le dit (« hors fenêtre ») ; la correction s'applique au pas courant |

#### 3.12.15 Enregistrer et relire une partie (T-PHY-16)

Unreal a un débogueur visuel qui enregistre la simulation par canaux et la relit hors du jeu (spec §13).
Nous n'écrivons pas un second enregistreur : le rejeu de P1 en est un, et la physique y ajoute ce qui
lui manque.

| Besoin | Qui le donne |
|--------|--------------|
| entrées de la partie (actions datées, réglages `simulation`, quotas) | le relevé de P1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.11) |
| état à un pas donné | la photo de P1 ; le rejeu depuis un point d'ancrage |
| retour en arrière dans l'éditeur | le rembobinage de P1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) |
| preuve que la relecture est fidèle | l'empreinte d'état physique tous les M pas (§3.12.6) |
| vue de ce qui s'est passé : formes, contacts, îlots, régions, capteurs, balayages | le dessin de débogage, par les catégories `debug.draw.physics_*`, à n'importe quel pas relu |
| état figé pour un rapport de défaut | `physics.state.export` (fichier hors de la frame) |

Le dessin de débogage est un système **cosmétique** : il ne change rien, il ne tourne que si un canal
est allumé, et il n'existe pas dans un jeu de production (module `debug` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, marque `test`).

#### 3.12.16 Ce que les plateformes et l'export changent

- **Toutes les plateformes ciblées** reçoivent le même code ; l'empreinte se compare en CI sur
  x86-64 et arm64 ; les consoles et les mobiles sont « conçus sans être mesurés » jusqu'à un kit
  (DEC-142, DEC-148).
- **WebAssembly** : Jolt annonce depuis 5.1 un résultat identique à Windows et Linux (étude `004-…`
  §2.6). Au chemin 1 de l'export, la page n'a pas l'option `rollback` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, « Export web ») :
  le déterminisme sert le rejeu de test, pas la prédiction.

#### 3.12.17 Réglages propres à ce chapitre

| Réglage | Défaut | Où il est décrit |
|---------|--------|------------------|
| `math.deterministic` (de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, pas de la physique) | voir `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | §3.12.1 |
| `physics.resim.*` (seuils, budget) | voir §9 de la tête | §3.12.5 |
| `physics.solver_state.max_bytes` | règle : l'état du moteur pour la capacité de corps actifs, mesuré par `prep-physique-retour` ; compte dans `ecs.rollback.max_bytes` | §3.12.7 |
