# physique — 12. Plan de tests et de mesures ; 13. Écarts, risques, questions ; 14. Découpage en lots ; 15. Précisions
Index : [physique](009-physique-sommaire-et-validation.md)

## 12. Plan de tests et de mesures

### 12.1 Critères du chantier

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-2` zéro allocation | allocateur de test qui compte, pas d'une scène de 10⁴ corps actifs, requêtes, événements, personnages, après échauffement | `physics_step_allocates_nothing`, `query_batch_allocates_nothing`, `events_allocate_nothing` | 0 |
| `C-4` montée de 1 au nombre de cœurs rapides | accélération ÷ N, pour le pas de la physique seul et pour le pas entier | `bench/physique-scaling` | ≥ 80 % d'efficacité visée ; la limite d'un seul îlot dite si elle n'est pas tenue (EX-35) |
| `C-5` scène immobile | CPU de la piste avec 10⁶ corps endormis, aucune entrée | `bench/physique-repos` (scénario physique de C-5) ; `sleeping_world_costs_nothing` | aucun système de la physique planifié ; seuil de C-5 de P1 |
| `C-6`, `C-7` | régularité et latence, avec la physique | P2 (`bench/latence`) | seuils de P2 |
| `C-8` couverture de commande | test de parité des trois surfaces | parité de P1 | 100 % |
| `C-9` couverture des réglages | test des réglages déclarés | test de P1 | 100 % |
| `C-10` avance sur Unreal | images par seconde, moyenne et 1 % le plus lent, même scène dense en objets dynamiques | `bench/cmp-objets-dynamiques` (CMP-1) | plancher : plus qu'Unreal ; cible : le double ; lu face au C-11 de P3 |
| `CMP-1` objets dynamiques | idem, avec une vraie physique | `bench/cmp-objets-dynamiques` | idem |

### 12.2 Bancs préparatoires (avant le lot du pont, DEC-175)

Un banc préparatoire mesure des bibliothèques tierces, écrit par l'agent de mesures
(`03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la porte »). Les noms sont ceux de la
table T-PHY (`03-techniques-de-pointe/03-physique.md`).

| Banc préparatoire | Mesure | Décide |
|----------------------------------------|--------|--------|
| `prep-physique-moteurs` | empilements longs, 10³ à 10⁵ corps actifs, 16 piles de 10 poupées à moteurs, rafale de requêtes, pour Jolt, Rapier, Box3D ; PhysX en repère | le solveur ; la perte de parité web chiffrée |
| `prep-physique-solveur` | stabilité et coût : un ou plusieurs sous-pas, piles, chaînes, rapports de masse, 60 et 120 Hz ; pas par îlot possible ou non | défauts de sous-pas, d'itérations ; voie des sous-pas par îlot |
| `prep-physique-statique` | 10⁵, 10⁶, 2·10⁶ fixes, un arbre contre un arbre par cellule (dans le solveur) | repli de l'index |
| `prep-physique-cellules` | précision `f32` par région contre double précision du solveur, à 10, 100, 1 000 km | `physics.region.max_ulp_m` |
| `prep-physique-scaling` | 1 à N cœurs, par notre ordonnanceur, un monde contre plusieurs régions | plafond, régions |
| `prep-physique-determinisme` | empreinte par pas sur x86-64 et arm64, avec et sans l'option | coût de `cross_platform` |
| `prep-physique-retour` | sauvegarde et restauration filtrées, 100 à 10 000 corps actifs | voie du rejeu par îlot |
| `prep-physique-continu` | balles contre murs de 1 à 10 cm, 60 et 120 Hz | `physics.ccd.*` |

Règle de lecture : un écart ne se lit qu'au-delà du bruit (DEC-103) ; tout gain compte (DEC-130).

### 12.3 Bancs de nos lots (après validation)

