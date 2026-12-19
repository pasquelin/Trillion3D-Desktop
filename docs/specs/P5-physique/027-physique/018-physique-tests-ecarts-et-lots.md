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

### 12.2 Bancs préparatoires (ils donnent les chiffres, DEC-175 lu sous DEC-296 et DEC-346)

Un banc préparatoire mesure des bibliothèques tierces, écrit par l'agent de mesures
(`03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la porte »). Les noms sont ceux de la
table T-PHY (`03-techniques-de-pointe/03-physique.md`).

| Banc préparatoire | Mesure | Décide |
|----------------------------------------|--------|--------|
| `prep-physique-moteurs` | empilements longs, 10³ à 10⁵ corps actifs, 16 piles de 10 poupées à moteurs, rafale de requêtes ; la bibliothèque dans notre moteur, Rapier et PhysX en repère ; Box3D hors du choix (DEC-346) | les chiffres publiés et les défauts ; jamais le moteur (DEC-296) |
| `prep-physique-solveur` | stabilité et coût : un ou plusieurs sous-pas, piles, chaînes, rapports de masse, chaînes de poupée sans correction après le calcul, 60 et 120 Hz | défauts de sous-pas et d'itérations ; coût du pas par îlot (D-10) |
| `prep-physique-statique` | 10⁵, 10⁶, 2·10⁶ fixes : une couche de phase large contre deux, reconstruction de l'arbre de Jolt, ajout par lots (D-9) | publié ; ne change pas D-3 (brevet) |
| `prep-physique-cellules` | précision `f32` par région contre double précision de Jolt, à 10, 100, 1 000 km | `physics.region.max_ulp_m` |
| `prep-physique-scaling` | 1 à N cœurs, par notre ordonnanceur, un monde contre plusieurs régions | plafond, régions |
| `prep-physique-determinisme` | empreinte par pas sur x86-64 et arm64, avec et sans l'option de la bibliothèque (D-6) ; même empreinte web et native | coût de l'option |
| `prep-physique-retour` | sauvegarde et restauration filtrées de la bibliothèque (D-5), 100 à 10 000 corps actifs | coût du rejeu par îlot |
| `prep-physique-continu` | balles contre murs de 1 à 10 cm, 60 et 120 Hz | `physics.ccd.*` |

Règle de lecture : un écart ne se lit qu'au-delà du bruit (DEC-103) ; tout gain compte (DEC-130).

### 12.3 Bancs de nos lots (après validation)

| Banc | Lot | Mesure | Seuil ou règle |
|------|-----|--------|----------------|
| `prep-physique-requetes` (puis `bench/physique-requetes`) | `physique-requetes` | rayons et balayages par ms, 1 à N cœurs, 0 %, 1 %, 100 % actifs ; latence d'une requête non prédite (fenêtre W2) ; dispute du verrou partagé de lecture de Jolt à N cœurs | publié ; une dispute mesurée au-delà du bruit est la seule preuve qui rouvrirait un index à nous (écart §13.1) |
| `prep-physique-evenements` | `physique-evenements-et-capteurs` | 10⁴ débuts par pas, empreinte de la suite à 1 à 64 fils et deux architectures, traduction en Rust | identique ; 0 allocation Rust |
| `prep-physique-materiaux` | `physique-filtrage-et-materiaux` | coût par contact de la table dans la bibliothèque (D-8) ; symétrie sur 10⁶ paires | symétrie exacte |
| `prep-physique-sommeil` | `physique-corps-et-pas` | coût étage par étage d'un monde endormi de 10⁶ corps | zéro à chaque étage |
| `prep-physique-personnages` | `physique-personnages` | capsules par ms : la bibliothèque (D-14), Rapier en repère | publié |
| `prep-physique-vehicules` | `physique-vehicules` | stabilité à haute vitesse, temps par véhicule de la bibliothèque | à publier |
| `prep-physique-destruction` | `physique-destruction` | morceaux par ms ; mur de 1 000 morceaux | budget tenu |
| `prep-physique-champs` | `physique-corps-et-pas` | 10⁴ corps dans une sphère : temps d'un champ `impulse` contre 10⁴ impulsions datées ; coût d'un monde sans champ ; mur de 1 000 morceaux sous `strain` | coût nul sans champ ; champ plus rapide que les impulsions une par une |
| `prep-physique-cache` | `physique-cache` | 10⁴ morceaux, 10 s à 120 Hz : octets du cache, temps de décodage d'une image, temps d'un saut, erreur maximale | erreur sous `physics.cache.max_error_m` ; chiffres publiés face au cache d'Unreal |
| `prep-physique-effets-gpu` | P6 (contrat ici) | effets GPU contre processeur, avec et sans relecture | repli visible |
| `bench/physique-memoire` | `physique-exemple-et-bancs` | octets par corps, 10⁵ corps, actifs et endormis ; face à Unreal | moins qu'Unreal |
| `bench/physique-scaling` | idem | C-4 | ci-dessus |
| `bench/cmp-objets-dynamiques` | idem | C-10, CMP-1 | ci-dessus |
| `bench/physique-repos` | idem | C-5 | ci-dessus |

Chaque banc se lance par une commande et rend du JSON (règle n°3) ; sa fiche liste les réglages qui
diffèrent des défauts et sa machine (DEC-148).

### 12.4 Tests

Les tests sont nommés dans chaque partie : §3.7.13 (le pas), §3.8.14 (requêtes), §3.9.8 (événements),
§3.10.5 (filtrage et capteurs), §3.11.6 (matériaux), §3.12.8 (déterminisme et rejeu), §3.13.6
(personnages), §3.18.1 (poupées, véhicules, destruction, terrain, eau). S'y ajoutent :

| Test | Ce qu'il prouve |
|------|-----------------|
| `physics_creates_no_thread` | exigé par le brief ; fils du processus comptés avant et après |
| `physics_off_costs_nothing` | module éteint : aucun nœud, aucune allocation (DEC-101) |
| `commands_all_dated_writes` | toute commande qui écrit un corps simulé exige un pas visé |
| `settings_all_declared` | chaque réglage de §9 a défaut, bornes, unité, description (C-9) |
| `backend_matches_contract` | la bibliothèque, par le pont, passe les tests de contrat de ce design : ordre des mots, poses, événements, requêtes, rupture, poupées, véhicules, sauvegarde filtrée |
| `layout_digest_checked` | le pont refuse une bibliothèque dont `jolt_layout_digest` n'est pas le sien |
| `undated_placement_write_is_undone` | une écriture de `Placement` d'un corps dynamique sans action datée est défaite au même pas et comptée |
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
| `EX-5` tâches du moteur, aucune attente du jeu | `physique-pont-bibliotheque` | `physics_creates_no_thread`, `library_never_waits_game_code` |
| `EX-6` requêtes de tout fil, état entier | `physique-requetes` | `query_never_during_step`, `predicted_query_same_at_replay` |
| `EX-7` requêtes groupées | `physique-requetes` | `query_batch_allocates_nothing`, `prep-physique-requetes` |
| `EX-8` filtrage riche | `physique-filtrage-et-materiaux`, `physique-requetes` | `filter_three_responses`, `ignore_list_respected`, `post_filter_is_pure` |
| `EX-9` sortes et sommeil distincts, ordre du jeu | `physique-corps-et-pas` | `static_body_has_no_sleep_state`, `game_order_wins_same_step` |
| `EX-10` cinématique et téléportation | `physique-corps-et-pas` | `kinematic_target_pushes`, `teleport_zeroes_velocity` |
| `EX-11` contenu des événements | `physique-evenements-et-capteurs` | `contact_began_fields_complete` |
| `EX-12` objet détruit dit | `physique-evenements-et-capteurs` | `destroy_emits_end_same_step` |
| `EX-13` déclencheurs dans la simulation | `physique-evenements-et-capteurs` | `fast_body_never_crosses_sensor_silently` |
| `EX-14` rappels purs | `physique-corps-et-pas` | `library_never_waits_game_code` ; revue |
| `EX-15` déterminisme réglable, coût dit | `physique-pont-bibliotheque` | `prep-physique-determinisme` ; `bridge_follows_math_deterministic` |
| `EX-16` rejeu borné par îlot | `physique-rejeu-par-ilot` | `island_resim_touches_only_its_bodies` |
| `EX-17` pause, pas, couper | P1 (`frame.pause`, `frame.step`, `module.disable`, `system.disable`) | `physics_disable_keeps_state` |
| `EX-18` créations en masse sans bloquer | `physique-corps-et-pas` | `cell_entry_one_lot` |
| `EX-19` positions `f64` | `physique-corps-et-pas` | `region_precision_at_10_000_km` |
| `EX-20` tout par commande | tous | parité (C-8) |
| `EX-21` filtrage sur couches | `physique-pont-bibliotheque`, `physique-filtrage-et-materiaux` | `filter_three_responses`, `one_broad_phase_layer` |
| `EX-22` capacités dites | `physique-corps-et-pas` | `capacity_overflow_is_reported` |
| `EX-23` détection continue par corps | `physique-corps-et-pas` | `ccd_auto_upgrade_is_replayed` ; `prep-physique-continu` |
| `EX-24` capteurs, coût, balayage | `physique-evenements-et-capteurs` | `sensor_never_sleeps`, `sweep_no_double_entry` |
| `EX-25` poupée par données | `physique-poupees`, `physique-cuisson` | `ragdoll_created_in_one_lot` |
| `EX-26` rupture, plasticité, mélange | `physique-pont-bibliotheque` (bibliothèque ; plasticité : D-13) | `joint_breaks_once`, `plastic_target_moves` |
| `EX-27` personnage à pas fixe | `physique-personnages` | `character_same_at_any_rate`, `character_state_size_capped` |
| `EX-28` mouvement changé sans écriture directe | `physique-personnages` | `character_state_only_by_dated_actions`, `character_cases_compose` |
| `EX-29` données cuites | `physique-cuisson` | `cook_same_bytes_x86_arm` |
| `EX-30` déclenchement des corrections | `physique-rejeu-par-ilot` | `resim_trigger_sees_velocity` |
| `EX-31` synchronisation des pas | P9 | — |
| `EX-32` instantané par corps utiles | `physique-rejeu-par-ilot` | `solver_state_empty_at_rest`, `prep-physique-retour` |
| `EX-33` sommeil en unités physiques | `physique-corps-et-pas` | `sleep_time_same_at_any_rate`, `free_body_never_sleeps_at_apex` |
| `EX-34` ordre indépendant de la création | `physique-corps-et-pas` | `same_set_any_creation_order_same_result` |
| `EX-35` montée sur un seul îlot | `physique-pont-bibliotheque` | `bench/physique-scaling` |
| `EX-36` jamais attendre le fil du jeu | `physique-pont-bibliotheque` | `library_never_waits_game_code` |
| `EX-37` non cuit refusé | `physique-cuisson`, `physique-corps-et-pas` | `uncooked_shape_refused_in_game` |

### 12.7 Tests nommés par la traçabilité et décrits ici

| Test | Ce qu'il prouve |
|------|-----------------|
| `dated_write_survives_step` | une écriture datée du pas k + 2 n'est écrasée ni au pas k ni au pas k + 1 |
| `game_order_wins_same_step` | un réveil daté et un endormissement de Jolt au même pas : le corps est éveillé |
| `kinematic_target_pushes` | un cinématique mené par cible pousse un dynamique avec la vitesse déduite |
| `teleport_zeroes_velocity` | une téléportation sans vitesse donnée met les vitesses à zéro et publie le drapeau de P1 |
| `contact_began_fields_complete` | chaque champ d'EX-11 est rempli et cohérent (normale unitaire, masses positives) |
| `physics_disable_keeps_state` | `system.disable physics.solve` puis `system.enable` laisse poses et vitesses intactes |
| `cell_entry_one_lot` | 10⁴ corps fixes d'une cellule entrent en un seul lot, au pas daté |
| `character_state_only_by_dated_actions` | `CharacterState` ne change que par le pas et par des actions datées (`steer`, `force`, `hold`, `limits`, `position`, `velocity`) |

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | Coût | Ce qui le lève |
|-------|------|----------------|
| **Aucun index à nous** (lettre de DEC-334, révisée par DEC-362) | une requête non prédite lit l'état au plus un pas plus tard (fenêtre W2) ; le verrou partagé de lecture de Jolt peut être disputé à beaucoup de cœurs | demande du mainteneur du 2026-12-18 : ne pas payer deux index. L'esprit de DEC-334 est gardé (§3.8). Seule une dispute mesurée par `prep-physique-requetes`, au-delà du bruit, rouvrirait un index à côté |
| **Une seule couche de phase large** (conseil de Jolt : deux ou trois) | l'arbre de Jolt tient aussi les fixes ; sa reconstruction réutilise les parties inchangées | fait : deux couches réunissent les éléments des revendications 16 et 18 de US 7,940,265 (§3.8.2) ; DEC-332 l'interdit. Demande D-3 ; une seule couche aussi au web (DEC-362) |
| **Contrôleur de personnage de la bibliothèque** (lettre de DEC-176 : « contrôleur à nous ») | le contact avec le monde est celui de Jolt (`CharacterVirtual`), dans notre bibliothèque | DEC-362 (révise DEC-176 sur ce point) |
| **Le pont ne fusionne pas avant D-1, D-2, D-3, D-5, D-6** | P5 attend la bibliothèque | le mainteneur ou la session qui conduit le dépôt partagé les écrit (règles de son `AGENTS.md`) |
| Le dépôt partagé épingle Jolt 5.6.1 en développement (spec flux F) ; la dernière version est 5.7.0 (2026-11-14) | le banc doit dire quelle version il mesure | le mainteneur met à jour le dépôt partagé (T3D-12) |
| La plasticité des liaisons manque à la bibliothèque (rupture et mélange y sont) | `plastic_target_moves` attend | D-13 |
| Les seuils de correction (`physics.resim.*`) sont des valeurs d'attente | une correction trop ou pas assez fréquente | `prep-physique-retour`, puis mesure en P9 |
| La chaîne de licences des outils de construction du pont n'est pas résolue paquet par paquet | une licence refusée découverte tard | `cargo deny` au lot du pont, options retenues (DEC-061) |
| US 12,145,066 (relais d'avance du temps, actif jusqu'au 2041-12-27) touche la porte des actions datées de P1 et P9, pas la physique | — | signalé aux designs de P1 et de P9 ; chacun l'écarte lui-même (DEC-332) |

### 13.2 Risques

| Risque | Effet | Moyen de le lever |
|--------|-------|-------------------|
| une couche de phase large coûte plus que deux sur un grand monde figé | pas plus long à l'entrée des cellules | `prep-physique-statique` ; ajout par lots (D-9) ; le brevet expire le 2028-06-18 |
| le verrou partagé de lecture de Jolt est disputé par des lots parallèles | requêtes plus lentes à N cœurs | `prep-physique-requetes` ; lots groupés par tâche (D-4) |
| le changement d'une couche déplace les résultats du web | règle 1 de la bibliothèque | changement accepté par DEC-362 ; les empreintes du web le mesurent |
| les régions séparent des corps qui devraient se toucher | contacts manqués à la frontière | fusion avant contact (`merge_margin_m`) ; test `region_merge_is_dated` ; banc |
| la restauration par parties de Jolt coûte plus que prévu | rafales plus chères | budget de rafale (§3.12.4) ; `prep-physique-retour` |
| une mise à jour du dépôt partagé côté web casse le natif | moteur cassé | version épinglée ; tests de contrat du pont en CI |
| une demande à la bibliothèque tarde | lots de P5 bloqués | les couches Rust se codent contre l'interface C actuelle ; seuls les tests qui en dépendent attendent |
| la dégradation douce change trop le jeu loin du joueur | comportement visible | ordre réglable ; bancs de régularité |
| une revendication dépendante non lue couvre une voie du §8 | travail à refaire | DEC-332 : chaque lot touché relit les revendications de son sujet avant d'écrire ; les voies sont écrites hors des revendications indépendantes lues, élément par élément |

### 13.3 Questions pour le mainteneur, et demandes

**Aucune question ouverte.** Les trois questions de l'alignement sont fermées par DEC-362, qui a
pris les recommandations :

| Question | Réponse (DEC-362) | Où |
|----------|-------------------|-----|
| Q-1 personnage rapide | celui de la bibliothèque, complété par D-14 ; le Rust garde vitesse libre et contraintes du jeu | §3.13 |
| Q-2 une seule couche au web | oui, partout ; changement de résultats mesuré et accepté | §3.8.2, D-3 |
| Q-3 réflexes des poupées | ceux de la bibliothèque ; 019 choisit actes et profils | §3.14.2 |
| index des requêtes | celui de la bibliothèque, sans index à nous (révise DEC-334) | §3.8 |

**Réponses déjà appliquées** (DEC-345, DEC-346, DEC-350, DEC-355, DEC-360, DEC-362) :

| Question posée | Réponse appliquée | Où |
|----------------|-------------------|-----|
| correction des liaisons après le calcul (projection) | retirée (DEC-264) ; sous-pas par îlot | §3.14.3, §3.7.4 |
| lecture « au pas k » du monde | avancée en P5 ; un seul historique, celui du monde | §3.12.3, §3.12.4 |
| véhicules à chaque sous-pas | la contrainte de véhicule de Jolt est résolue à chaque pas de collision | §3.15 |
| contact entre corps rejoué et non rejoué | compté et surveillé ; la correction suivante le règle | §3.12.4 point 7 |
| Box3D | hors du choix (DEC-346) | §10 de la tête |
| brevets | DEC-332 : la spec écarte elle-même les revendications (§8 de la tête, §3.8.2) | §13.2 |
| origine des grands mondes | par région (DEC-350) | §3.5 |
| mode réseau des corps (Q-23 du réseau) | quatre modes, un par îlot (DEC-355) | §3.12.9 |
| `CombatBones` | défini dans `t3dd_physics`, écrit par l'animation (DEC-360) | §3.14.7, §4 |

**Demandes au dépôt Trillion3D-Physics.** Chaque demande vise un module de la bibliothèque (nommé en
mots), dit le besoin et la raison. Elle s'écrit dans le dépôt partagé, selon ses règles (une tâche, une
branche, sa relecture, ses deux modules web reconstruits au bit près ou ce qui change dit).

| N° | Module visé | Besoin | Raison |
|----|-------------|--------|--------|
| D-1 | le module du monde, l'interface C | plusieurs mondes par processus : un pointeur de monde dans chaque appel ; recréer un monde plus grand et y restaurer l'état | une région par origine (DEC-350) ; régions en parallèle ; croissance des capacités (§3.7.9) |
| D-2 | le module du monde | `jolt_init` reçoit un système de tâches et un allocateur temporaire de l'appelant (fonctions C) ; aucun fil créé | aucun fil à la physique (brief, D2) ; zéro allocation dans le pas (C-2) |
| D-3 | le module du monde (couches de phase large) | une seule couche de phase large ; la règle « deux fixes ne se rencontrent jamais » reste dans la table de paires | US 7,940,265 (§3.8.2) ; DEC-362 |
| D-4 | le module des formes restaurées et des lancers, le module des recouvrements | lots de recouvrements, de points et de boîtes ; mode « tous les contacts » trié ; sous-forme, matériau, drapeau de pénétration dans un résultat ; faces arrière par requête ; égalité de fraction rompue par l'identifiant le plus petit ; réponses en tâches de l'appelant ; requête contre une liste de corps à des poses données | porte des requêtes (§3.8) ; capteurs traversés (§3.10.4) ; pas passé du réseau (§3.8.12) |
| D-5 | le module de passation d'état | sauvegarde et restauration filtrées immédiates, contacts et liaisons compris ; index des paires, personnages, poupées, corps gelés ; empreinte de l'état ; liste des îlots du pas ; passage temporaire d'un dynamique en cinématique | rejeu par îlot (DEC-330, §3.12.12) ; modes réseau (DEC-355) |
| D-6 | le fichier de construction ; tout module sur le chemin d'un pas | option qui passe `CROSS_PLATFORM_DETERMINISTIC` à `ON` (bibliothèque, web, cuisson) ; aucune fonction transcendante de la plateforme sur le chemin prédit ; gel hors de vue éteint par corps prédit | DEC-298 (§3.12.1) |
| D-7 | le module des contacts, l'index des paires | champs du contact (sous-formes, normale, vitesses, masses, pénétration, matériaux) ; contact continu et choc sur demande, au-dessus d'un seuil ; le sommeil ne finit pas un contact | EX-11, DEC-334 (§3.9) |
| D-8 | le module du monde (combinaison), le module du terrain | table de matériaux : identifiants par corps, sous-forme et couche de terrain ; modes, poids, exceptions par paire ; explication d'une valeur combinée | DEC-334 « table prouvée » (§3.11) |
| D-9 | le protocole de commandes | ajout par lots des `ADD` contigus d'un pas | bon arbre de Jolt, cellules qui entrent (§3.7.2) |
| D-10 | le module du monde | nombre de pas de collision de `jolt_step` ; sous-pas en plus pour des îlots nommés (sauver, geler, avancer, rendre) | DEC-176, DEC-345 (§3.7.4) |
| D-11 | le module des poses | poses écrites dans l'ordre des identifiants moteur | déterminisme de la sortie (§3.7.6) |
| D-12 | le module du monde | seuils de sommeil en m/s et en s, par corps | EX-33 (§3.7.8) |
| D-13 | le module des liaisons | déformation qui reste (plasticité) ; engrenage, crémaillère, poulie | DEC-296 (§3.7.12) |
| D-14 | le module du personnage | N personnages par identifiant, avancés en tâches ; état sauvé ; normale, corps et matériau du sol ; forme allégée par personnage ; aperçu d'un déplacement sans écriture ; axes de rotation bloqués à l'ajout d'un corps | DEC-296 (3), §3.13 |
| D-15 | le module des véhicules, le module des poupées | échelle de masse inverse de contact entre profils (gravats sous les roues) ; squelette réduit d'une poupée au loin | §3.15, §3.14.6 |
| D-16 | le protocole de commandes, le module du monde | mot `FIELD` : volume, atténuation, direction, action, grandeur, filtre ; corps du volume trouvés par une requête de la phase large ; calcul par lots en tâches de l'appelant ; ordre par identifiant moteur ; seuil de réveil ; liste triée des morceaux touchés rendue pour `strain` et `anchor` | §3.16.1 |
| D-17 | le module des corps mous | changement en vie des sommets tenus, de l'étirement, de la flexion, de la pression et de l'amortissement ; sous-pas, épaisseur, gonflement maximal et distance de remise à zéro passés par monde au lieu de constantes | §3.17, réglages `physics.soft.*` |

**Demandes de l'animation** (`019-animation`, partie `020-…` §13.3, ligne `027-physique`, et partie
`014-…`) :

| Demande | Réponse | Où et comment |
|---------|---------|---------------|
| (a) sortie du mélange animation-physique par corps | **accordée** | `RagdollBlendedPose`, écrit par `physics.collect`, lu seulement par l'animation (§3.14.2) |
| (b) choix d'un profil de pilotage nommé par partie du corps, écrit par pas dans `RagdollTargets` | **accordée** | l'asset cuit ses **parties** (au plus `RAGDOLL_PARTS_MAX` = 8, chacune une liste de corps) et ses profils de pilotage nommés (§3.14.1). `RagdollTargets` gagne une colonne `part_profile` : un indice de profil (`u8`) par partie, écrit par pas. `physics.ragdoll_drive` donne aux moteurs des liaisons de la partie la raideur et l'amortissement du profil choisi. Aucun gain libre : un indice hors de la table est refusé et compté. Test `ragdoll_part_profile_applies` (§3.14.2) |
| (c) formes cinématiques de combat lues dans `CombatBones` | **accordée** | pour chaque personnage qui a `CombatBones`, `physics.intake` crée un corps cinématique par os de combat (forme cuite dans l'asset de ragdoll, classe `gameplay`) ; `physics.kinematic_targets` (système 3, avant `physics.solve`) lui donne la pose de l'os comme cible du pas (§3.14.7). Profil `combat` : réponse `report` (contact signalé, aucune poussée). Même pas, aucune lecture de la pose complète. Test `combat_shapes_follow_bones_same_step` |
| (d) impulsions de contact lisibles par les réflexes | **accordée** | `ContactBegan`, `ContactPersisted` et `ContactHit` portent l'impulsion normale, triés par paire (§3.9.1) ; les réflexes les lisent comme tout lecteur |
| (e) mesure `prep-anim-physique-retard` comme entrée du défaut de `physics.ragdoll.near_distance_m` | **accordée** | la règle écrite du défaut (tête, réglages) reste la valeur d'attente ; la mesure la remplace au lot `physique-poupees` |

**Demandes à d'autres designs** (ce design ne les écrit pas ; il les nomme) :

| À qui | Demande | Pourquoi |
|-------|---------|----------|
| animation (`019-animation`) | `anim_after_physics` **lit seulement** `RagdollBlendedPose`, qui vient de la bibliothèque ; `CombatBones` est défini dans `t3dd_physics` (DEC-360) ; aucun réflexe de poupée en Rust (DEC-362) | DEC-296 : un seul propriétaire, la bibliothèque (§3.14.2) |
| réseau (`028-reseau`, §3.28) | remplacer `physics.query.snapshots_kept` et `QueryGate::run_on_leaves` par `QueryGate::run_at_step(k)` | il n'y a plus d'index ni d'instantané à nous (§3.8.12) |
| séquenceur (`367-sequenceur-et-navigation`) | une section `physics_cache` qui joue un asset de cache à l'instant de la séquence ; régime `cached` du film | §3.16.2 |
| animation (`019-animation`) | le codec (§3.10 de 019) encode aussi des pistes sans hiérarchie : une piste de translation et de rotation par corps, et des pistes de position pour les sommets d'un corps mou | §3.16.2 : un seul codec dans le moteur |
| socle des crates | la ligne `t3dd_animation` de `tools/crates.tsv` cite « ragdoll » ; le lot `physique-squelettes` (qui possède ce fichier, §14) retire ce mot et regénère la carte des crates | le ragdoll vit dans `t3dd_physics_ragdoll` ; l'animation écrit seulement les cibles |

### 13.4 Les réponses du mainteneur, appliquées à la lettre

| Décision | Réponse | Où elle s'applique |
|----------|---------|--------------------|
| DEC-176 | 120 Hz, un sous-pas, sous-pas par îlot, budget qui dégrade doucement | §3.7.4, §3.7.10 |
| DEC-176 | déterminisme « même binaire » par défaut | §3.12.1 |
| DEC-176 | contrôleur de personnage à nous | §3.13 : celui de la bibliothèque, complété (DEC-362) |
| DEC-176 | véhicules en module éteint | §3.15 : module `vehicle`, véhicules de la bibliothèque |
| DEC-296 | module Jolt du dépôt partagé (Trillion3D-Physics) ; lien qui casse, déformation qui reste, mélange par corps dans ce dépôt | §3.1, §10 de la tête, §3.7.12 (plasticité : D-13), §3.14 |
| DEC-296 (2) | trois réponses par canal, profils nommés | §3.10 |
| DEC-296 (3) | deux mouvements de personnage | §3.13 |
| DEC-296 (4) | prédiction active dans les modules réseau | §3.12.10 |
| DEC-298 (1) | déterminisme de Jolt dans les modules qui prédisent ou rejouent, cuisson identique | §3.12.1, §3.19.2 |
| DEC-330 | 32 bits dans la cellule, 64 bits pour la placer ; DEC-176 prime sur DEC-298 (2) | §3.5 (origine par région, accordée par DEC-350) |
| DEC-330 | un pas de retard, prédiction pour le joueur | §3.13.5 |
| DEC-330 | deux copies légères, échangées par lots, lues sans verrou | §3.4 |
| DEC-330 | requêtes des personnages en lots parallèles, budget par image | §3.8.5, §3.13.3, §3.7.10 |
| DEC-330 | test de balayage pour les objets rapides | §3.10.4 |
| DEC-330 | rejeu par îlot dès P5 | §3.12.4 |
| DEC-330 | déplacement direct seulement par commande datée | §3.4.4 |
| DEC-334 | index à nous à deux niveaux, arbre du moteur en repli | §3.8 : l'arbre de Jolt en une couche ; aucun index à nous (écart §13.1) |
| DEC-334 | tableaux triés par paire, sans rappel, ensemble dans la photo, contact continu éteint | §3.9 : faits par la bibliothèque ; ensemble sauvé par D-5 |
| DEC-334 | table de matériaux prouvée | §3.11 : table envoyée à la bibliothèque (D-8) |
| DEC-334 | grille de perception des foules en P6 | §3.8.8 |
| DEC-332 | jamais une technique brevetée ; une autre voie | §8 « Brevets » de la tête |
| DEC-345 | ragdolls par sous-pas ; lecture « au pas k » en P5 ; véhicules à chaque sous-pas ; contact rejoué et non rejoué compté | §3.14.3, §3.12, §3.15 |
| DEC-350 | origine par région accordée | §3.5 |
| DEC-355 | quatre modes réseau des corps, un par îlot | §3.12.9 |
| DEC-360 | `CombatBones` dans `t3dd_physics` | §3.14.7 |
| DEC-362 | index de la bibliothèque en une couche, partout ; personnage de la bibliothèque complété ; réflexes des poupées dans la bibliothèque | §3.8, §3.13, §3.14 |
| DEC-346 | moteur sur toutes les plateformes ; module Jolt partagé ; Box3D hors du choix ; projection retirée | §10 de la tête, §3.14.3 |

### 13.5 Ce qui n'a pas pu être vérifié

- Aucun chiffre de ce design n'est mesuré chez nous ; les tailles de §6 et §3.12.7 sont des calculs.
- Le pas par îlot n'a été cherché que dans la documentation de Jolt.
- La bibliothèque a été lue, pas construite ni lancée : ses comportements cités viennent du code lu le
  2026-12-18. Les revendications de US 7,940,265 n'ont pas pu être relues ce jour (site indisponible) :
  l'analyse du §3.8.2 repose sur la lecture consignée au §8 de la tête.
- La valeur par défaut du seuil de choc de Box3D n'est pas lue (seul le seuil existe) ; elle ne sert que
  d'idée.
- Les revendications **dépendantes** des brevets du §8 n'ont pas toutes été lues ; les indépendantes
  l'ont été. Les recherches de brevets sur les matériaux sont négatives : l'absence n'est pas prouvée.
- Les licences des outils de construction du pont ne sont pas résolues paquet par paquet.

## 14. Découpage en lots

Chaque lot vit dans son arbre git, sur sa branche (DEC-062). Deux lots ne possèdent jamais le même
fichier. Les squelettes vides créés par `physique-squelettes` passent ensuite au lot de leur crate, un
seul à la fois, comme en P1. Noms en français, préfixés `physique-`.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `physique-banc-moteurs` (agent de mesures, préparatoire) | §12.2 : la bibliothèque dans notre moteur, Rapier et PhysX en repère, huit bancs | `bench/prep-physique-moteurs/**`, `bench/prep-physique-solveur/**`, `bench/prep-physique-statique/**`, `bench/prep-physique-cellules/**`, `bench/prep-physique-scaling/**`, `bench/prep-physique-determinisme/**`, `bench/prep-physique-retour/**`, `bench/prep-physique-continu/**` | — | résultats JSON et fiche ; chiffres et défauts publiés (le moteur est fixé par DEC-296) |
| `physique-squelettes` | inscrire les 11 crates neuves et changer la ligne de `t3dd_physics` ; retirer « ragdoll » de la ligne `t3dd_animation` (§13.3) ; créer les squelettes vides ; regénérer la carte des crates | `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` (généré), `crates/t3dd_physics_*/Cargo.toml` et `src/lib.rs` vides, `crates/t3dd_physics/Cargo.toml` | validation du design | `dev.crate_map.generate` ; `tools/check.sh` passe |
| `physique-pont-bibliotheque` | la crate-frontière : liaison de `trillion3dPhysics` et `joltCook` (construction CMake du dépôt partagé épinglé), constantes de mots générées depuis la disposition des mots, contrôle de `jolt_layout_digest`, enveloppes sûres, adaptateur de tâches et allocateur temporaire (D-2), tests de contrat ; son dossier d'`unsafe` ; toute ligne de `deny.toml` que ses outils demandent (seul lot de ce design à toucher `deny.toml`) | `crates/t3dd_physics_backend/**`, les lignes de `deny.toml` de ses dépendances | `physique-squelettes` ; demandes D-1, D-2, D-3, D-5, D-6 servies dans le dépôt partagé ; `physique-banc-moteurs` pour les défauts | `backend_matches_contract` ; `layout_digest_checked` ; `physics_creates_no_thread` ; `fingerprint_same_on_x86_and_arm` ; `bridge_follows_math_deterministic` ; `one_broad_phase_layer` |
| `physique-filtrage-et-materiaux` | canaux, profils traduits en filtres, table de matériaux envoyée à la bibliothèque, commandes `physics.channel.*`, `physics.profile.*`, `physics.filter.check`, `physics.material*` | `crates/t3dd_physics_rules/**` | `physique-pont-bibliotheque` ; D-8 pour la table | §3.10.5 et §3.11.6 |
| `physique-requetes` | porte des requêtes : lots, fenêtres W1 et W2, budget, découpe par région, tri canonique, `run_at_step` ; commandes `physics.query.*` | `crates/t3dd_physics_query/**` | `physique-filtrage-et-materiaux` ; D-4 | §3.8.14 ; `prep-physique-requetes` |
| `physique-evenements-et-capteurs` | traduction des événements de la bibliothèque, règle des corps rapides et des capteurs, `physics.contact.list` | `crates/t3dd_physics_events/**` | `physique-requetes` ; D-7 pour les champs complets | §3.9.8 ; `prep-physique-evenements` |
| `physique-corps-et-pas` | composants, régions (un monde chacune), écriture des mots et lecture des poses, écriture non datée défaite, sommeil, capacités, liaisons (mots `JOINT`, `MOTOR`), terrain (`HEIGHT_FIELD_WRITE`), flottaison (`BUOYANCY`), corps mous (`SOFT`), collisionneurs d'effets, systèmes du pas, commandes `physics.body.*`, `physics.force.add`, `physics.impulse.add`, `physics.shape.*`, `physics.constraint.*`, `physics.region.*`, `physics.island.list`, `physics.heightfield.set`, `physics.soft.*`, `physics.field.*` ; champs physiques (`PhysicsField`, système `physics.fields`, mots `FIELD`) | `crates/t3dd_physics_bodies/**` | `physique-requetes`, `physique-evenements-et-capteurs` ; D-16 pour les champs, D-17 pour les corps mous changés en vie | §3.7.13 ; `sleeping_world_costs_nothing` ; `undated_placement_write_is_undone` ; tests des champs et `soft_commands_round_trip` (§3.18.1) ; `prep-physique-champs` |
| `physique-rejeu-par-ilot` | `SolverState` et `RegionDigest` lus par la sauvegarde filtrée (D-5), choix des îlots, corps suivis, modes réseau par îlot (DEC-355), contacts entre rejoués et suivis comptés, `physics.resim.status`, `physics.state.export` | `crates/t3dd_physics_replay/**` | `physique-corps-et-pas` ; D-5 ; le lot de l'ECS qui livre la vue « au pas k » (DEC-345) | §3.12.8 |
| `physique-personnages` | état ECS, vitesse libre, contraintes du jeu, mots `CHARACTER_*`, lecture de l'état de la bibliothèque, présentation tardive, `physics.character.*` | `crates/t3dd_physics_character/**` | `physique-corps-et-pas` ; D-14 | §3.13.6 |
| `physique-poupees` | asset de poupée et sa classe, profils nommés traduits en mots `RAGDOLL_*`, `RagdollTargets`, `RagdollBlendedPose`, réglages `physics.ragdoll.tune.*`, `physics.ragdoll.*` | `crates/t3dd_physics_ragdoll/**` | `physique-corps-et-pas`  | §3.18.1 (poupées) ; `ragdoll_chain_holds_without_projection` ; `ragdoll_part_profile_applies` |
| `physique-module` | déclaration du module `physics`, ordre des systèmes, réglages du module, type `CombatBones` (DEC-360), catégories `debug.draw.physics_*` déclarées par la règle du module `debug`, `physics.status` ; documentation technique | `crates/t3dd_physics/**` (sauf `src/cache/**`, et sauf `Cargo.toml` jusqu'à la fusion des squelettes, puis possédé), `docs/help/en/physics/**` | `physique-pont-bibliotheque`, `physique-rejeu-par-ilot`, `physique-personnages`, `physique-poupees` | `physics_off_costs_nothing` ; parité de commande ; C-9 ; `combat_shapes_follow_bones_same_step` |
| `physique-cuisson` | la sorte `physics` (`CookKind`) : pas `shape` (par `joltCook`), `ragdoll`, `support_graph`, refus des formes interdites | `crates/t3dd_physics_cook/**` | `physique-pont-bibliotheque`, `physique-filtrage-et-materiaux` ; le lot de la spec 018 qui livre `CookKind` et la table des sortes ; D-6 pour des octets identiques | `cook_same_bytes_x86_arm`, `cook_parallel_same_bytes` |
| `physique-vehicules` | module `vehicle` : composants, mots `VEHICLE*` et `DRIVE`, lecture de l'état | `crates/t3dd_physics_vehicle/**` | `physique-module` ; D-15 pour les gravats | §3.18.1 (véhicules) ; `prep-physique-vehicules` |
| `physique-destruction` | module `destruction`, dont les actions `strain` et `anchor` des champs (§3.16.1) et la cuisson des champs `anchor` de la scène dans le graphe | `crates/t3dd_physics_destruction/**` | `physique-module`, `physique-cuisson`, `physique-corps-et-pas` (champs) | §3.18.1 (destruction) ; `field_strain_matches_damage`, `field_anchor_cooked_costs_nothing` ; `prep-physique-destruction` |
| `physique-cache` | cache de simulation (§3.16.2) : système `physics.cache_record`, tampon brut, cuisson par le codec de l'animation, asset `physics_cache`, `PhysicsCachePlayer` (modes `visual` et `kinematic`), commandes `physics.cache.*` | `crates/t3dd_physics/src/cache/**` | `physique-module` ; le lot de 019 qui livre le codec (§3.10 de 019) et sa demande de pistes sans hiérarchie ; la section `physics_cache` de 367 pour `cache_plays_in_sequence` | tests `cache_*` (§3.18.1) ; `prep-physique-cache` |
| `physique-editeur` | lignes d'inspecteur, outils de la vue 3D, panneaux (§9 « Dans l'éditeur ») | `crates/t3dd_editor_tools/src/physics/**` et la ligne qui déclare ce module dans `crates/t3dd_editor_tools/src/lib.rs` (seul lot de ce design à toucher ce fichier) | `physique-module` | parité : aucune action du panneau sans commande |
| `physique-exemple-et-bancs` | exemple, bancs de §12.3 qui ne sont à aucun autre lot | `examples/p5-physique/**`, la ligne de l'exemple dans les membres du `Cargo.toml` racine (seul lot de ce design à toucher ce fichier), `bench/physique-scaling/**`, `bench/physique-memoire/**`, `bench/physique-repos/**`, `bench/cmp-objets-dynamiques/**` | `physique-module` | C-4, C-5, C-10, CMP-1 publiés ; rapport de P5 |

**Ce qui part en parallèle** : `physique-banc-moteurs` dès maintenant, sur la bibliothèque telle
qu'elle est ; les demandes D-1 à D-17 dans le dépôt partagé ; après le pont,
`physique-filtrage-et-materiaux`, puis `physique-requetes` ; après `physique-corps-et-pas`, les lots
`physique-rejeu-par-ilot`, `physique-personnages`, `physique-poupees` ensemble ; `physique-cuisson`
dès le pont. Les lots Rust se codent contre l'interface C actuelle ; les tests qui dépendent d'une
demande attendent qu'elle soit servie.

**Relecture et conformité** : chaque lot passe la relecture complète puis la conformité avant sa
fusion (DEC-078), et `tools/check.sh` (DEC-089).

### 14.1 Le graphe des lots

```text
demandes D-1…D-17 (dépôt Trillion3D-Physics) ──┐
physique-squelettes ───────────────────────────┴─► physique-pont-bibliotheque ──┬─► physique-filtrage-et-materiaux ──► physique-requetes ──► physique-evenements-et-capteurs ─┐
physique-banc-moteurs (chiffres) ──────────────────────────┘                    └─► physique-cuisson                                                     │
                                                                                                                                   physique-corps-et-pas ◄─┘
                                                                                                          ┌──────────────────────┼──────────────────────┐
                                                                                                          ▼                      ▼                      ▼
                                                                                           physique-rejeu-par-ilot     physique-personnages     physique-poupees
                                                                                                          └──────────────────────┼──────────────────────┘
                                                                                                                           physique-module
                                                                                                 ┌────────────┼─────────────┬──────────────┐
                                                                                                 ▼            ▼             ▼              ▼
                                                                                  physique-vehicules  physique-destruction  physique-editeur  physique-exemple-et-bancs  physique-cache
```

### 14.2 Ce que chaque lot doit lire avant d'écrire

Règle de DEC-260 : la consigne d'un lot nomme la spec, l'étude et le design du sujet.

| Lot | Spec et études | Parties de ce design |
|-----|----------------|----------------------|
| `physique-pont-bibliotheque` | spec flux F, J ; étude `004-…` §2.1, §2.7 ; le dépôt `../Trillion3D-Physics` (`README.md`, `AGENTS.md`, interface C) | 011 (§3.1, §3.3), 012, 015 (§3.12.12), 009 (§10) |
| `physique-filtrage-et-materiaux` | spec flux F point 4 ; étude `007-…` §5.3 | 014 (§3.10, §3.11) |
| `physique-requetes` | spec flux C ; étude `007-…` §5.1 | 013 |
| `physique-evenements-et-capteurs` | spec flux F points 5 et 6 ; étude `007-…` §5.2 | 014 (§3.9, §3.10) |
| `physique-corps-et-pas` | spec flux A, B, D, F ; étude `004-…` §2.2 à §2.5 | 011 (§3.4, §3.5), 012, 016 (§3.16.1, §3.17, §3.18) |
| `physique-rejeu-par-ilot` | spec flux E, J ; étude `004-…` §2.6 | 015 |
| `physique-personnages` | spec flux H ; étude `004-…` §2.9 | 016 (§3.13) |
| `physique-poupees` | spec flux G ; étude `005-…` §2.14 ; étude d'animation `007-…` (brevets) | 016 (§3.14) |
| `physique-module` | brief de P5 | 009 (§9), 012 (§3.7.1) |
| `physique-cuisson` | spec flux I | 017 (§3.19) |
| `physique-vehicules` | spec flux F point 13, flux K point 7 ; étude `004-…` §2.10 | 016 (§3.15) |
| `physique-destruction` | spec flux K point 7 ; étude `004-…` §2.11 | 016 (§3.16, §3.16.1) |
| `physique-cache` | spec flux K point 7 ; spec de 367 (régime `cached`) ; 019 §3.10 (codec) | 016 (§3.16.2) |
| `physique-editeur` | brief de P5 (« Dans l'éditeur ») | 009 (§9 « Dans l'éditeur ») |
| `physique-exemple-et-bancs` | brief de P5 (critères) | 018 (§12) |

### 14.3 Ce que chaque lot déclare en commandes et en réglages

| Lot | Commandes | Réglages |
|-----|-----------|----------|
| `physique-filtrage-et-materiaux` | `physics.channel.*`, `physics.profile.*`, `physics.filter.check`, `physics.material.*`, `physics.material_pair.*` | `physics.filter.profiles_max` |
| `physique-requetes` | `physics.query.run`, `physics.query.status` | défaut du budget de la famille `physics_queries` |
| `physique-evenements-et-capteurs` | `physics.contact.list` | `physics.events.*`, `physics.sensor_sweep.*` |
| `physique-corps-et-pas` | `physics.body.*`, `physics.force.add`, `physics.impulse.add`, `physics.shape.*`, `physics.constraint.*`, `physics.region.*`, `physics.island.list`, `physics.heightfield.set`, `physics.soft.*`, `physics.field.*` | `physics.gravity_mps2`, `physics.solver.*`, `physics.island.*`, `physics.degrade.order`, `physics.sleep.*`, `physics.ccd.*`, `physics.region.*`, `physics.capacity.*`, `physics.soft.*`, `physics.field.*` ; défaut du budget de la famille |
| `physique-rejeu-par-ilot` | `physics.resim.status`, `physics.state.export` | `physics.resim.*`, `physics.solver_state.max_bytes` |
| `physique-personnages` | `physics.character.*` | `physics.character.*` ; défaut du budget de la famille `physics_characters` |
| `physique-poupees` | `physics.ragdoll.*` | `physics.ragdoll.*` |
| `physique-module` | `physics.status` | catégories `debug.draw.physics_*` |
| `physique-cuisson` | — | `physics.cook.face_tables_default` |
| `physique-vehicules` | `vehicle.*` | `vehicle.*` (traduits en `VEHICLE_TUNE`) |
| `physique-destruction` | `destruction.*` | `destruction.*` ; défaut du budget de la famille `destruction_fracture` |
| `physique-cache` | `physics.cache.*` | `physics.cache.*` |

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.