| Banc | Lot | Mesure | Seuil ou règle |
|------|-----|--------|----------------|
| `prep-physique-requetes` (puis `bench/physique-requetes`) | `physique-index-et-requetes` | rayons et balayages par ms, 1 à N cœurs, 0 %, 1 %, 100 % actifs, trois colonnes | index à nous par défaut sauf s'il est battu partout (DEC-334) |
| `prep-physique-evenements` | `physique-evenements-et-capteurs` | 10⁴ débuts par pas, empreinte à 1 à 64 fils et deux architectures, différence à 10⁵ paires | identique ; 0 allocation |
| `prep-physique-materiaux` | `physique-filtrage-et-materiaux` | coût par contact des trois règles ; symétrie sur 10⁶ paires ; zones lues en lot | symétrie exacte |
| `prep-physique-sommeil` | `physique-corps-et-pas` | coût étage par étage d'un monde endormi de 10⁶ corps | zéro à chaque étage |
| `prep-physique-personnages` | `physique-personnages` | capsules par ms : le nôtre, Jolt, Rapier | le nôtre gardé s'il n'est pas battu |
| `prep-physique-vehicules` | `physique-vehicules` | stabilité à haute vitesse, temps par véhicule, sous-pas | à publier |
| `prep-physique-destruction` | `physique-destruction` | morceaux par ms ; mur de 1 000 morceaux | budget tenu |
| `prep-physique-effets-gpu` | P6 (contrat ici) | effets GPU contre processeur, avec et sans relecture | repli visible |
| `bench/physique-memoire` | `physique-exemple-et-bancs` | octets par corps, 10⁵ corps, actifs et endormis ; face à Unreal | moins qu'Unreal |
| `bench/physique-scaling` | idem | C-4 | ci-dessus |
| `bench/cmp-objets-dynamiques` | idem | C-10, CMP-1 | ci-dessus |
| `bench/physique-repos` | idem | C-5 | ci-dessus |

Chaque banc se lance par une commande et rend du JSON (règle n°3) ; sa fiche liste les réglages qui
diffèrent des défauts et sa machine (DEC-148).

### 12.4 Tests

Les tests sont nommés dans chaque partie : §3.7.13 (le pas), §3.8.18 (requêtes), §3.9.8 (événements),
§3.10.5 (filtrage et capteurs), §3.11.6 (matériaux), §3.12.8 (déterminisme et rejeu), §3.13.7
(personnages), §3.18.1 (poupées, véhicules, destruction, terrain, eau). S'y ajoutent :

| Test | Ce qu'il prouve |
|------|-----------------|
| `physics_creates_no_thread` | exigé par le brief ; fils du processus comptés avant et après |
| `physics_off_costs_nothing` | module éteint : aucun nœud, aucune allocation (DEC-101) |
| `commands_all_dated_writes` | toute commande qui écrit un corps simulé exige un pas visé |
| `settings_all_declared` | chaque réglage de §9 a défaut, bornes, unité, description (C-9) |
| `test_solver_matches_contract` | le solveur d'essai passe les tests de contrat de `SolverBackend` |
| `backend_matches_contract` | le solveur retenu passe les mêmes tests de contrat |
| `cook_same_bytes_x86_arm` | octets cuits identiques sur les deux architectures (CI) |
| `cook_parallel_same_bytes` | même résultat de cuisson à 1 et N tâches |
| `uncooked_shape_refused_in_game` | refus et journal dans un jeu livré |
| `static_body_has_no_sleep_state` | un fixe n'a pas d'état de sommeil lisible |
| `body_key_stale_refused` | une clé périmée est refusée |

### 12.5 Exemple livré

`examples/p5-physique` : un empilement, des requêtes, un capteur traversé par un corps rapide, un
personnage, tous pilotés par commandes depuis le terminal ; il se lance sans fenêtre (PIL-5) et rend
l'empreinte d'état à la fin (exigence du brief).

### 12.6 Traçabilité : chaque exigence, son lot, sa preuve

| Exigence | Lot | Test ou banc |
|----------|-----|--------------|
| `EX-1` écrire sans attendre, daté | `physique-corps-et-pas` | `commands_all_dated_writes`, `intake_order_is_canonical` |
| `EX-2` résultat jamais plus vieux qu'une écriture | `physique-corps-et-pas` | `dated_write_survives_step` |
| `EX-3` pas fixe et interpolation | P1, `physique-module` | `replay_is_exact_across_rates` (P1) |
| `EX-4` repos gratuit | `physique-corps-et-pas` | `sleeping_world_costs_nothing` |
| `EX-5` tâches du moteur, aucune attente du jeu | `physique-pont-solveur` | `physics_creates_no_thread`, `solver_never_waits_game_code` |
| `EX-6` requêtes de tout fil, état entier | `physique-index-et-requetes` | `cell_publish_is_atomic`, `query_reads_take_no_lock` |
| `EX-7` requêtes groupées | `physique-index-et-requetes` | `query_batch_same_step` |
| `EX-8` filtrage riche | `physique-filtrage-et-materiaux`, `physique-index-et-requetes` | `filter_three_responses`, `ignore_list_respected`, `post_filter_is_pure` |
| `EX-9` sortes et sommeil distincts, ordre du jeu | `physique-corps-et-pas` | `static_body_has_no_sleep_state`, `game_order_wins_same_step` |
| `EX-10` cinématique et téléportation | `physique-corps-et-pas` | `kinematic_target_pushes`, `teleport_zeroes_velocity` |
| `EX-11` contenu des événements | `physique-evenements-et-capteurs` | `contact_began_fields_complete` |
| `EX-12` objet détruit dit | `physique-evenements-et-capteurs` | `destroy_emits_end_same_step` |
| `EX-13` déclencheurs dans la simulation | `physique-evenements-et-capteurs` | `fast_body_never_crosses_sensor_silently` |
| `EX-14` rappels purs | `physique-corps-et-pas` | `solver_never_waits_game_code` ; revue |
| `EX-15` déterminisme réglable, coût dit | `physique-pont-solveur` | `prep-physique-determinisme` ; `cross_platform_requires_math_deterministic` |
| `EX-16` rejeu borné par îlot | `physique-rejeu-par-ilot` | `island_resim_touches_only_its_bodies` |
| `EX-17` pause, pas, couper | P1, `physique-module` | `physics_disable_keeps_state` |
| `EX-18` créations en masse sans bloquer | `physique-corps-et-pas` | `cell_entry_one_lot` |
| `EX-19` positions `f64` | `physique-corps-et-pas` | `region_precision_at_10_000_km` |
| `EX-20` tout par commande | tous | parité (C-8) |
| `EX-21` filtrage sur couches | `physique-pont-solveur`, `physique-filtrage-et-materiaux` | `filter_three_responses` sur le solveur retenu |
| `EX-22` capacités dites | `physique-corps-et-pas` | `capacity_overflow_is_reported` |
| `EX-23` détection continue par corps | `physique-corps-et-pas` | `ccd_auto_upgrade_is_replayed` ; `prep-physique-continu` |
| `EX-24` capteurs, coût, balayage | `physique-evenements-et-capteurs` | `sensor_never_sleeps`, `sweep_no_double_entry` |
| `EX-25` poupée par données | `physique-poupees`, `physique-cuisson` | `ragdoll_created_in_one_lot` |
| `EX-26` rupture, plasticité, mélange | `physique-corps-et-pas`, `physique-poupees` | `joint_breaks_once`, `plastic_target_moves` |
| `EX-27` personnage à pas fixe | `physique-personnages` | `character_same_at_any_rate` |
| `EX-28` modes, couches, effets | `physique-personnages` | `character_state_only_by_channels` |
| `EX-29` données cuites | `physique-cuisson` | `cook_same_bytes_x86_arm` |
| `EX-30` déclenchement des corrections | `physique-rejeu-par-ilot` | `resim_trigger_sees_velocity` |
| `EX-31` synchronisation des pas | P9 | — |
| `EX-32` instantané par corps utiles | `physique-rejeu-par-ilot` | `history_empty_at_rest`, `prep-physique-retour` |
| `EX-33` sommeil en unités physiques | `physique-corps-et-pas` | `sleep_time_same_at_any_rate`, `free_body_never_sleeps_at_apex` |
| `EX-34` ordre indépendant de la création | `physique-corps-et-pas` | `same_set_any_creation_order_same_result` |
| `EX-35` montée sur un seul îlot | `physique-pont-solveur` | `bench/physique-scaling` |
| `EX-36` jamais attendre le fil du jeu | `physique-pont-solveur` | `solver_never_waits_game_code` |
| `EX-37` non cuit refusé | `physique-cuisson`, `physique-corps-et-pas` | `uncooked_shape_refused_in_game` |

### 12.7 Tests nommés par la traçabilité et décrits ici

| Test | Ce qu'il prouve |
|------|-----------------|
| `dated_write_survives_step` | une écriture datée du pas k + 2 n'est écrasée ni au pas k ni au pas k + 1 |
| `game_order_wins_same_step` | un réveil daté et un endormissement du solveur au même pas : le corps est éveillé |
| `kinematic_target_pushes` | un cinématique mené par cible pousse un dynamique avec la vitesse déduite |
| `teleport_zeroes_velocity` | une téléportation sans vitesse donnée met les vitesses à zéro et publie le drapeau de P1 |
| `contact_began_fields_complete` | chaque champ d'EX-11 est rempli et cohérent (normale unitaire, masses positives) |
| `physics_disable_keeps_state` | couper puis rendre la physique laisse poses et vitesses intactes |
| `cell_entry_one_lot` | 10⁴ corps fixes d'une cellule entrent en un seul lot, au pas daté |
| `character_state_only_by_channels` | aucune écriture directe de `CharacterState` hors des modes, couches, effets et modificateurs |

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | Coût | Ce qui le lève |
|-------|------|----------------|
| Le banc `prep-physique-moteurs` n'a pas tourné : le solveur n'est pas encore choisi | les détails du pont, des sous-pas par îlot, de la restauration par parties attendent | le lot `physique-banc-moteurs`, avant `physique-pont-solveur` ; le reste se code sur le solveur d'essai |
| Le dépôt partagé de DEC-296 épingle Jolt 5.6.1 en développement (spec flux F) ; la dernière version est 5.7.0 (2026-11-14) | le banc doit dire quelle version il mesure | le mainteneur met à jour le dépôt partagé (T3D-12) ; le banc mesure les deux si elles diffèrent |
| La projection des liaisons de poupée n'est pas écrite | une promesse de la spec retirée | question 1 ci-dessous (DEC-264) |
| Les sous-pas par îlot dépendent de ce que le solveur offre | repli : pas supplémentaire où les autres corps sont gelés, plus cher | mesuré par `prep-physique-solveur` |
| Le rejeu par îlot demande la vue « au pas k » de l'ECS, prévue pour P9 | le lot `physique-rejeu-par-ilot` attend | demande au design de l'ECS (partie 010, §2.7) ; question 3 |
| Les seuils de correction (`physics.resim.*`) sont des valeurs d'attente | une correction trop ou pas assez fréquente | `prep-physique-retour`, puis mesure en P9 |
| Box3D ne vise que les bureaux 64 bits (annonce du 2026-06-30) | s'il gagne, consoles et mobiles sont à porter | question 4 |
| Rapier ne se parallélise que par `rayon`, qui crée ses fils | s'il gagne, monofil chez nous ou pont à écrire | mesuré par `prep-physique-scaling` |
| La chaîne de licences des candidats n'est pas résolue paquet par paquet | une licence refusée découverte tard | `cargo deny` au lot du banc, options retenues (DEC-061) |
| Aucune recherche de brevet n'a visé l'index, les événements, les matériaux, la cassure | risque non mesuré | question 2 (conseil de DEC-176) |

### 13.2 Risques

| Risque | Effet | Moyen de le lever |
|--------|-------|-------------------|
| l'index à nous est plus lent que l'arbre du solveur | requêtes plus chères | repli prévu (§3.8.8), mesuré |
| la fusion triée des paires coûte trop à 10⁵ paires changeantes | pas plus long | banc ; structure par blocs triés si le seuil est dépassé (précision du texte) |
| les régions multiples séparent des corps qui devraient se toucher | contacts manqués à la frontière | fusion avant contact (`merge_margin_m`) ; test `region_merge_is_dated` ; banc |
| la restauration par parties n'existe pas chez le solveur retenu | rejeu par îlot plus cher | région entière sauvée, seuls les corps de R remis (§3.12.12) |
| la crate-frontière lie du C++ que le moteur web partage (DEC-296) | une mise à jour côté web casse le natif | version épinglée ; tests de contrat du pont en CI |
| le crochet de sous-pas des véhicules ralentit le solveur | pas plus long | inscrit seulement si `vehicle` est actif ; mesuré par `prep-physique-vehicules` |
| la dégradation douce change trop le jeu loin du joueur | comportement visible | ordre réglable ; bancs de régularité |

### 13.3 Questions pour le mainteneur

1. **Q — La projection des liaisons de poupée (une correction après la résolution) doit-elle être écrite ?** ; **A (recommandé)** : non, la retirer et tenir les chaînes par des sous-pas par îlot et des priorités de liaison ; **B** : l'écrire au-dessus du solveur, comme Unreal l'offre.
2. **Q — Le conseil de brevets de DEC-176 lit-il aussi l'index des requêtes, les événements, les matériaux, la cassure et les brevets Roblox non lus, avant les lots concernés ?** ; **A (recommandé)** : oui, avant `physique-index-et-requetes`, `physique-evenements-et-capteurs`, `physique-filtrage-et-materiaux` et `physique-destruction` ; **B** : non, on code sur les recherches négatives.
3. **Q — Avancer en P5 la vue « au pas k » de l'ECS, prévue pour P9, pour le rejeu par îlot ?** ; **A (recommandé)** : oui, un lot de l'ECS avant `physique-rejeu-par-ilot` ; **B** : la physique garde son propre historique des poses (un doublon de la photo).
4. **Q — Si Box3D gagne le banc sur bureau, alors qu'il ne vise ni consoles ni mobiles ?** ; **A (recommandé)** : ne le retenir que s'il gagne aussi après le coût de portage chiffré, sinon Jolt (DEC-148) ; **B** : le retenir et porter ensuite.
5. **Q — Les véhicules peuvent-ils avoir un crochet de sous-pas dans le solveur (code du moteur, pur, jamais du jeu) ?** ; **A (recommandé)** : oui, pour une suspension stable à haute vitesse ; **B** : non, forces constantes sur tout le pas, avec plus de sous-pas pour l'îlot du véhicule.
6. **Q — Une contagion pendant un rejeu par îlot (un corps rejoué touche un corps suivi) ?** ; **A (recommandé)** : la compter et surveiller ce corps à la correction suivante, coût borné ; **B** : recommencer la rafale avec les îlots voisins.

### 13.5 Les réponses du mainteneur, appliquées à la lettre

| Décision | Réponse | Où elle s'applique |
|----------|---------|--------------------|
| DEC-176 | 120 Hz, un sous-pas, sous-pas par îlot, budget qui dégrade doucement | §3.7.4, §3.7.10 |
| DEC-176 | déterminisme « même binaire » par défaut | §3.12.1 |
| DEC-176 | contrôleur de personnage à nous | §3.13 |
| DEC-176 | véhicules en module éteint | §3.15 |
| DEC-296 (1) | lien qui casse, déformation qui reste, mélange par corps | §3.7.12, §3.14 |
| DEC-296 (2) | trois réponses par canal, profils nommés | §3.10 |
| DEC-296 (3) | deux mouvements de personnage | §3.13 |
| DEC-296 (4) | prédiction active dans les modules réseau | §3.12.10 |
| DEC-298 (1) | déterminisme de Jolt dans les modules qui prédisent ou rejouent, cuisson identique | §3.12.1, §3.19.2 |
| DEC-330 | 32 bits dans la cellule, 64 bits pour la placer ; DEC-176 prime sur DEC-298 (2) | §3.5 |
| DEC-330 | un pas de retard, prédiction pour le joueur | §3.13.6 |
| DEC-330 | deux copies légères, échangées par lots, lues sans verrou | §3.4 |
| DEC-330 | requêtes des personnages en lots parallèles, budget par image | §3.8.5, §3.13.4 |
| DEC-330 | test de balayage pour les objets rapides | §3.10.4 |
| DEC-330 | rejeu par îlot dès P5 | §3.12.4 |
| DEC-330 | déplacement direct seulement par commande datée | §3.4.4 |
| DEC-334 | index à nous à deux niveaux, arbre du solveur en repli | §3.8 |
| DEC-334 | tableaux triés par paire, sans rappel, ensemble dans la photo, contact continu éteint | §3.9 |
| DEC-334 | table de matériaux prouvée | §3.11 |
| DEC-334 | grille de perception des foules en P6 | §3.8.9 |
| DEC-332 | jamais une technique brevetée ; une autre voie | §8 « Brevets » de la tête |

### 13.4 Ce qui n'a pas pu être vérifié

- Aucun chiffre de ce design n'est mesuré chez nous ; les tailles de §6 et §3.12.7 sont des calculs.
- La restauration par parties et le pas par îlot n'ont été lus que pour Jolt (notes de version) ; non lus
  pour Rapier et Box3D.
- La méthode de déterminisme de Box3D n'est décrite que par une source tierce (étude `008-…`).
- La valeur par défaut du seuil de choc de Box3D n'est pas lue (seul le seuil existe).
- Les licences de la chaîne de `oxijolt-sys`, `rapier3d`, `parry3d` ne sont lues qu'à leur tête.
- Les revendications de US 11,256,835, US 12,073,511, US 11,769,297 ne sont pas lues.

## 14. Découpage en lots

Chaque lot vit dans son arbre git, sur sa branche (DEC-062). Deux lots ne possèdent jamais le même
fichier. Les squelettes vides créés par `physique-squelettes` passent ensuite au lot de leur crate, un
seul à la fois, comme en P1. Noms en français, préfixés `physique-`.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `physique-banc-moteurs` (agent de mesures, préparatoire) | §12.2 : Jolt, Rapier, Box3D, PhysX en repère, huit bancs | `bench/prep-physique-moteurs/**`, `bench/prep-physique-solveur/**`, `bench/prep-physique-statique/**`, `bench/prep-physique-cellules/**`, `bench/prep-physique-scaling/**`, `bench/prep-physique-determinisme/**`, `bench/prep-physique-retour/**`, `bench/prep-physique-continu/**` | — | résultats JSON et fiche ; le choix du solveur consigné par l'agent qui conduit |
| `physique-squelettes` | inscrire les 12 crates neuves et changer la ligne de `t3dd_physics` ; créer les squelettes vides ; regénérer la carte des crates | `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` (généré), `crates/t3dd_physics_*/Cargo.toml` et `src/lib.rs` vides, `crates/t3dd_physics/Cargo.toml` | validation du design | `dev.crate_map.generate` ; `tools/check.sh` passe |
| `physique-interface-solveur` | `SolverBackend`, types, solveur d'essai, tests de contrat | `crates/t3dd_physics_solver/**` | `physique-squelettes` | `test_solver_matches_contract` ; C-2 du solveur d'essai |
| `physique-pont-solveur` | le solveur retenu derrière l'interface ; adaptateur de tâches ; arène ; si C ou C++ : la crate-frontière et son dossier d'`unsafe` | `crates/t3dd_physics_backend/**` | `physique-banc-moteurs`, `physique-interface-solveur` | `backend_matches_contract` ; `physics_creates_no_thread` ; `physics_hash_same_on_x86_and_arm` |
| `physique-filtrage-et-materiaux` | canaux, profils, réponses, table de matériaux, combinaison, zones, commandes `physics.channel.*`, `physics.profile.*`, `physics.filter.check`, `physics.material*` | `crates/t3dd_physics_rules/**` | `physique-interface-solveur` | §3.10.5 et §3.11.6 |
| `physique-index-et-requetes` | index à deux niveaux, instantanés, porte, commandes `physics.query.*` | `crates/t3dd_physics_query/**` | `physique-interface-solveur`, `physique-filtrage-et-materiaux` | §3.8.18 ; `prep-physique-requetes` |
| `physique-evenements-et-capteurs` | événements, ensemble des paires, test de balayage, `physics.contact.list` | `crates/t3dd_physics_events/**` | `physique-index-et-requetes` | §3.9.8 ; `prep-physique-evenements` |
| `physique-corps-et-pas` | composants, régions, entrée et sortie, sommeil, capacités, liaisons, rupture, plasticité, champ de hauteur, flottaison, collisionneurs d'effets, systèmes du pas, commandes `physics.body.*`, `physics.force.add`, `physics.impulse.add`, `physics.shape.*`, `physics.constraint.*`, `physics.region.*`, `physics.island.list`, `physics.heightfield.set` | `crates/t3dd_physics_bodies/**` | `physique-index-et-requetes`, `physique-evenements-et-capteurs` | §3.7.13 ; `sleeping_world_costs_nothing` (sur le solveur d'essai) |
| `physique-rejeu-par-ilot` | historique, choix des îlots, corps suivis, empreinte, `physics.hash.get`, `physics.resim.*`, `physics.state.export` | `crates/t3dd_physics_replay/**` | `physique-corps-et-pas` ; vue « au pas k » de l'ECS (question 3) | §3.12.8 |
| `physique-personnages` | personnages rapide et simulé, présentation tardive, `physics.character.*` | `crates/t3dd_physics_character/**` | `physique-corps-et-pas` | §3.13.7 |
| `physique-poupees` | asset, pilotage, mélange, niveaux de détail, `physics.ragdoll.*` | `crates/t3dd_physics_ragdoll/**` | `physique-corps-et-pas` | §3.18.1 (poupées) |
| `physique-module` | déclaration du module `physics`, ordre des systèmes, réglages du module, `physics.status`, `physics.enable`, `physics.disable`, `physics.draw.set`, `physics.cook.check` ; documentation technique | `crates/t3dd_physics/**` (sauf `Cargo.toml` jusqu'à la fusion des squelettes, puis possédé), `docs/help/en/physics/**` | `physique-pont-solveur`, `physique-rejeu-par-ilot`, `physique-personnages`, `physique-poupees` | `physics_off_costs_nothing` ; parité de commande ; C-9 |
| `physique-cuisson` | cuisson, clé, refus | `crates/t3dd_physics_cook/**` | `physique-pont-solveur`, `physique-filtrage-et-materiaux` | `cook_same_bytes_x86_arm`, `cook_parallel_same_bytes` |
| `physique-vehicules` | module `vehicle` | `crates/t3dd_physics_vehicle/**` | `physique-module` | §3.18.1 (véhicules) ; `prep-physique-vehicules` |
| `physique-destruction` | module `destruction` | `crates/t3dd_physics_destruction/**` | `physique-module`, `physique-cuisson` ; question 2 | §3.18.1 (destruction) ; `prep-physique-destruction` |
| `physique-editeur` | lignes d'inspecteur, outils de la vue 3D, panneaux (§9 « Dans l'éditeur ») | `crates/t3dd_editor_tools/src/physics/**` et la ligne qui déclare ce module dans `crates/t3dd_editor_tools/src/lib.rs` (seul lot de ce design à toucher ce fichier) | `physique-module` | parité : aucune action du panneau sans commande |
| `physique-exemple-et-bancs` | exemple, bancs de §12.3 qui ne sont à aucun autre lot | `examples/p5-physique/**`, la ligne de l'exemple dans les membres du `Cargo.toml` racine, `bench/physique-scaling/**`, `bench/physique-memoire/**`, `bench/physique-repos/**`, `bench/cmp-objets-dynamiques/**` | `physique-module` | C-4, C-5, C-10, CMP-1 publiés ; rapport de P5 |

**Ce qui part en parallèle** : après `physique-interface-solveur`, les lots `physique-filtrage-et-materiaux`
et `physique-banc-moteurs` ; puis `physique-index-et-requetes` ; après `physique-corps-et-pas`, les lots
`physique-rejeu-par-ilot`, `physique-personnages`, `physique-poupees` ensemble ; `physique-cuisson`
dès le pont. Les couches du dessus se codent et se testent sur le solveur d'essai pendant que le banc
tourne.

**Relecture et conformité** : chaque lot passe la relecture complète puis la conformité avant sa
fusion (DEC-078), et `tools/check.sh` (DEC-089).

### 14.1 Le graphe des lots

```text
physique-squelettes ──► physique-interface-solveur ──┬─► physique-filtrage-et-materiaux ──► physique-index-et-requetes ──► physique-evenements-et-capteurs ─┐
physique-banc-moteurs ───────────────────────────────┴─► physique-pont-solveur ──┬─► physique-cuisson                                                     │
                                                                                 │                                                                        ▼
                                                                                 │                                              physique-corps-et-pas ◄────┘
                                                                                 │                         ┌──────────────────────┼──────────────────────┐
                                                                                 │                         ▼                      ▼                      ▼
                                                                                 │          physique-rejeu-par-ilot     physique-personnages     physique-poupees
                                                                                 │                         └──────────────────────┼──────────────────────┘
                                                                                 └───────────────────────────────────────► physique-module ◄──────────────┘
                                                                                                                 ┌────────────┼─────────────┬──────────────┐
                                                                                                                 ▼            ▼             ▼              ▼
                                                                                                  physique-vehicules  physique-destruction  physique-editeur  physique-exemple-et-bancs
```

### 14.2 Ce que chaque lot doit lire avant d'écrire

Règle de DEC-260 : la consigne d'un lot nomme la spec, l'étude et le design du sujet.

| Lot | Spec et études | Parties de ce design |
|-----|----------------|----------------------|
| `physique-interface-solveur` | spec flux F | 011 (§3.3), 017 (§4) |
| `physique-pont-solveur` | spec flux F, J ; étude `004-…` §2.1, §2.7 | 011, 012, 015 (§3.12.12), 009 (§10) |
| `physique-filtrage-et-materiaux` | spec flux F point 4 ; étude `007-…` §5.3 | 014 (§3.10, §3.11) |
| `physique-index-et-requetes` | spec flux C ; étude `007-…` §5.1 | 013 |
| `physique-evenements-et-capteurs` | spec flux F points 5 et 6 ; étude `007-…` §5.2 | 014 (§3.9, §3.10) |
| `physique-corps-et-pas` | spec flux A, B, D, F ; étude `004-…` §2.2 à §2.5 | 011 (§3.4, §3.5), 012, 016 (§3.18) |
| `physique-rejeu-par-ilot` | spec flux E, J ; étude `004-…` §2.6 | 015 |
| `physique-personnages` | spec flux H ; étude `004-…` §2.9 | 016 (§3.13) |
| `physique-poupees` | spec flux G ; étude `005-…` §2.14 ; étude d'animation `007-…` (brevets) | 016 (§3.14) |
| `physique-module` | brief de P5 | 009 (§9), 012 (§3.7.1) |
| `physique-cuisson` | spec flux I | 017 (§3.19) |
| `physique-vehicules` | spec flux F point 13, flux K point 7 ; étude `004-…` §2.10 | 016 (§3.15) |
| `physique-destruction` | spec flux K point 7 ; étude `004-…` §2.11 | 016 (§3.16) |
| `physique-editeur` | brief de P5 (« Dans l'éditeur ») | 009 (§9 « Dans l'éditeur ») |
| `physique-exemple-et-bancs` | brief de P5 (critères) | 018 (§12) |

### 14.3 Ce que chaque lot déclare en commandes et en réglages

| Lot | Commandes | Réglages |
|-----|-----------|----------|
| `physique-filtrage-et-materiaux` | `physics.channel.*`, `physics.profile.*`, `physics.filter.check`, `physics.material.*`, `physics.material_pair.*` | `physics.filter.profiles_max` |
| `physique-index-et-requetes` | `physics.query.run`, `physics.query.status` | `physics.query.*`, `physics.index.*` |
| `physique-evenements-et-capteurs` | `physics.contact.list` | `physics.events.*`, `physics.sensor_sweep.*` |
| `physique-corps-et-pas` | `physics.body.*`, `physics.force.add`, `physics.impulse.add`, `physics.shape.*`, `physics.constraint.*`, `physics.region.*`, `physics.island.list`, `physics.heightfield.set` | `physics.gravity_mps2`, `physics.solver.*`, `physics.island.*`, `physics.degrade.order`, `physics.sleep.*`, `physics.ccd.*`, `physics.region.*`, `physics.capacity.*` ; défaut du budget de la famille |
| `physique-rejeu-par-ilot` | `physics.hash.get`, `physics.resim.status`, `physics.resim.simulate`, `physics.state.export` | `physics.determinism`, `physics.resim.*`, `physics.history.max_bytes` |
| `physique-personnages` | `physics.character.*` | `physics.character.*` |
| `physique-poupees` | `physics.ragdoll.*` | `physics.ragdoll.*` |
| `physique-module` | `physics.status`, `physics.enable`, `physics.disable`, `physics.draw.set`, `physics.cook.check` | `physics.draw.channels` |
| `physique-cuisson` | — | `physics.cook.face_tables_default` |
| `physique-vehicules` | `vehicle.*` | `vehicle.*` |
| `physique-destruction` | `destruction.*` | `destruction.*` |

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.
