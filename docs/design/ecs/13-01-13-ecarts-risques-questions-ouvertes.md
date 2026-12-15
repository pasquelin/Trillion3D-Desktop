# ecs — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié
Index : [ecs.md](../ecs.md)

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures préparatoires (DEC-223, qui remplace l'ordre
de DEC-107 ; DEC-128, lue avec DEC-130, reste la règle du second tour). Chaque point qui attendait une
mesure porte ici **le défaut que le code prend en attendant**, **le banc qui tranchera** et **la règle
qui choisira** : sauf mention, DEC-103 et DEC-130, l'option plus rapide au-delà du bruit de la règle
commune l'emporte, sans seuil relatif, et dans le bruit le défaut reste. Chaque défaut est un réglage
déclaré, ou une forme cachée derrière une interface interne de la crate (DEC-105) : changer d'option
plus tard est un amendement qui change une valeur ou l'intérieur d'un module, jamais l'API ni le code
du jeu. Aucun nouveau banc n'est lancé avant la validation ; le second tour de `prep-ecs` est fusionné
(`cf32d12`) et attend la série de nuit.

**Points à trancher par la mesure**

| # | Point | Défaut pris en attendant | Banc qui tranche | Règle |
|---|-------|--------------------------|------------------|-------|
| TM-E1 | le rangement des données : le nôtre ou `hecs` (Q-ECS1) | **notre stockage**, codé par L3, derrière la porte interne de §10 (« La porte interne du stockage ») | second tour de `prep-ecs` (A1 à A5, A7, allocations de `hecs` en A4 et A5) | DEC-128 lue avec DEC-130 : `hecs` pris s'il est plus rapide au-delà du bruit sur une opération courante (A1, A2, A3, A7), quelle que soit la taille du gain, sauf combinaison qui garde les gains des deux ; ses gains sur la seule structure (A4, A5) par combinaison ; sinon le nôtre. Une bascule ne touche que `src/storage/**` (§10, porte interne) ; sous `hecs`, l'écriture d'une colonne passe à une tâche à la fois, ce que la règle compte |
| TM-E2 | taille des paquets (Q-ECS2) | `ecs.chunk.l1_fraction` = 0,5 | second tour, B1 | la fraction qu'aucune autre ne bat au-delà du bruit ; dans le bruit, 0,5 |
| TM-E3 | écriture par tranche suivie par défaut (Q-ECS3 (1)) | la tranche suivie (`write_tracked`) est la forme que donne une tranche sans déclaration ; la tranche brute (`write_all`) reste écrite et déclarée par l'auteur | second tour, B2 ; puis `bench/ecs-changement` (L9), qui mesure ce que la tranche suivie fait gagner en aval | la forme dont écrivain plus lecteur aval coûte le moins au-delà du bruit à 1 % et à 10 % ; dans le bruit, la tranche suivie ; en changer est une ligne de `src/query/**` (L4) |
| TM-E4 | forme des marques à quatre niveaux (Q-ECS4 à 1 %) | nos marques (type, colonne, bloc, ligne), dans `src/change/**` (L4) | second tour, A6 à 1 % | si le résumé par colonne d'une bibliothèque gagne au-delà du bruit, combinaison (un résumé de plus) avant tout changement ; dans le bruit, nos marques |
| TM-E5 | forme B et prise du magasin (Q-ECS10, T-ECS-1) | forme B, emprunt du magasin une fois par nœud (`ecs.borrow.per_task` = faux), forme par tâche en repli | second tour (Q-ECS10) ; `prep-ecs-contention` (banc pas écrit) ; banc « emprunts » de `bench/ordonnanceur` | une autre forme seulement si elle gagne au-delà du bruit ; valeur d'un réglage de build |
| TM-E6 | positions : une colonne `[f64; 3]` ou trois (Q-ECS7) | une colonne | second tour, partie C | DEC-130 ; si chacune gagne sur une boucle, la dérivation offre les deux, avec un défaut mesuré |
| TM-E7 | clé de cellule et son index (DEC-217, T-MON-1) | `CellKey` sur 64 bits (6/20/18/20), option `cell-key-128` ; index en table triée (§3.19, §3.22.1) | `prep-monde-cle` (fiche écrite, banc pas écrit) | DEC-217 : confirmée ou changée par amendement ; la table de hachage seulement si elle gagne la vitesse au-delà du bruit ; si elle la gagne au prix de plusieurs fois la mémoire, la question va au mainteneur |
| TM-E8 | les bancs de l'étude, B1 à B9, et `prep-grande-maquette` (fiches écrites, bancs pas écrits) | B1 : TM-E5 ; B2 : chemins par bloc des opérations en masse ; B3 : photo hybride, `ecs.rollback.block_copy_margin` = 1 ; B4 : `group_by` gardé, la phase par clé de groupe ou par colonne d'un octet au choix du module ; B5 : identité entre architectures (une vérification en CI) ; B6 : constat du code machine ; B7 : magasin de paires ; B8 : positions `f64` absolues ; B9 : témoin « `hecs` + nos marques », lu avec TM-E1 ; grande maquette : `GlobalPlacement` gardé pour toute racine | chaque banc nommé | les règles de `etude-p1-ecs.md` §7 lues avec DEC-130 : la forme en place reste, sauf gain au-delà du bruit ; B5 bloque sur un bit d'écart ; B8 et la grande maquette ne rouvrent la forme que par amendement |
| TM-E9 | les autres valeurs marquées `to_measure` ou « à mesurer » de §9, et les bancs annoncés (`bench/ecs-scaling`, `ecs-structure`, `ecs-changement`, `ecs-hierarchie`, `reflect`, `macros-expansion`, L9 ; `bench/ecs-instantane`, L11) | les valeurs écrites | les bancs nommés, après les lots | DEC-130 entre deux valeurs ; un budget absolu manqué est un défaut corrigé avant de rendre (DEC-080) |

**Défauts corrigés le même jour** :

| Défaut | Où | Correction |
|--------|----|------------|
| « aucun lot de code ne part avant » le second tour ; L3 « ne part qu'avec un stockage tranché » ; L3 attend « les réponses de `prep-monde-cle` » ; les bancs de l'étude « avant la porte » | §10, §12, §13, §14 | depuis DEC-223, chaque point a son défaut (ci-dessus) ; plus aucun lot n'attend un banc |
| aucune règle écrite ne bornait ce qu'une bascule vers `hecs` toucherait dans le code déjà écrit | §10 | la porte interne de `src/storage/**`, le bloc logique, les marques à nous, le code généré au-dessus de la porte ; test `public_api_names_no_storage_type` à L3 |

**Ce que les lots en attendent** : L3 écrit la porte interne (ses opérations, §10), la table des
entités et le graphe des archétypes au-dessus d'elle (`src/entity/**`, `src/registry/**`), le bloc
logique et le test
`public_api_names_no_storage_type` ; L4 à L8 n'atteignent le rangement que par la porte ; aucun lot
n'attend plus un banc. Si TM-E1 fait basculer le stockage après L3, l'amendement ne reprend que
`src/storage/**` et ses tests, et la clé `hecs` est écrite par
`core-L0b` (ou par un correctif de la même main, si `core-L0b` est déjà fusionné).

### Quatrième passe d'amendement (2026-11-19) : relecture de cohérence, ce qui a changé, et où

Source : la relecture de cohérence des designs soumis de P1, vérifiée dans le texte. Le design reste
`SOUMIS`.

| Écart | Où | Ce qui change | Test |
|-------|----|---------------|------|
| un pas jamais refermé sur une fin anticipée ou une faute (le monde resterait « dans un pas » et refuserait toute liaison) | §3.9, §4 | `World::abandon_step()` : appelé par le port de fin de `frame.md` sur une faute, sur le worker ; une pause se décide avant que le nœud 1 ouvre le pas | `abandoned_step_leaves_step_state` (L4) |
| forme du nœud S5 (« en parallèle avec `RunningModule::trim` ») | §4, §5, §13 ; L5 | un nœud parallèle par magasin (`trim_nodes`), puis le nœud exclusif de `frame.md` : `World::trim` pour le reste du monde, puis les modules l'un après l'autre | ceux de L5 et de `frame-L3` |
| qui installe quels graphes | §5 | S6 pour le graphe de pas (et de resimulation) ; le conducteur pour le graphe de service et pour les graphes d'une piste qui naît | — |
| ordre d'un pas sans lectures de la frontière ni phase `react` | §3.9 | l'ordre complet de `frame.md` §3.7, deux exclusifs au point d'application de `react` | — |
| `r1-essai` « sans allocation » | §3.9 | c'est C-2 qui prouve l'absence d'allocation, pas l'essai | — |
| `frame.service.budget` | §5 | `frame.service.budget_fraction` | — |
| contre-relecture : nœud 8 « son plan est nul et sauté » | §5, §13 | 8a et 8b rendent `Continue` sans rien à appliquer, les nœuds des magasins ont un plan nul (`frame.md` §3.7) | — |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-206 ; les familles T-AUD, T-UI, T-MON,
T-EFX et T-JEU de `docs/regles/03-techniques-de-pointe.md` ; les études `etude-audio.md`,
`etude-interface-jeu.md`, `etude-monde-ouvert.md`, `etude-effets-visuels.md`, `etude-code-de-jeu.md`.
P1 prévoit, il ne code pas les chantiers suivants.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| T-MON-1 : clé de cellule | §3.19, §3.22.1, §4, §8, §14 (L1, L3) | `CellKey` (niveau, x, y, z) sur 64 bits, 128 par l'option `cell-key-128`, sans conversion implicite ; genre `cell_key` ; une clé de groupe peut être une `CellKey` | `cell_key_*` (L3) ; `prep-monde-cle` |
| DEC-195, DEC-169, T-MON-5 : origine « cellule déterministe » | §3.8, §3.17.2, §3.22.2, §4, §8, §14 (L5, L10) | `BatchOrigin::Cell { cell, version }` à côté de `Service` et `World` : fonction pure de (empreinte, écart), entrée datée, coupée par comptes, rejouée sans monter le plancher ; la limite « pour P6 » tombe pour ce cas, celle de l'édition en direct reste | `cell_batch_*` (L5, L10), `rollback_refused_when_cell_unavailable` (L10) ; `rollback_never_crosses_a_service_batch` inchangé |
| DEC-192, T-UI-1, T-ECS-2, T-ECS-3 : interface retenue | §3.22.3, §4, §8, §12 | lien ordonné (`ordered`), aspects en composants, `World::changed_rows`, aucun type d'interface prédit, écrans en masse | `ordered_relation_keeps_sibling_order`, `changed_rows_reads_nothing_when_unchanged`, refus `ecs.ui_type_predicted` ; cas « arbre » de `prep-ecs-masse` |
| DEC-196, T-MON-7 : objets générés ; un seul générateur | §3.17.1, §3.20, §3.22.4, §4, §8 | identité = `generated_id(seed, cell, rule, index)`, les quatre mots de `t3dd_math::draw` sur les mêmes valeurs que le tirage de la génération, définie ici (`core.md` y renvoie) ; `Random` appelle `t3dd_math::draw`, aucun second générateur | `generated_id_same_any_machine` (L3) ; `counter_random_matches_fixture` (`core.md`) |
| T-EFX-2, T-EFX-25, T-NON-37, T-AUD-14 : effets et événements de présentation | §3.22.5, §4, §8 | effet = entité (type, graine, pas de naissance), aucune particule ; `#[event(presentation)]` à clé stable rejouée à l'identique | `presentation_event_same_key_after_resim` (L10) |
| DEC-203, T-JEU-3 à T-JEU-6 : code de jeu rechargé | §3.4, §3.17.2, §3.22.6, §4, §8, §9 | regel par nom stable ; champs `saved` en mémoire et migration de `scene.md` ; photo complète sous l'option `full-photo`, sans `rollback`, sa durée comparée à `frame.reload.snapshot_max_permille` (relative au pas) | `reload_same_layout_loses_no_entity` (L6), `full_photo_without_rollback_option` (L10) ; `prep-etat-recharge` (P7) |
| T-UI-9, T-UI-10 : clés de texte | §3.14, §4, §14 (L1) | genre `text_key` : une clé que la localisation résout ; `scene.md` refuse une chaîne littérale dans un tel champ | tests du lecteur (L1) ; `ui_screen_literal_text_refused` (`scene-L2`) |
| DEC-207, DEC-209, `etude-editeur.md` §5 : éditeur | §3.22.7, §14 (L2, L3) | attributs `editor(multi_edit, order, group, category)` ; `export_catalog` hors processus ; plusieurs mondes d'aperçu sans partage d'identités ; `rpds` et `imbl` refusés | `editor_attributes_in_descriptor`, `exported_catalog_*` (L2), `preview_worlds_share_nothing` (L3) |
| DEC-215, T-WEB-3, T-WEB-6 : les deux chemins de l'export web | §3.22.8, §14 (L3, L5), Export web | colonnes et arènes réutilisées sous le budget mémoire par classe d'appareil de `core.md` ; `World::trim` garde la réserve là où la mémoire ne se rend pas ; invariance à zéro worker ; rien pour un jeu natif | `trim_keeps_reserve_when_memory_never_shrinks` (L3), `same_world_zero_workers` (L5) |
| commandes réservées du monde ouvert | §9 | sous-domaines `world.cell`, `world.source`, `world.layer`, `world.seed`, `world.delta` cédés au module `world` de P6 (`commandes.md` §3.18.1) | `reserved_subdomain_refused` (`commandes-L1`) |

**Coût éteint, en un mot.** Un jeu solo livré sans monde ouvert, sans interface retenue, sans effets
et sans rechargeur : un type `CellKey` de 8 octets, une variante d'énumération, un attribut de lien
non pris, aucune option compilée (`cell-key-128`, `full-photo`, `rollback` éteintes).

### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-144, DEC-145, DEC-148, DEC-150 à DEC-152,
DEC-154, DEC-172, DEC-174, DEC-176, DEC-180, DEC-181 ; les lignes T-ECS-1 à T-ECS-10, T-PIL-5,
T-PIL-8, T-IO-3, T-IA-8 de `docs/regles/03-techniques-de-pointe.md` ; les parties « P1 » des
études `etude-p1-ecs.md`, `etude-debug.md`, `etude-usages-hors-jeu.md`, `etude-animation.md`,
`etude-pnj-navigation.md`, `etude-physique.md`, `etude-assets-streaming.md` ; la remarque R-b de
la dernière relecture. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-151, T-ECS-2 : liens entre entités | §1, §3.14, §3.18 (nouvelle), §4, §9, §12 | magasin de paires hors archétype, index inverse, nettoyage au point d'application dans l'ordre du nom stable, règle déclarée et réglable ; commandes `entity.relation.*` | `relation_*` ; B7 `prep-ecs-relations` |
| DEC-151, T-ECS-3 : opérations en masse | §3.19, §4, §9, §12 | un enregistrement déplié dans l'ordre de la requête, chemins par bloc ; forme par filtre de `entity.destroy`, `component.add`, `component.remove` | `bulk_*` ; B2 `prep-ecs-masse` |
| DEC-151, T-ECS-4 : groupes par clé | §3.19, §4, §12 | `group_key`, une suite de blocs par clé, `Query::groups` et `Query::group`, `regroup` différé ; l'ordre reste indépendant des blocs | `group_*`, `regroup_same_any_machine` ; B4 `prep-ecs-groupes` |
| DEC-151, T-ECS-8 : `World::extract` | §3.19, §4, §9, §12 | sortie en `CreationBatch`, identités gardées, références remplacées, pendantes et types absents comptés ; `entity.move` (verbe `move` ajouté à `commandes.md` §9.3) | `extract_*` ; `bench/ecs-structure` |
| T-ECS-1 : contention | §3.6, §3.9, §3.21, §9 | version de type lue avant d'être écrite ; emprunt du magasin une fois par nœud par défaut, la forme par tâche en repli (`ecs.borrow.per_task`) | `node_borrow_released_at_finish` ; B1 `prep-ecs-contention` |
| T-ECS-5 : photo par bloc ou par ligne ; photo complète (`etude-physique.md`, `etude-debug.md`) | §3.17.2, §4, §9, §12 | entrées de bloc au-delà d'une part étalonnée ; `capture_full` et `restore_full`, mêmes handles ; commandes `world.rollback.photo.*` | `photo_forms_agree`, `full_photo_*` ; B3 `prep-ecs-photo-grain`, `bench/ecs-instantane` |
| T-ECS-6, DEC-154 : déterminisme entre architectures | §3.20, §3.21, §8, §12 | maths de `t3dd_math` seules dans les systèmes prédits et répliqués, appels de la plateforme refusés par la dérivation ; test de CI sur trois cibles | test de compilation refusée ; B5 `prep-ecs-xarch` (bloquant) |
| T-ECS-7, DEC-154 : SIMD par plateforme | §3.21, §8 | niveau x86-64-v3 livré par le build (`workspace.md`, `core.md`), sans `unsafe` ici | B6 `prep-ecs-simd` (constat du code machine) |
| T-ECS-9 : trois astuces avant `hecs` | §8, §12 | inscrites au second tour de `prep-ecs`, avec le témoin « `hecs` + nos marques » | B9 `prep-ecs-classique` ; second tour de `prep-ecs` |
| T-ECS-10 : contrat de la réflexion | §3.14, §12 | les consommateurs ne lisent que les descripteurs | `handwritten_desc_passes_reader_tests`, `derived_desc_equals_handwritten` |
| R-b : entrée de journal sous l'option dans un lot du socle | §3.8, §4 | l'origine d'un lot passe par l'observateur de structure (`AppliedFrom`) ; L5 n'a plus de code d'option ; L10 inscrit l'observateur qui garde l'entrée | `batch_origin_reaches_observer` (L5), `rollback_never_crosses_a_service_batch` (L10) |
| DEC-145, T-IO-3 : identité d'asset indépendante du chemin | §2 (EX-9, Q-9), §3.3, §3.14, §4 | `AssetId(u128)` (128 bits aléatoires, défini dans `t3dd_base` par `core.md`, réexporté par `identity`), `AssetRef` (genre `asset_ref`, ce que le document écrit), `AssetHandle` (poignée de session, P4) | tests de la réflexion (L1) ; collision et index : P4 |
| DEC-181 : couleurs, unités, temps | §3.14, §4 | `color_space` exigé sur un champ de couleur ; unités photométriques ; genres `rate` et `timecode` (types de `core.md`) | tests de compilation refusée (L2) ; tests du lecteur (L1) |
| DEC-181 : un monde ne tient pas tout un document ; vues multiples | §3.20, §12 | règle de la projection partielle ; contrat d'extraction par vue ; un levier derrière le banc | B3 `prep-grande-maquette` |
| DEC-180 : deux classes d'état d'animation | §3.14, §3.20, §4, §12 | classe A : colonne compacte `predicted`, temps en entiers ; classe B : `cosmetic`, hors photo ; refus à la compilation du graphe | `cosmetic_never_reaches_predicted` ; B5 pour la classe A |
| DEC-172, T-IA-8 : PNJ | §3.12, §3.19, §3.20 | pas d'entités attachées à un PNJ de foule ; colonnes de largeur fixe ; foule ambiante non prédite ; un seul index de cases (les groupes d'un composant de case de P6) | `bench/pnj-photo` (P6d) ; `bench/ecs-instantane` |
| DEC-174, DEC-176 : physique | §2 (EX-24), §3.20 | corps actifs prédits, cas à 100 % par blocs, photo complète ; copies `f32` locales à la cellule | `full_photo_after_full_change` |
| DEC-144 : débogage | §3.6, §3.14 | observateurs qui ne changent rien ; attribut d'affichage de l'inspecteur | `observer_changes_nothing` |
| DEC-152, T-PIL-5, T-PIL-8 | §9 | textes des valeurs réfléchies marqués `untrusted` ; entiers de 64 bits en texte au-delà de 2⁵³ | tests de `commandes.md` |
| DEC-142, DEC-148 : chemins par plateforme | §3.21 (nouvelle) | table capacité, chemin, repli, état | — (chaque ligne nomme le sien) |
| techniques et état de l'art | §8 | lignes T-ECS-1 à T-ECS-10, T-PIL-5, T-PIL-8, T-IO-3, T-IA-8 ; sept lignes d'état de l'art | — |
| plage des positions | §3.12 | **vérifiée, rien à changer** : ±2⁴² unités (4,4·10¹² de part et d'autre de l'origine), pas d'au plus 2⁻¹⁰ ; au-delà de 2⁴³ le pas passe à 2⁻⁹, ce que le design ne promet pas | test d'exactitude à 2⁴² |
| accord avec `frame.md` (seconde passe), §3.16 point 9 : familles de systèmes à cadence et à budget | §3.9, §4, §14 (L6, L10) | champ `family` de la déclaration, attribut `#[system(family = …)]`, refusé sur un système exclusif ; méthode `gate` de `SystemNeed`, lue une fois par le plan ; quota relevé posé par `frame.md` (`StepQuota`) ; curseur dans une ressource du module, prédite si la famille l'est ; phase par clé de groupe ou par colonne d'un octet | `family_gate_plans_zero`, `family_on_exclusive_refused`, `family_rows_same_any_chunk_size` (L6), `family_cursor_rolls_back_with_world` (L10) ; côté `frame.md` : `family_quota_is_recorded_and_replayed` |
| accord avec `frame.md` fini : `FamilyCadence::SubSteps(n)`, `SystemFamily.name` en `NameKey` | §3.9, §4, §8 (T-PHY-2), §12, §14 (L6) | l'exemple de physique gardé et aligné : n passages par pas, chacun sur `dt / n`, n réglage du module relevé quand il change, changements de structure appliqués une fois dans l'ordre des passages ; le nom de famille suit la grammaire de `NameKey` (1 à 31 octets, `base.name_key_invalid`), le doublon est refusé par `frame.md` (`frame.family_duplicate`) ; `ecs.family_name_invalid` retiré | `family_substeps_run_n_times` (`frame-L3`) ; `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order` (L6) |
| accord avec `frame.md` : contrat de vue | §3.20 | une lecture du monde par pas pour N vues, aucune API du monde ne prend une vue ; ce que compte le test vient du plan des nœuds de publication | `publish_reads_world_once_for_n_views` (`frame-L4`) |
| accord avec `core.md` (seconde passe) : `AssetId(u128)` dans `t3dd_base` | §3.3, §4, §8, §14 (L3) | `AssetId` n'est plus défini ici : `t3dd_ecs::identity` le réexporte ; forme textuelle de 32 chiffres hexadécimaux minuscules ; `AssetRef` et `AssetHandle` restent ici | `asset_id_text_roundtrip` (`core-L1`) ; tests de la réflexion (L1) |

**Ce qui n'est pas repris, et pourquoi.** L'« ordre faible » entre systèmes que l'étude propose
pour L6 (`before_weak`, Bevy 0.20) n'est inscrit dans aucune ligne retenue de
`03-techniques-de-pointe.md` : il n'entre pas, et l'ordonnancement selon les conflits reste
celui de `ordonnanceur.md`. Le témoin « bit sale qui remonte » de Bevy dans `bench/ecs-hierarchie`
(étude, L7) est ajouté aux charges du banc par L9, sans changer la règle de §3.12.

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md`, l'étude
`docs/references/etude-multijoueur.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| deux étages | la **forme** (socle, toujours là, sans coût) et la **mécanique** (option `rollback`, tout son code au seul lot L10 ; option `replication`, une constante lue à l'inscription des types) | §1, §3.2, §3.17 (nouvelle) |
| marques imposées | `replicated` n'impose les marques de ligne qu'avec l'option `replication` ; `predicted` les impose avec l'option `rollback` ; un jeu solo ne les paie pas | §3.2, §3.6, §3.17, §14 (L4) |
| prédiction déclarée | `#[component(predicted)]` (`Copy`, dense, par ligne), `#[resource(predicted)]` (`Copy` ou `RollbackCopy` : capacité fixe, copie sans allocation), `#[system(predicted)]`, commutateur `Predicted` | §3.13, §3.17, §4 |
| photo des seules entités suivies (quatrième et cinquième relectures) | la photo, le cimetière et le retour ne touchent que les entités suivies selon la portée, exactement ce que la rafale rejoue ; test `resim_on_unmarked_world_is_identity` ; marqueur de `replication` lu sous son option | §3.17.2, §12, §14 (L3, L10) |
| bornes des lots du jeu (onzième relecture) | seconde borne en octets (`ecs.apply.world_batch_bytes_per_step`, la plus petite s'applique) ; durée surveillée sans changer la coupe ; entrée de journal sous l'option `rollback` ; limite écrite : une partie éditée en direct ne se rembobine pas avant sa dernière édition | §3.8, §3.17.2, §9, §12, §14 (L5, L9) |
| coupe des lots du jeu (dixième relecture) | un lot `World` se coupe par un compte (`ecs.apply.world_batch_rows_per_step`, `simulation`, jamais d'après la machine), un lot `Service` au budget d'horloge ; origine écrite une fois par application ; `owner` est un `ModuleName` de l'annuaire ; l'étape (e) du nœud 1 applique des lots `Service` | §3.8, §4, §9, §12, §14 (L5) |
| origine des lots et systèmes dérivés (neuvième relecture) | `BatchOrigin` (`World`, `Service { owner }`) marqué par qui applique, gardé par le journal ; seul `Service` fait monter le plancher ; un lot `World` s'applique entier dans un monde qui prédit et se rejoue ; `#[system(predicted, derived)]`, jamais de filtre d'entités (la propagation) ; **limite pour P6** : un monde ouvert qui charge ses cellules par S4 fait monter le plancher à chaque cellule, et le rembobiner demande le chargement daté (DEC-169), à concevoir avec P6 et P9 | §3.8, §3.17.1, §3.17.2, §4, §12, §14 (L5, L6, L7, L10) |
| position monde et chargements (huitième relecture) | `GlobalPlacement` `predicted`, propagation prédite (L7) ; jamais de retour avant un lot de création (`ecs.rollback_before_load`) ; ce que la règle 1 demande à P5 | §3.17.2, §4, §14 (L7, L10, L11) |
| contrôle des enregistrements (septième relecture) | troisième point d'accroche générique à L5 (`RecordCheck`), lu une fois par application, origine donnée par la voie ; branché par L10 en portée `all` ; `Placement` et `ParentLink` `predicted` (L7) ; démonstration rembobinable (L8) | §3.8, §3.17.1, §4, §14 |
| portée du retour | `all` (toute entité qui porte un type `predicted` ou née d'un système `predicted`, sans bit, défaut d'une autorité locale ; règle sur les descripteurs, vérifiée à l'activation et à chaque compilation ; écrivain structurel qui dit ce qu'il touche) ou `marked` (P9) ; coûts et banc pour chaque portée ; commutateur basculé dans la fenêtre : posé, l'état de la veille est rangé ; retiré, l'entité reste suivie jusqu'au plancher | §3.17.2, §4, §12, §14 (L10) |
| filtre des entités prédites | dans le graphe de resimulation en portée `marked`, dans le graphe du pas seulement d'un monde en `remote` : rendre une piste `predicting` ne change pas le jeu | §3.17.1, §14 (L6) |
| autorité (DEC-136, point 4) | `ecs.authority.check` par monde, posé par `World::set_authority_check` (L5) : en `remote`, un système d'autorité n'est pas dans le graphe, la structure et les écritures différées visant une entité d'une autre machine sont refusées au nœud de plan, et les écritures d'un gestionnaire de commande de jeu par l'accès au monde de `PlayCtx` (L8) ; en `off`, une lecture de booléen ; la ligne EX-23 du §3.13 corrigée | §3.13, §3.17, §4, §9, §12 |
| photo et retour | ombre par colonne prédite, nœud de photo par magasin prédit, segments par pas, cimetière, index gelés jusqu'au plancher, `World::rollback_to` ; une entité défaite ne réutilise jamais son handle ; une ligne remise est une écriture ; l'horloge et la file datée sont ramenées par `frame.md` | §3.17, §4, §9, §11 |
| points d'accroche génériques | `require_log_window` (L4), puits des lignes retirées et retenue d'un index (L5), contrôle des enregistrements au nœud de plan (`RecordCheck`, L5, origine d'un enregistrement donnée par sa voie) : la mécanique s'y branche sans que le socle la connaisse, sans boucle entre les lots | §3.17, §4, §14 |
| empreintes par composant | rangées par nom stable et par identité, NaN ramenés à un motif | §3.17, §4, §9 |
| aléa dans le monde | `WorldSeed` (ressource prédite) et `Random`, fonction à compteur sans état | §3.17, §4, §8, §11 |
| plusieurs mondes | contrat écrit et testé, aucune `static` mutable | §3.17, §12 |
| joueurs | `PlayersResource` (table de `commandes.md` §3.16), par monde, au lot L5 | §3.17, §4 |
| compensation de latence | P9 réutilisera les nœuds de photo sur les types spatiaux d'un monde qui fait foi, plus une vue « à l'instant T » | §3.17 |
| réglages | `ecs.rollback.window_ticks` dérivé de `command.play.max_lead_ms` (un seul réglage, borne 4 096) ; `ecs.rollback.max_bytes` global, partagé ; `ecs.authority.check` | §9 |
| preuves | neuf tests et le banc annoncé `bench/ecs-instantane` | §7 (D12, D16), §12 |
| état de l'art, techniques, export | GGRS, Photon Quantum 3, Unity Netcode for Entities, générateurs à compteur ; `T-NET-1` ; export web | §8 |
| lots | `ecs-L3`, `L4`, `L5`, `L6`, `L8` complétés (sans code d'option) ; **deux lots neufs** : `ecs-L10` (la mécanique sous l'option `rollback`) et `ecs-L11` (banc `bench/ecs-instantane`) | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Réponses aux cinq questions ci-dessous (« Questions pour le mainteneur »), et DEC-116 (cadence
d'un nouveau jeu). Les résultats de `prep-ecs`, mesurés ensuite (2026-11-18), sont la dernière
ligne de la table.

| Réponse | Ce qui a changé | Sections touchées |
|---------|-----------------|-------------------|
| Q1 (DEC-108) : notre ECS en Rust sûr, si le banc confirme sa vitesse | rien : c'était le conseil | — |
| Q2 (DEC-108) : positions en double précision partout | rien : c'était le conseil | — |
| Q3 (DEC-108) : suivi objet par objet par défaut, si son coût reste sous 10 % à l'écriture | rien : c'était le conseil (Q-ECS3) | — |
| Q4 (DEC-114) : au-delà de 10 % sur une opération chaude, le seul stockage est pris à une bibliothèque éprouvée | règle de décision du banc ; candidates pour le seul stockage, ce que la bascule toucherait ; alternatives ; risques ; lots | §3.1, §10 (« Rapide », « Si le seul stockage bascule », « Réversible », « Frontières non Rust »), §11, §12 (Q-ECS1), §13 (risques), §14 |
| Q4, **lectures de l'architecte, confirmées par le mainteneur le 2026-11-18 (DEC-128)** (DEC-114 ne les disait pas) | (a) la même bascule au-delà de 25 % sur un changement de structure ; (b) si aucune candidate admissible ne fait mieux que notre témoin optimisé, notre stockage reste et l'écart est publié ; (c) un tour d'optimisation et une seconde mesure avant la bascule, puis la candidate admissible la plus rapide sur l'opération en cause, si elle n'est pas plus lente de plus de 10 % sur les autres | §10 (« Rapide », « Si le seul stockage bascule »), §12 (Q-ECS1), §13 (risques) ; `docs/plan/P1-bancs-preparatoires/ecs.md` (Q-ECS1) |
| Q5 (DEC-115) : possession partagée d'infrastructure admise à trois conditions ; règle amendée | plus d'écart à la règle ; la part de stockage cite la règle | §3.9 (« La part de stockage »), §7 (D1) |
| `docs/plan/P1-lots.md` §4 (points 2, 7, 9, 13, 18, 19), décisions de l'agent qui conduit le chantier | dépendances nommées par lot (`core-L*`, `ordonnanceur-L3`, `reglages-L1`, `reglages-L4`, `commandes-L1`, `L2`, `core-L7`) ; `ecs-L5` dépend de `commandes-L1` ; `ecs-L8` de `reglages-L4` et de `core-L7`, propriétaire de l'exemple, qui crée la coquille `world_demo/` ; `ecs-L3` déclare dans le manifeste toutes les dépendances de L4 à L8 et dépend de `core-L5` ; clés de `[workspace.dependencies]` écrites par `core-L0` et `core-L0b` seulement (l'inscription I1 par l'agent qui conduit tombe), L2 et L3 attendent `core-L0b` ; renvoi faux aux « `lib.rs` vides du lot L0 de `core.md` » retiré | §14, §3.9 (forme B, bibliothèque), §13 (réponses à `ordonnanceur.md`, point 8) |
| Lecture de conformité courte, point 9 (crates neuves de P1) | la ligne d'`ecs-L3` dit que les six crates neuves de P1 sont attendues par leur lot ; vérifié : le manifeste n'en nomme que deux, `t3dd_collections` (`core-L4`, par L1) et `t3dd_journal` (`core-L5`, déjà dépendance de L3) | §14 (L3) |
| DEC-116 : un nouveau jeu avance 120 fois par seconde | exemple du budget de chargement recalculé à 120 ; `ecs.log.retained_ticks` (`auto`) vaut 32 pas à 120 au lieu de 16 à 60, la même durée (environ 267 ms) ; le plafond `ecs.log.max_bytes` n'est pas atteint plus souvent si les changements suivent le temps, deux fois plus tôt s'ils sont les mêmes à chaque pas (`bench/ecs-structure` le dépassait déjà à 60) ; aucune règle ne change (budgets en fraction du pas, rétention en pas) | §9 (`ecs.apply.batch_budget_fraction`, `ecs.log.retained_ticks`, réglages retirés) |
| **Résultats de `prep-ecs`** (`bench/resultats/P1/prep-ecs.json`, commit `4979a19`, Rust 1.100.0, 2026-11-18, machine pas au repos ; règles de la demande appliquées) | **Q-ECS1** : notre témoin est hors du seuil de DEC-114, au-delà du bruit (lecture par handle 1,85 à 2,37 fois `hecs`, parcours à 4 000 000 d'entités 1,6 à 1,8 fois) : DEC-114 s'applique, `hecs` est la candidate ; le tour d'optimisation et la seconde mesure avant la bascule, décidés ensuite (question 6 (a), DEC-128) ; la pose de la classe en A7 est gardée dans le verdict (dans le bruit, sans effet) ; **Q-ECS3** : `ecs.change.default_tracking = chunks`, marques de ligne d'office pour les types répliqués, spatiaux et `authored` ; **Q-ECS7** : positions `f64` en une colonne ; **Q-ECS8** : budget de dérivation = `serde`, 11,1 ms par type ; **Q-ECS11** : `ReduceInOrder` par paires, niveau par niveau, identique au bit près et 7 fois plus rapide qu'une somme en suite ; **Q-ECS5, Q-ECS6** : rien ne change pour `ordonnanceur.md` ; **Q-ECS4** à 0 % : 0,77 ns pour 10⁶ entités ; **Q-ECS9** publié ; **dans le bruit, défaut écrit gardé** (question 7) : fraction ½ (Q-ECS2), tranche suivie (Q-ECS3 (1)), forme des marques à 1 % (Q-ECS4), forme B (Q-ECS10) ; deux questions nouvelles au mainteneur (6 et 7), répondues (a) le 2026-11-18 (DEC-128, ligne suivante) ; demandes à `frame.md` et `ordonnanceur.md` ci-dessous | en-tête, §1, §2 (Q-12, EX-24, Q-16), §3.4, §3.5, §3.6, §3.8, §3.9, §3.11, §3.12, §6.1, §6.6, §7, §8, §9, §10, §11, §12 (« Résultats »), §13, §14 ; `docs/plan/P1-bancs-preparatoires/ecs.md` |
| **Réponses du mainteneur aux questions 6 et 7 (2026-11-18, DEC-128)** | conseil suivi, (a) et (a) : un second tour de `prep-ecs` après correction de la maquette, puis `hecs` si l'écart reste au-delà de 10 % sur une opération courante ou de 25 % sur un changement de structure, sinon le nôtre ; les quatre points dans le bruit gardés et remesurés ; lectures (a), (b), (c) de Q-ECS1 confirmées ; consigne du second tour écrite dans la demande ; le design attend ce second tour pour être représenté (DEC-107) | en-tête, §3.1, §3.5, §10 (« Rapide »), §11, §12 (« Résultats », second tour), §13 (questions 6 et 7, risques, ce qui attend), §14 ; `docs/plan/P1-bancs-preparatoires/ecs.md` (« Second tour (DEC-128) ») |
| **DEC-130 (2026-11-18) : tout gain lisible compte, plus de seuil de 10 % ni de 25 %** | DEC-114 et DEC-128 relus : `hecs` est pris s'il est plus rapide au-delà du bruit sur une opération courante, quelle que soit la taille du gain, sauf si une combinaison garde les gains des deux ; la lecture (a) perd son seuil de 25 %, les gains sur la structure se traitent par combinaison ; au premier tour, T1 est derrière au-delà du bruit sur 10 lignes courantes (6 sous l'ancienne lecture), devant sur aucune ; les seuils relatifs des autres règles (5 %, 10 %, 90 %, 1,3 fois, 1 %, 1,5 fois) retirés et chaque règle relue (§12, « Ces règles, lues avec DEC-130 ») ; Q-ECS7 rouvert (trois colonnes gagnent la distance à 65 536, au-delà du bruit) et remesuré au second tour ; la vérification de `bench/ecs-hierarchie` lue sans marge ; budgets absolus gardés (1 µs à 0 %, budget de `serde`, C-1, C-2, C-4) ; deux risques (§13) | §3.1, §3.5, §3.9, §3.12, §9, §10 (« Rapide », lectures (a), (b), (c)), §11, §12 (règles, résultats, second tour), §13 (réponses, risques, question 6), §14 ; `docs/plan/P1-bancs-preparatoires/ecs.md` (« Second tour (DEC-128) ») |

### Demandes nées de `prep-ecs` aux autres designs

| À | Demande | Pourquoi |
|---|---------|----------|
| `frame.md` (§3.9, extraction) | déclarer `tracking = rows` sur les types qu'il filtre ligne par ligne par `AnyRowsChanged` et qui ne sont ni répliqués, ni spatiaux, ni `authored` au sens du §3.6 (`LatePresented`, `CpuInterpolated`) ; `GlobalPlacement` est suivi par ligne d'office | `ecs.change.default_tracking` vaut `chunks` (Q-ECS3, partie 2) : sans déclaration, son filtre verrait tout le bloc changé |
| `ordonnanceur.md` (§3.7, §9, §12) | information, rien à changer : `task.min_blocks_per_batch` garde 1 (Q-ECS5 : 8 blocs à 16 Kio, 1 à 256 Kio, dans le bruit) ; plages contiguës (Q-ECS6 : entrelacement 0,87 à 1,15 fois, dans le bruit) ; emprunts de la forme B dans le bruit, seuil de 1 % à vérifier sur son banc « emprunts » sur une machine calme (Q-ECS10) | les questions Q-ECS5, Q-ECS6 et Q-ECS10 sont des informations pour lui |

### Seconde passe (2026-11-17) : ce qui a changé, et où

Après la relecture de l'agent qui conduit le chantier, DEC-105 et la lecture des brouillons
de `ordonnanceur.md`, `frame.md` et `reglages.md`.

| Point | Ce qui a changé | Où |
|-------|-----------------|-----|
| A1 taille de bloc | `auto` : une fraction du cache L1 de données des cœurs de frame, lu sur la machine ; la mesure tranche la fraction | §3.5, §9 |
| A2 invariance | la clé d'ordre porte sur le rang de bloc et la ligne dans le bloc, jamais sur le lot ni le worker, et l'ordre qu'elle donne ne dépend pas de la taille des blocs ; les handles des entités créées sont donnés à l'application ; somme de flottants par paires alignées sur les rangs de ligne ; test à deux tailles de bloc, 1, 2, 3, 8, 64 participants et dix graines de mélange | §3.3, §3.8, §3.16, §12 |
| A3 cadence supposée | budget de chargement en fraction du pas ; rétention du journal en pas | §3.8, §3.6, §9 |
| A4 machine de mesure | règles pour N workers et une très petite ou très grosse machine ; page d'index qui suit la page mémoire | §6.4, §3.5, §9 |
| A5 un seul découpage | l'ordonnanceur découpe ; deux réglages du monde retirés | §3.7, §9 |
| B1 sections exclusives | nœuds exclusifs dans le graphe du pas (R1) ; tampons dans le monde ; ce qui reste au conducteur ; sans ordonnanceur | §3.8, §3.9, §5, §4 |
| B2 boucle vectorisée | tranches suivies (comparaison et sélection sans branche), suites allumées sous `Enabled<T>` ; tranche brute seulement déclarée | §3.6, §3.7, §12, Q-ECS3 |
| B3 coût d'un pas immobile | une version par type, lue d'abord ; budget revu | §3.6, §6.5 |
| B4 propagation | table de hiérarchie en ordre de parcours ; deux formes au seuil mesuré ; banc annoncé | §3.12, §12 |
| B5 cisaillement | placement global affine | §3.12, §4 |
| B6 clés de type | locales au processus ; empreintes par noms stables | §3.4, §3.13, §3.16 |
| B7 une seule dérivation | formats `serde` pilotés par la réflexion, proposés aux trois designs | §3.14 |
| B8 `Structural` | précisé | §3.9 |
| B9 l'auteur d'un jeu | paramètres en vrais types ; alias, fonctions auxiliaires, regroupements, erreurs, test d'un système seul | §3.9, §4, §6.6 |
| Accord avec `ordonnanceur.md` (`7a8bf74`) : possession partagée | tenue par le nœud, prise à la liaison du graphe (temps 2 de `ordonnanceur.md` §3.7) ; `TaskContext::input()` disparaît ; nœud exclusif et `run_graph_owned` fournis | §3.8, §3.9, §13 |
| … : découpage | l'ordonnanceur seul ; aucune taille minimale de lot connue du monde ; le plan peut donner le nombre de lignes occupées | §3.7, §3.9 |
| … : ordre des changements différés | rang de bloc, jamais rang de lot ; voies par participant, sortie rangée par bloc lue dans l'ordre, sans tri ni fusion | §3.8, §6.1, §11 |
| … : `WorkerLocal` et `BlockOutput` | le contrat entre dans la documentation ; ce que chaque nœud du socle utilise ; somme de flottants par arbre aligné sur les rangs de ligne, `REDUCTION_ROWS` retirée | §3.8, §3.9, §3.12, §9, §11 |
| … : même worker, groupes de cache | promesse retirée ; conçue pour Linux et Windows seulement, par `task.range_affinity` | §3.5, §6.4 |
| … : `NodeRank`, `shuffle_seed`, `atomic_refcell` par son L0 | acceptés | §3.6, §12, §14 |
| `commandes.md` (`1125d30`) et `core.md` (`428e254`) | valeur de départ d'un type d'argument et `field_mut` par rang donnés ; graine réfléchie unique dans `t3dd_reflect` ; acceptations de `core.md` notées, `Mat3` encore attendu | §3.14, §13 |
| Tour d'accord final : graphe du pas | phases `boundary`, `simulate`, `react`, `publish` ; propagation en `react` ; fabrique des nœuds d'application par point | §5, §3.12 |
| … : « le pas a-t-il écrit ? » | `World::written_in`, en O(types écrits), sans compteur partagé ; version de type écrite seulement si une ligne a changé ; `change_counter` et le compte de lignes marquées par bloc retirés | §3.6, §4, §5 |
| … : commandes des systèmes | `DeferredWriter::send` (le paramètre `Deferred` est renommé), même clé ; `drain_sent_commands` au nœud 1 du pas suivant ; commande interdite refusée à la compilation | §3.8, §4 |
| … : un seul lecteur de valeurs | `ReflectReader` à événements dans `t3dd_reflect`, adaptateurs `serde` en option ; alias de variantes | §3.14, §4 |
| … : `scene.md` | colonne détachée, `CreationBatch` à sections, handles réservés et groupes, `EntityHandle::DANGLING`, `ObjectLink`, index qui refuse, préfixe de module vérifié ; réservation en bloc dans un nœud exclusif | §3.3, §3.4, §3.8, §3.15, §13 |
| … : réglages | `SettingsPublisher` implémenté par le monde, étape 1c ; colonne « Machine » dans la table ; `ecs.log.retained_ticks` en pas | §3.1, §3.10, §9 |
| … : `WorldAccess` | accès aux ressources par fermeture, pas par référence nue (raison écrite) | §3.16, §13 |
| … : cisaillement publié | décomposition la plus proche et bit « cisaillé » en P1 ; forme matrice au rendu (P3) | §3.12 |
| Relecture de conformité : événements pilotables (B1) | `world.event.list`, `world.event.read`, `world.event.add` ; compteurs dans `world.status` ; sujet `world.identity_refused` | §3.10, §9 |
| … : possession partagée (M1) | `StorageShare` opaque sans `Clone`, prise hors d'un pas seulement, comptée ; `World::cells` retiré ; ligne D1 corrigée ; question 5 | §3.9, §4, §7, §13 |
| … : lots (M2) | identités et empreintes à L3 ; observateur de structure pour la table de hiérarchie ; lots en suite ; tests et coquilles attribués | §14 |
| … : journal (M3) | un segment par pas, jamais coupé dans un pas ; `ecs.log.max_bytes` dérivé de la mémoire permise ; `retained_ticks` = 2 × `max_backlog_ticks` ; provenances | §3.6, §6, §9 |
| … : valeurs supposées (M4) | `parallel_min_moves` retiré (l'ordonnanceur décide sur `WorkPlan`) ; propagation choisie par coûts étalonnés au démarrage ; repli de cache en constante nommée | §3.5, §3.8, §3.12, §9 |
| … : noms | identifiants repris d'une autre bibliothèque renommés (table ci-dessous) ; « (Actor) » retiré | partout |
| … : mineurs | tests nommés ; C-10 au plan de mesures ; question 4 selon DEC-083 et DEC-086 ; `serde` à l'exécution ; `syn` avec `full` ; alignement par `CacheAligned` ; tailles recalculées ; contradictions levées ; `reserve_entities` sur une tranche fournie ; `shipyard` aux alternatives ; commutateur qui marque la ligne | §3.3, §3.5, §3.6, §3.10, §10, §11, §12, §13 |
| Tour de clôture | `WorldRead` et `WorldAccess` par `World`, `StorageReadView`, `BoundaryReadsResource` ; règle d'étalement de l'ordonnanceur pour les nœuds de magasin ; étalonnage de la propagation sur des workers de frame ; `World::trim` au nœud S5 avec `ResourceDecl::trim` ; lot de service au lieu du « point de service du conducteur » | §3.8, §3.12, §3.16, §4, §5, §13 |

**Noms à nous** (relecture de conformité, tranché par l'agent qui conduit le chantier : un terme
générique du métier reste permis — `World`, `Entity`, `Component`, `Resource`, `Query`,
`System`, `With`, `Without`, `Reflect` au sens de « réflexion » ; une tournure propre à une
autre bibliothèque ne l'est pas). Les autres designs qui citent l'ancien nom s'alignent :

| Ancien nom | Nouveau nom | Pourquoi |
|------------|-------------|----------|
| `EntityRef` | `EntityHandle` | `EntityRef` est un type de `bevy_ecs` (une vue en lecture d'une entité), autre chose que notre handle |
| `ChildOf` | `ParentLink` | composant de hiérarchie de `bevy_ecs` |
| `Res<T>`, `ResMut<T>` | `ResourceRead<T>`, `ResourceWrite<T>` | paramètres de `bevy_ecs` |
| `QueryData`, `QueryFilter` | `RowAccess`, `RowFilter` | traits de `bevy_ecs` |
| `SystemParam`, `#[derive(SystemParams)]` | `SystemNeed`, `#[derive(SystemNeeds)]` | trait et dérivation de `bevy_ecs` |
| `run_system_once` | `run_system_alone` | méthode de `bevy_ecs` |
| `Changed<T>`, `Added<T>`, `Removed<K>` | `RowsChanged<T>`, `RowsAdded<T>`, `RowsRemoved<K>` | filtres de `bevy_ecs` |
| `Spawned`, `Despawned` (filtres du journal) | `Created`, `Destroyed` | vocabulaire « spawn » de `bevy_ecs` |
| `Mut<T>` | `TrackedMut<T>` | type de `bevy_ecs` |
| `EventReader<E>`, `EventWriter<E>` | `EventInbox<E>`, `EventOutbox<E>` | paramètres de `bevy_ecs` |
| `SpawnBatch`, `World::spawn_batch` | `CreationBatch`, `World::apply_creation_batch` | méthode de `bevy_ecs` |
| `spawn_now`, `despawn_now` ; `DeferredWriter::spawn`, `despawn` ; enregistrements `Spawn`, `Despawn` | `create_now`, `destroy_now` ; `create`, `destroy` ; `Create`, `Destroy` | vocabulaire « spawn » |
| `ReflectRef` | `BorrowedValue` | type de `bevy_reflect` |
| `Deferred` (paramètre) | `DeferredWriter` | déjà au tour d'accord : `Deferred` est aussi une bande de `ordonnanceur.md` |
| `SystemInput`, `#[derive(SystemInputs)]` (nom de la relecture précédente) | `SystemNeed`, `#[derive(SystemNeeds)]` | seconde lecture de conformité : `SystemInput` est un trait de `bevy_ecs` |
| `apply_deferred_now` | `write_queued_now` | `apply_deferred` est un nom de `bevy_ecs` |
| `ReflectSer` | `ValueToSerde` | `ReflectSerializer` de `bevy_reflect` en est trop proche |
| `AttachedTo` (nom de la relecture précédente) | `ParentLink` | trop proche du vocabulaire d'attache du moteur de référence |

**Seconde lecture de conformité (`d2e5430`).** B1, M1, M3 et M4 confirmés corrigés. Restaient :
deux tests de la part de stockage rattachés à tort à L3 — `storage_share_not_in_step` passe à L4
(le monde ne sait qu'il est dans un pas qu'avec `written_in`), `storage_shares_released_with_graph`
à L6 (il lui faut un graphe et des nœuds) ; trois restes de texte (« empreintes » au contenu de L8,
« références locales » à celui de L5, « seul `ecs.chunk.target_bytes` est dérivé » alors que
`ecs.log.max_bytes` l'est aussi, `Added` pour `RowsAdded`) ; et quatre noms, tranchés par l'agent
qui conduit le chantier (table ci-dessus, quatre dernières lignes) : `SystemNeed`,
`write_queued_now`, `ValueToSerde`, `ParentLink`.

**Alignement sur la suite des graphes (`ordonnanceur.md` §3.7, troisième lecture de conformité).**
La prise des parts suit les trois temps compilé, **lié**, installé : `World::storage_binding()`
remplace `World::share_storage()` (retirée de l'API publique) ; `StorageBinding::share()` est la
seule voie vers une part ; un pas ne s'ouvre pas tant qu'une liaison vit ; les tests suivent
(§3.9, §4, §12, §14).

**Identité réservée avant le monde (dernière lecture de conformité, `1773564`).** La comparaison
d'identité à la liaison empêchait une piste de naître : ses graphes sont compilés avant que S2
crée son monde. L'identité se réserve donc avant lui (`WorldId::reserve`, `ReservedWorldId`,
`World::with_reserved_id`), §3.9, §4, §12, §14.

### Écarts au brief et aux règles

| Écart | Coût | Raison |
|-------|------|--------|
| Le stockage n'est pas une table par archétype qui porte toutes ses colonnes : les entités sont groupées par archétype, chaque type de composant a son magasin (§3.5) | un accès de plus par lecture par handle ; une méthode par magasin pour déplacer une entité ; mesurés par `prep-ecs` (§12) : la lecture par handle du témoin coûte 1,85 à 2,37 fois celle de `hecs`, ce qui fait jouer DEC-114 (question 6) ; l'ajout et le retrait restent à 25 % près | emprunts au grain du type déclaré, application parallèle par magasin, et la forme A laissée ouverte |
| La hiérarchie et le placement vivent dans `t3dd_ecs` (module `spatial`) | une crate du socle un peu plus grande | tout le moteur les lit ; une crate de plus ne servirait pas D14 |
| `t3dd_ecs` dépend de `t3dd_tasks`, `t3dd_command` et `t3dd_settings` (couche 1) | ordre de compilation | nœuds et contexte de tâche, commandes, réglages ; aucun cycle (§3.1) |
| Dépendances tierces : `atomic_refcell` (exécution), `serde` sans dérivation (optionnelle, `t3dd_reflect`), `syn` 3, `quote`, `proc-macro2` (compilation, déjà dans l'arbre) | deux bibliothèques sans dépendance propre | tâches `'static` de l'ordonnanceur ; formats éprouvés sans seconde dérivation |
| Des implémentations sur des n-uplets jusqu'à 8 (`RowAccess`) | du code généré à la compilation, borné | les paramètres de système sont de vrais types (B9) ; mesuré par `bench/macros-expansion` |

### Risques

- **Le Rust sûr trop lent** sur une opération chaude (Q-ECS1) : **le risque s'est réalisé** pour
  le témoin tel qu'il est (§12) : lecture par handle 1,85 à 2,37 fois `hecs`, parcours de très
  grands archétypes 1,6 à 1,8 fois, au-delà du bruit, sur une machine chargée. L'issue est
  tranchée (DEC-114, lue avec DEC-130) : le seul stockage serait pris à `hecs` (§10) ; le tour
  d'optimisation qui la précède est décidé par le mainteneur (question 6 (a), DEC-128). Ce qui
  reste à craindre : que le second tour, sur une machine aussi chargée, ne sorte pas mieux du
  bruit que le premier ; le moyen est de le lancer à un moment calme. Et, depuis DEC-130, qu'il
  ne reste plus de marge : un gain de `hecs` de quelques pour cent au-delà du bruit, sur une
  seule ligne courante, fait basculer ; un bruit plus petit sur une machine calme rend lisibles
  des écarts plus petits, dans les deux sens. Moyen : la combinaison (reprendre l'idée qui gagne)
  avant la bascule, que le second tour essaie déjà.
- **Des résultats partagés** (DEC-130) : si, au second tour, chacun gagne au-delà du bruit sur des
  lignes différentes, la règle ne choisit pas seule ; il faut concevoir une combinaison qui garde
  les deux gains, ce qui prend un amendement de plus, présenté au mainteneur (DEC-128 ; depuis
DEC-223, après la validation, le code partant sur notre stockage, TM-E1).
- **La bascule du stockage elle-même**, désormais probable. Avec `hecs`, une colonne qui grandit
  est recopiée entière : un pic au moment où un archétype dépasse sa capacité (D15). Moyen :
  capacité réservée au chargement, pire temps publié par `bench/ecs-structure`. Et les marques
  de changement, tenues par nous à côté de colonnes qui ne sont pas à nous, doivent suivre
  chaque déplacement de ligne : le modèle naïf de L5 et `same_world_any_machine` le vérifient ;
  avec le suivi par bloc par défaut (Q-ECS3), ces colonnes parallèles sont plus rares (types
  répliqués, spatiaux, `authored`, déclarés `rows`), mais les blocs de marques n'ont plus de blocs de données
  en face : ils se rangent par plages de lignes de la colonne de `hecs`, de la taille de la règle
  du §3.5. **Zéro allocation non prouvé** : le banc a compté le tampon de commandes de `hecs`
  (4 allocations et 1 réallocation par entité changée en A4, en régime établi), que la bascule
  n'emploierait pas, mais pas ses `insert` et `remove` directs, par lesquels nos voies
  appliqueraient les changements ; s'ils allouent (un ensemble de colonnes ou une arête
  d'archétype construits à chaque déplacement), C-2 tombe. Moyen : ce compte est demandé au second
  tour (`insert`/`remove` directs de `hecs`, compteur d'allocations, A4 et A5), et, si la bascule a
  lieu sans second tour, un test d'allocation à L5 (`apply_plan_allocates_nothing` sur le stockage
  de `hecs`) avant tout autre lot. Si aucune candidate admissible ne comble l'écart, notre stockage
  reste et l'écart est publié (lecture de l'architecte, confirmée par DEC-128, §10).
- **Le suivi par bloc par défaut** (Q-ECS3) : un lecteur aval qui voulait la ligne et ne l'a pas
  déclarée voit tout le bloc changé et travaille plus, sans faute de résultat. Moyen : marques de
  ligne d'office pour les types répliqués, spatiaux et `authored` ; demande à `frame.md` pour ses deux
  ensembles (§13) ; `component.list` montre le marquage de chaque type.
- **Le nœud exclusif** est maintenant fourni par `ordonnanceur.md` (§3.7, §3.8) et essayé
  (`r1-essai`) ; le risque qui reste est son coût par pas (quatre barrières au moins), mesuré
  par le banc « un pas » de `ordonnanceur.md` et par `bench/ecs-structure`.
- **La ligne du compteur d'emprunt d'un magasin** est partagée par toutes les tâches qui
  touchent ce type ; sur une très grosse machine, des centaines de lots la font passer d'un
  cœur à l'autre. Moyen : `task.min_blocks_per_batch` assez grand, et le banc « emprunts » de
  `ordonnanceur.md` ; `prep-ecs` Q-ECS10 n'a rien pu lire hors du bruit (§12 : au plus 0,6 % à
  4 000 000 d'entités, 5 à 10 % en médiane à 16 Kio par bloc) ; dès que ce coût est lisible
  au-delà du bruit (DEC-130, plus de seuil de 1 %), la prise du magasin passe au nœud (une fois par exécution, comptée par un compteur que
  le dernier lot rend), par amendement.
- **Le nombre de voies différées** suit le nombre de participants, donc la machine : une voie
  de plus quand la règle des workers en ajoute un (une allocation, comptée, une fois, au point
  de service). La sortie rangée par bloc grandit avec le nombre de blocs d'un plan, sans
  allocation sous sa capacité gardée (`ordonnanceur.md` §3.18).
- **Le plan séquentiel** devient le goulot quand des centaines de milliers de changements
  tombent dans le même pas. Moyen : `bench/ecs-structure` publie sa part ; au-delà de la moitié
  du temps d'application, un plan découpé par archétype source se conçoit par amendement.
- **L'explosion du nombre d'archétypes** : commutateurs et magasin par clé pour les états,
  avertissement au-delà de `ecs.archetype.warn_tail_fraction` de mémoire vide, `world.archetype.list`.
- **La table de hiérarchie** se reconstruit, pour un arbre, à chaque rattachement ou
  détachement dans cet arbre : un jeu qui rattache sans cesse dans un très grand arbre paie la
  taille de l'arbre. Moyen : le banc `bench/ecs-hierarchie` ajoute cette charge ; si elle
  pèse, la reconstruction se limite au sous-arbre déplacé, par amendement.
- **Le niveau « textes » absent d'un jeu livré piloté par `link`** : le projet choisit (réglage
  de build) ; `commandes.md` l'a accepté, son catalogue le dit (`texts: "absent"`).

### Réponses aux attentes des autres designs

Lues sur `develop` le 2026-11-17, puis au tour d'accord final (page de l'agent qui conduit le
chantier, treize points) : `frame.md` (`55080b6`) §3.7, §3.9, §3.10 et §13 ; `ordonnanceur.md`
(`7a8bf74`) §13 ; `reglages.md` (`89b2829`) §13 ; `commandes.md` (`1125d30`) §13 ; `core.md`
(`428e254`) ; `scene.md` (`26b08a8`) §13.

**`frame.md`** (seconde passe et tour d'accord)

| Attente | Réponse |
|---------|---------|
| 1. Le monde est une valeur possédée, `Send`, déplaçable, sans état global ; plusieurs mondes | **acceptée** : `World` (§4) ; les nœuds tiennent une part du stockage, prise à la liaison de leur graphe (§3.9) ; le monde se déplace dans le lot avec elle |
| Graphe du pas : phases `boundary`, `simulate`, `react`, `publish` ; la fabrique des nœuds d'application | **acceptée** (§5) : les systèmes déclarent leur phase (défaut `simulate`) ; la propagation et les réactions sont en `react` ; `apply_nodes(world, point)` fabrique la suite plan ▪ → magasins → entités et journal ▪ pour chacun des deux points d'application (après `simulate`, après `react`) ; sans rien à appliquer au second, ses deux nœuds exclusifs rendent `Continue` aussitôt et ses nœuds de magasins ont un plan nul |
| (a) `World::written_in(versions du pas, nœuds exécutés)`, en O(colonnes écrites), sans compteur partagé pendant les tâches | **acceptée, mieux** : en O(**types** écrits par les nœuds exécutés), à partir des versions de type (§3.6) ; une version de type n'est écrite que par une tâche qui a vraiment changé une ligne, sur la ligne de cache du compteur d'emprunt qu'elle a déjà prise ; `change_counter` disparaît |
| (b) rien pour l'extraction : les voies remplacent le compte par tranche | **acceptée** : le compte de lignes marquées par bloc est retiré (§3.6) ; les tâches d'extraction lisent les marques de `GlobalPlacement` et écrivent dans le `BlockOutput` du nœud de publication ; le bilan échange les cases contre les voies (§3.9, tableau « Réduire en parallèle ») |
| (c) `DeferredWriter` porte aussi les commandes des systèmes | **acceptée** (tour d'accord, point 5) : `DeferredWriter::send`, même clé ; lues au nœud 1 du pas suivant par `World::drain_sent_commands`, dans l'ordre de la clé (§3.8). Le nom du paramètre devient `DeferredWriter` (il s'appelait `Deferred`, qui est aussi le nom d'une bande de `ordonnanceur.md`). **À aligner chez `frame.md`** : son §3.7 écrit encore « un tampon par plage de parcours, possédé par l'état du système, fusion des k listes triées » ; la forme retenue est celle de §3.8 ici (voies par participant et cases par bloc, dans le monde ; ni tri ni fusion) |
| (d) la fabrique des nœuds d'application | **acceptée** : ci-dessus |
| (e) la propagation écrit `GlobalPlacement` avec `set_if_changed` | **acceptée** (§3.12) |
| `ecs.log.retained_versions` exprimé en pas | **acceptée** : `ecs.log.retained_ticks`, `machine = none` (§9). **Changé depuis le tour d'accord** (relecture de conformité, M3) : le défaut n'est plus 128 pas sans provenance, mais `auto` = 2 × `frame.sim.max_backlog_ticks` (un lecteur hors du pas passe au moins une fois par lot), borné par une mémoire `ecs.log.max_bytes` dérivée de `memory.allowed_bytes` ; et le pas en cours n'est jamais coupé. Avec les défauts de `frame.md` (`max_pending_ticks` = `max_backlog_ticks`), c'est la valeur que `frame.md` proposait (2 × `max_pending_ticks`) |
| Personne ne garde le placement précédent | **acceptée** : la règle « dernier publié » de son interpolateur suffit (son §3.9) ; le monde ne garde rien |
| 3. Activation des systèmes : `SimClock` « à chaque pas », `WakeAt`, sinon « sur changement » | **acceptée** (§3.6) ; `SimClock` n'est pas comptée par `written_in` |
| 4. Type de la transformation, téléportation | **acceptée avec un changement** : placement global affine ; une ligne cisaillée est publiée par sa décomposition la plus proche, avec un bit « cisaillé » dans ses drapeaux, et comptée ; la forme matrice exacte est au rendu (P3) (§3.12). Téléportation : un bit par ligne de `Placement`, effacé après publication |
| 5. Tampons différés appliqués au point d'application ; même ordre | **acceptée** (§3.8) |
| 6. Aucun système de simulation ne reçoit le temps réel | **acceptée** |
| 7. L'étape `trim` du monde | **acceptée** : dans le lot de service (`frame.md` §3.8), un nœud parallèle par magasin (`trim_nodes`), puis le nœud exclusif qui appelle `World::trim` pour le reste et vide les modules l'un après l'autre (forme alignée le 2026-11-19) |
| §3.4 : qui crée un monde et sa piste | **tranché chez lui** (`scene.open {into: new_track}`, piste créée au lot de service) ; ce design fournit `World::new` et ne déclare pas de `world.create` |

**`ordonnanceur.md`**

| Attente | Réponse |
|---------|---------|
| 1. Systèmes en `FrameTask` `'static` : « plan » = nombre de morceaux (0 si rien n'a changé), « run » = une plage | **acceptée** : un élément est un bloc de la requête (§3.7, §3.9) ; la part du stockage est tenue par le nœud, prise à la liaison du graphe (son §3.7 ; aligné en §3.9) |
| 2. Emprunts vérifiés à l'exécution, sans attente, `atomic_refcell`, granularité choisie par le monde | **acceptée** : magasin en partagé, bloc en exclusif ou partagé (forme B, §3.9) |
| 3. `AccessSet` sur des identifiants attribués par l'ECS ; changements structurels hors de toute exécution de graphe | **acceptée pour les accès** (les clés de type, §3.4) ; **remplacée pour l'application** par la direction R1 : l'application se fait **dans** le graphe du pas, par des nœuds exclusifs et un nœud par magasin (§3.8) ; le **nœud exclusif** est fourni (son §3.7, §3.8) |
| 4. `bench/ecs-scaling` relève la classe de chaque participant | **acceptée** (§12) |
| 5. Un module éteint ne fournit aucun nœud | **acceptée** (§3.2) |
| Réglages de découpage | **un seul découpe : l'ordonnanceur** (`task.min_blocks_per_batch`, `task.batches_per_participant`) ; les réglages de découpage du monde sont retirés (point A5) ; le monde ne connaît pas de taille minimale de lot, il peut donner le nombre de lignes occupées du plan (§3.9) |

Ses réponses de seconde passe (son §13, « Attendu de `ecs.md` », neuf points), et ce que ce
design en fait :

| Sa réponse | Ici |
|------------|-----|
| 1. Possession partagée de `WorldCells` tenue par le nœud, prise à sa construction | **alignée, puis précisée** (suite des graphes, troisième lecture de conformité de `ordonnanceur.md`) : prise à la **liaison** du graphe, dans le lot de service, par `StorageBinding` ; §3.9 (« Le nœud généré », tableau de la forme B) ; plus rien n'y passe par la boucle des workers |
| 2. Graphe depuis `SystemDecl`, rangs comme versions (`NodeRank`) | **accepté** : §3.6 ; la base du pas avance du nombre de nœuds du graphe joué, donc les versions restent croissantes quand le graphe est recompilé |
| 3. `task.access_conflict` ; rien ne tourne pendant l'application, encadrée par les barrières « plan » et « entités et journal » | **accepté** : §3.8 |
| 4. Même worker pour la même plage, groupes de cache : refusés sous macOS ; `task.range_affinity` sous Linux et Windows | **accepté** : la promesse est retirée de §3.5 et de §6.4, qui l'écrivent comme conçue pour Linux et Windows seulement, par son réglage |
| 5. Portée sûre sans allocation : non offerte en P1 | **accepté** : la forme A reste ouverte, rien n'en dépend (§3.9) |
| 6. Systèmes `exclusive` en nœuds exclusifs, `&mut World` par l'entrée | **accepté** : §3.9 ; `TaskContext::input()` disparaît de ce design |
| 7. `task.test.shuffle_seed` | **accepté** : le test d'invariance (§12) le joue sur dix graines, en plus de 1, 2, 3, 8, 64 participants |
| 8. `atomic_refcell` par son lot L0 | **accepté**, puis précisé par `P1-lots.md` : ce design ne l'ajoute pas lui-même ; la clé est écrite par la passe `core-L0b` de `core.md`, dont dépend son lot L3 (§14) |
| 9. Le contrat de son §3.18 dans la documentation des systèmes qui réduisent | **accepté** : §3.9 (« Réduire en parallèle ») ; et ce que les nœuds du socle utilisent : voies + `BlockOutput` pour les changements différés, `BlockOutput` pour la liste de propagation et pour l'extraction, `WorkerLocal<u64>` pour les compteurs, ni l'un ni l'autre pour le bilan (nœud exclusif) ; l'ordre des changements différés porte sur le **rang de bloc** (§3.8), et une somme de flottants qui entre dans le monde suit un arbre fixé par les rangs de ligne, pour ne pas dépendre de la taille des blocs, qui suit la machine (§3.8) |

Ses réponses au tour d'accord (`13a337d`, §13, points 10 à 13), dont ce design prend acte :

- **`BlockOutput<T>` construit par le monde et rangé dans `WorldCells`** : accepté tel quel ; sa
  remise à zéro est `begin`, à une barrière, et rend `task.output_busy` si une case est encore
  empruntée (§3.8) ;
- **`WorkPlan { blocks, rows: Option<u32> }`** : accepté ; ce design y met le nombre de lignes
  occupées pour un système (§3.9) et le nombre de déplacements pour un nœud de magasin (§3.8) ;
- **le rappel de fin de nœud existe** : `FrameTask::finish`, un appel indirect par nœud, sur le
  thread qui finit le dernier lot. Si la prise du magasin par tâche coûte quoi que ce soit de
  lisible au-delà du bruit (Q-ECS10, banc « emprunts » ; DEC-130, plus de seuil de 1 %), la prise
  du magasin passe au nœud et `finish` la rend, par amendement ;
- **l'arène de tâche pour la propagation** : `TaskContext::scratch()` (§3.12).

**`reglages.md`**

| Attente | Réponse |
|---------|---------|
| 1. Une structure de réglages publiée comme ressource, lue par `&` ; coût d'obtention par exécution d'un système | **acceptée** : une ressource ; coût par tâche : un emprunt partagé du magasin de la ressource (deux opérations atomiques) et une conversion de type vérifiée |
| 2. Une version par écriture ; un système « seulement si changé » | **acceptée** : version de type (§3.6) ; un système qui lit la ressource est « sur changement » |
| 3. Réflexion : descripteurs statiques, `range`, `length`, `pattern`, `unit`, documentation, variantes en `snake_case` | **acceptée** ; les fichiers de réglages se lisent par `toml_edit` pour la syntaxe et par `ReflectReader` pour le sens, sans `serde` (§3.14, tour d'accord point 6) ; le défaut s'écrit une fois dans `#[setting(default = …)]`, et `TypeDesc::default_value` le reprend du `Default` du type |
| 4. Le registre est-il une ressource du monde ? | **réglé chez lui** (son §3.9) : le registre a un seul écrivain, une tâche du lot de service ; chaque monde tient sa **copie publiée** par ensemble, ressource du monde, mise à jour à l'étape 1c par `SettingsPublisher`, que le monde implémente (§3.10) |
| `t3dd_settings` ne dépend pas de `t3dd_ecs` | **accepté par lui** (§3.1) |
| Chaque réglage dit s'il dépend du matériel (`machine = none` ou `derived`) | **fait** : table de §9 ; deux réglages sont dérivés de la machine : `ecs.chunk.target_bytes` (faits `cpu.levels`, `memory.page_bytes`) et `ecs.log.max_bytes` (fait `memory.allowed_bytes`) ; `l1_fraction` est une part du cache lu, `level_pass_margin` un multiple de coûts étalonnés au démarrage sur la machine même ; `parallel_min_moves` est retiré (l'ordonnanceur décide, sur l'estimation du plan) |

**`commandes.md`**

| Attente | Réponse |
|---------|---------|
| La réflexion porte la documentation, les bornes, les unités, les motifs | **acceptée** ; aucune dérivation `serde` sur les types de commandes : `serde_json` lit par `ReflectSeed` et écrit par `ValueToSerde`, les deux dans `t3dd_reflect`, option `serde` (§3.14, tour d'accord point 6) |
| Le monde implémente `WorldAccess` ; lectures parallèles à la frontière | **acceptée pour `as_any` et `as_any_mut`** (le monde lui-même, que le gestionnaire convertit en `World`). **Refusée telle qu'écrite pour `resource` et `resource_mut`**, avec la raison : une ressource vit dans une cellule à emprunt contrôlé de `WorldCells`, que les nœuds tiennent aussi ; même `&mut World` ne donne pas de référence nue sans garde d'emprunt, et une garde ne peut pas être rendue derrière `&dyn Any` sans allocation. Forme que ce design implémente : `with_resource(&self, id, f: &mut dyn FnMut(&dyn Any)) -> bool` et `with_resource_mut(&mut self, id, f: &mut dyn FnMut(&mut dyn Any)) -> bool` (une fermeture, ni allocation ni attente) ; **repris** par `commandes.md` (`391a616`) |
| (tour de clôture, `1a9ad54`) `World` implémente `WorldRead` et `WorldAccess` ; la vue du nœud de lecture sur sa `StorageShare` implémente `WorldRead` ; une ressource `BoundaryReads` par monde | **acceptée** (§3.16, §4) : `StorageReadView` pour la vue ; `BoundaryReadsResource`, ressource du socle créée avec chaque monde, qui enveloppe le type de `t3dd_command` |
| `CommandSender` | **devient** `DeferredWriter::send` (tour d'accord, point 5 ; §3.8) |
| (troisième passe) la valeur de départ d'un type et `field_mut` par rang pour tout type d'argument | **donnés** : `TypeDesc::default_value`, exigée pour un type d'argument et refusée à l'enregistrement de la commande sinon ; `field_mut` dans le trait `Reflect` pour tout type dérivé et tout type fourni (§3.14) |
| `applied_at_frame` et l'indice de pas (`frame.md` §3.7) | sans objet ici |

**`core.md`** (§3.9, ligne `ecs.md`) : handles, `define_handle!`, pools par blocs, arène de
tâche, `FastMap`, `WorldPosition`, étiquette par module — **acceptés**. Sa troisième passe
accepte les six demandes de ce design : `from_array` et `to_array` sur `WorldPosition`,
`Vec3`, `Quat`, et `WorldPosition::offset_rotated` (la propagation, §3.12, s'en sert) ; les
collections du socle ; `ModuleDeclarations::components` ; les étiquettes `ecs.*` ; le comptage
des allocations par thread. Qui assemble les nœuds de `StartOutput` en graphe : **tranché**
(tour d'accord, point 1) — `frame.md` fournit le gabarit, ce design les nœuds,
`ordonnanceur.md` compile. **`Mat3` : acceptée** (`core.md` `1d68a3f`) : `Mat3` (`f32`, colonnes
`x_axis`, `y_axis`, `z_axis`, `from_cols_array`, `to_cols_array`) et
`WorldPosition::offset_linear(linear, local)`, que la propagation emploie (§3.12) pour
`global.position = parent.position + parent.linear × local.position`, en `f64`. Tour de clôture (`ee9006c`) : `World::trim` est appelé au nœud S5 du lot de service, par le nœud
exclusif qui vide ensuite les modules par `RunningModule::trim`, qui ne reçoit plus le monde ; les
magasins sont vidés avant, un nœud parallèle par magasin (`trim_nodes`) ; ce qu'un module garde dans le monde est vidé
par `World::trim`, par la fonction de vidage que sa ressource déclare (§5). `TrackId` vit dans
`t3dd_base` : ce design ne le nomme pas (un monde ne connaît pas sa piste).

### Ce que ce design fournit à `scene.md`, et ce qu'il lui laisse

§3.15, ligne par ligne. Rien n'en est retiré à la seconde passe. Ce qui a changé de forme :
`read_reflected` rend une valeur réfléchie empruntée (`BorrowedValue`), le temps d'un emprunt ;
`World::type_by_name` résout un nom stable, ses alias, et nomme le module absent ; le
composant d'identité s'appelle `StableIdentity` ; les empreintes rangent par noms stables ; le
texte de la scène se lit par `ReflectReader`, nourri des événements de `toml_parser`, sans
`serde`, qui garde au besoin les champs inconnus dans un réceptacle (§3.14) ; `CreationBatch` a un
budget en fraction du pas ; une entité créée **par un système** est une entité en attente
jusqu'à l'application.

**Réponses à son §13 « Attendu de `ecs.md` » (huit points, `26b08a8`) :**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | une colonne typée par type de composant, hors archétype, qui copie vers les colonnes d'un `CreationBatch` | **acceptée** : `DetachedColumn`, créée par `ComponentDecl::detached` (§3.8, §4) |
| 2 | `CreationBatch` avec des handles réservés en bloc et des groupes jamais coupés | **acceptée** (§3.8) ; un groupe plus gros que le budget s'applique entier, seul dans son pas, et se compte |
| 3 | un `EntityHandle` sentinelle, toujours périmé | **acceptée** : `EntityHandle::DANGLING` (§3.3) |
| 4 | des alias sur les variantes d'énumération | **acceptée** (§3.14) |
| 5 | `ObjectLink { document, object }`, type du socle | **acceptée** : dans `t3dd_ecs`, module `identity`, genre de réflexion `object_link` (§3.3) |
| 6 | l'index des identités stables rend une erreur au lieu de remplacer | **acceptée** : `IdentityTaken` dans un nœud exclusif ; pour un changement différé, l'ajout de l'identité est retiré, signalé et compté (§3.3) |
| 7 | les composants `authored` se copient | **acceptée** : `Clone` exigé par la dérivation pour ce rôle, copie monomorphisée (§3.8) |
| 8 | `insert_reflected` marque la ligne ; le nom stable commence par le nom du module | **confirmé** : les deux (§3.4, §3.15) ; le gel refuse un préfixe qui ne correspond pas au module |
| §3.11 | « réserver d'un coup les `EntityHandle` de tous les objets, pour remplir les références avant la création » reste-t-il possible, puisque la seconde passe donne les handles des entités créées par un système à l'application ? | **oui, sous cette forme** : `World::reserve_entities(n)` dans un **nœud exclusif** (la frontière, ou un nœud du lot de service), où un seul thread touche la table, donc dans un ordre déterministe. Ce que la seconde passe a retiré, c'est la réservation depuis des tâches parallèles. Conséquence pour son étape 2 : la réservation se fait au lot de service (ou à la frontière), **avant** le travail de fond qui remplit les colonnes ; elle ne peut pas se faire dans le travail de fond lui-même, qui ne tient pas le monde. Coût : un aller et retour de plus entre le lot de service et le travail de fond, une fois par chargement (§3.3). **Retenu par `scene.md`** (`35b7bf8`, au nœud S4 du lot de service, avant le travail de fond) ; la forme sans aller et retour (références locales au lot) proposée au tour d'accord n'est donc pas fournie |
| §3.4 | un réceptacle des champs inconnus qui reçoit le texte d'origine | **acceptée** : `UnknownFields::Keep` rend le chemin et l'empan de toute la valeur ; la scène tire le texte de son tampon (§3.14) |
| §3.5 | le contrôle de version ne refuse que le genre changé d'un champ existant | **acceptée** (§3.14) |
| budget | son §3.11 cite `ecs.apply.batch_budget_us` | le réglage est `ecs.apply.batch_budget_fraction`, en fraction du pas (DEC-105) |

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu. **Les sept
sont tranchées** (DEC-108, DEC-114, DEC-115, DEC-128, lues avec DEC-130) ; **aucune question ne reste
ouverte dans ce design** (préparation de la validation, 2026-11-19, DEC-223). Trois retours au
mainteneur restent possibles, chacun seulement si sa mesure le déclenche : une combinaison de notre
stockage et de `hecs` (TM-E1, présentée par amendement), une table de hachage de cellules qui gagne au
prix de plusieurs fois la mémoire (TM-E7), et une autre forme des positions (B8, TM-E8).

1. **Écrire notre propre gestion des objets du jeu (l'ECS), plutôt que de prendre une
   bibliothèque existante.**
   (a) **recommandé** — l'écrire, en Rust sûr, si le banc confirme sa vitesse (§10) ;
   (b) partir de `hecs` et écrire autour ce qui lui manque ;
   (c) partir de `bevy_ecs`, avec une crate-frontière pour son accès concurrent.
   *Pour l'auteur d'un jeu :* avec (a), deux parties de son jeu qui touchent des données
   différentes tournent en même temps sur tous les cœurs de la machine du joueur, quelle
   qu'elle soit ; deux parties qui se gêneraient sont mises l'une après l'autre avant même
   que le jeu tourne ; une partie qui toucherait une donnée qu'elle n'a pas annoncée est
   arrêtée sans rien abîmer ; et le jeu se déroule exactement pareil sur un petit portable et
   sur une grosse machine. Avec (b), le moteur devrait réécrire autour de la bibliothèque
   presque tout ce qui fait gagner du temps, en subissant ses choix. Avec (c), le moteur
   suivrait les changements d'un autre projet tous les quelques mois.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Nous écrivons notre
   ECS en Rust sûr, si le banc confirme sa vitesse ; sinon, la réponse à la question 4 s'applique.
2. **Les positions du monde en double précision, partout, sans recentrage de l'origine.**
   (a) **recommandé** — oui ; (b) positions plus compactes, relatives à une origine qui se
   déplace avec la caméra.
   *Pour l'auteur d'un jeu :* avec (a), un monde aussi grand qu'il veut n'a ni tremblement
   des objets loin du centre, ni moment où toutes les positions sont réécrites, et une partie
   en réseau voit les mêmes coordonnées partout ; cela coûte un peu de mémoire par objet. Avec
   (b), un peu moins de mémoire, mais des recentrages à gérer.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Les positions sont en
   double précision partout, sans recentrage de l'origine.
3. **Savoir, pour chaque objet, ce qui a vraiment changé, par défaut.**
   (a) **recommandé** — oui : chaque donnée garde la trace de sa dernière modification, et
   même les calculs les plus rapides ne marquent que ce qu'ils changent vraiment, si le banc
   montre que cela coûte moins de 10 % à l'écriture ; l'auteur peut le retirer pour une donnée
   que personne ne suit ; (b) seulement par paquets d'objets, l'auteur l'ajoutant là où il en
   a besoin.
   *Pour l'auteur d'un jeu :* avec (a), quand un objet sur cent bouge, l'affichage, la
   sauvegarde et le réseau ne s'occupent que de cet objet, sans qu'il ait rien à signaler ;
   cela coûte 4 octets par donnée suivie. Avec (b), le jeu est un peu plus léger, mais un seul
   objet qui bouge fait retravailler tout son paquet.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le suivi objet par
   objet est le défaut si son coût mesuré reste sous 10 % à l'écriture (`prep-ecs` Q-ECS3). *Relue avec
   DEC-130 :* le suivi objet par objet est le défaut si l'écriture sans suivi ne le bat pas au-delà du
   bruit ; la conclusion ci-dessous est la même.

   **Après la mesure (2026-11-18, §12)** : la condition n'est pas tenue. Écrire objet par objet en
   suivant chaque objet coûte 3,1 fois plus qu'écrire sans suivi quand un objet sur dix change
   (au-delà du bruit), et même la façon rapide, qui suit aussi chaque objet, coûte 20 à 25 % de
   plus. C'est donc (b) qui s'applique, comme la réponse le prévoyait : par défaut, le suivi se
   fait par paquets d'objets ; il reste objet par objet, sans que l'auteur ait rien à faire, pour
   tout ce qui part sur le réseau, pour les positions et la hiérarchie, et pour tout ce que la
   scène enregistre (rôle `authored`) : la sauvegarde ne s'occupe donc toujours que de l'objet qui
   a changé, comme promis ci-dessus. Ce que cela coûte : 4 octets par objet et par donnée
   enregistrée. L'auteur l'ajoute sur tout autre type d'un mot (`tracking = rows`). Aucune question de plus : la règle et la réponse
   tranchent ensemble.
4. **À ne poser que si le banc montre que le Rust sûr est plus lent de plus de 10 % sur une
   opération chaude, après optimisation** (DEC-086).
   (a) **recommandé** — accepter l'écart s'il reste sous 25 %, et le remesurer à chaque
   chantier ;
   (b) prendre une bibliothèque éprouvée pour le seul rangement des données (`hecs`, ou le
   stockage de `bevy_ecs`), si le banc montre qu'elle comble l'écart et qu'elle se plie aux
   besoins du §10 — DEC-086 demande d'avoir écarté cette voie avant tout `unsafe` ;
   (c) en dernier recours, une petite crate-frontière dédiée au seul rangement des données,
   avec du code `unsafe`. Elle ne s'ouvre qu'avec les trois écrits de DEC-083 : la recherche
   sur le web d'une solution sans `unsafe`, avec ses sources ; la raison qui écarte chaque
   piste ; ce que l'`unsafe` enveloppe exactement. C'est l'agent qui conduit le chantier qui
   l'inscrit dans la liste des crates-frontière, le dossier fait (DEC-086), pas ce design ;
   (d) accepter l'écart quel qu'il soit.
   *Pour l'auteur d'un jeu :* l'écart se lit en images par seconde sur les scènes très
   peuplées ; (b) le réduit en confiant une pièce du moteur à un autre projet, dont il suivra
   les changements ; (c) le réduit au prix d'un endroit du moteur où le compilateur ne vérifie
   plus tout.

   **Réponse du mainteneur (2026-11-17, DEC-114)** : (b), et non le conseil (a). Au-delà de 10 %
   sur une opération chaude, le seul rangement des données est pris à une bibliothèque
   éprouvée ; l'interface, les noms et le reste de `t3dd_ecs` restent les nôtres, la
   bibliothèque enfermée derrière nos types, et aucun `unsafe` chez nous pour combler l'écart
   (§10, « Si le seul stockage bascule »). **Relue avec DEC-130** : le seuil de 10 % disparaît ;
   tout écart lisible au-delà du bruit compte, sauf combinaison qui garde les gains des deux.
5. **Une « possession partagée » d'infrastructure est-elle admise dans le moteur ?** La règle dit :
   pas de comptage de références dans les données de jeu, et pas de comptage de références pour
   contourner le compilateur. Le stockage d'un monde en a un (§3.9) : les tâches du moteur
   vivent plus longtemps qu'une image, on ne peut donc pas leur prêter le monde, et chacune de
   ses tâches de calcul garde une part du stockage, prise une fois quand le graphe est
   construit. Les emprunts restent vérifiés à chaque prise.
   (a) **recommandé** — l'admettre et l'écrire dans la règle, sous trois conditions : une seule
   par monde (son stockage), prise hors d'une image, jamais copiée pendant une image, et
   montrée par une commande (`world.status` compte les parts) ;
   (b) l'interdire, et attendre qu'une façon de prêter le monde aux tâches sans `unsafe`
   existe (aucune aujourd'hui, §3.9), en faisant tourner les systèmes l'un après l'autre
   d'ici là ;
   (c) l'interdire, et ouvrir une crate-frontière (`unsafe`) pour prêter le monde aux tâches.
   *Pour l'auteur d'un jeu :* avec (a), rien ne change pour lui : ses données n'en portent
   jamais, et son jeu tourne sur tous les cœurs. Avec (b), son jeu n'utilise plus qu'un cœur
   pour la logique : plusieurs fois plus lent sur une machine à huit cœurs. Avec (c), le moteur a un
   endroit de plus où le compilateur ne vérifie plus tout.

   **Réponse du mainteneur (2026-11-17, DEC-115)** : conseil suivi, (a). La possession partagée
   d'une infrastructure est admise à trois conditions : une par monde, prise hors d'une image,
   visible par commande ; `07-conventions-rust.md` (« Données et mémoire ») le dit déjà (§3.9).

**Après la mesure de `prep-ecs`** (§12, « Résultats » ; `bench/resultats/P1/prep-ecs.json`,
commit `4979a19`, 2026-11-18, machine très chargée). Deux points que les règles ne tranchent pas
seules ; ce design applique la recommandation en attendant.

6. **Notre façon de ranger les données des objets est trop lente par endroits : on l'améliore
   une fois, ou on prend tout de suite celle de `hecs` ?** Le banc compare notre rangement (une
   maquette écrite dans le banc) à deux bibliothèques. Il est nettement plus lent que `hecs` sur
   deux choses : retrouver les données d'un objet précis à partir de son numéro (1,85 à 2,37 fois
   plus lent) et passer sur 4 millions d'objets d'un coup (1,6 à 1,8 fois). Ces écarts sortent du
   désordre de la mesure. Créer et détruire des objets est aussi 1,7 à 3,3 fois plus lent, mais
   seulement 2 de ces 8 mesures sortent du désordre de la machine occupée ; ajouter ou retirer une
   donnée à un objet ne l'est pas. Votre réponse à la question 4 (DEC-114) dit : au-delà de 10 %,
   on prend le rangement d'une bibliothèque éprouvée ; la question vous était posée « après
   optimisation », mais la décision ne dit pas s'il faut d'abord essayer d'améliorer le nôtre.
   Trois raisons de le faire une fois : un rangement tout simple, sans paquets, va aussi vite que
   `hecs` sur le parcours, donc le retard tient probablement à la façon dont notre maquette range
   ses paquets ; la maquette crée et détruit les objets un par un et rend sa mémoire trop tôt,
   alors que le design fait autrement ; et la machine était très occupée pendant la mesure.
   (a) **recommandé** — une seule tentative : un agent de mesures corrige ces trois points dans
   la maquette, on remesure, à un moment calme si possible ; si l'écart dépasse encore 10 % sur
   une opération courante (ou 25 % sur les créations, destructions, ajouts et retraits), on prend
   `hecs` sans revenir vers vous ; sinon on garde le nôtre ;
   (b) prendre `hecs` tout de suite, sans seconde mesure : **c'est la voie la plus rapide** ;
   (c) comme (a), mais seules les opérations courantes comptent : un retard sur les créations et
   destructions ne fait pas changer de rangement ;
   (d) garder le nôtre quel que soit l'écart, et publier l'écart (cela revient sur DEC-114).
   *Ce que (a) et (c) vous coûtent :* un second banc, à lancer quand la machine est calme ; d'ici
   là, ce design ne peut pas être validé et son premier lot de stockage (L3) attend (DEC-107) ; et
   la seconde mesure peut, elle aussi, ne pas sortir du désordre si la machine est occupée (§13,
   risques), auquel cas on n'en saura guère plus. (b) n'a aucun de ces coûts.
   *Pour l'auteur d'un jeu :* son code ne change dans aucun cas, seul l'intérieur du moteur
   change. Avec (a) ou (c), si l'écart se comble, il garde un rangement qui ne fait jamais
   d'à-coup quand un groupe d'objets grandit ; sinon il a la vitesse de `hecs`, après la seconde
   mesure. Avec (b), il a tout de suite la vitesse de `hecs`, et un groupe d'objets qui dépasse la
   place prévue est recopié d'un coup (un à-coup possible, évité en réservant la place au
   chargement). Avec (d), les scènes très peuplées tournent moins vite.

   **Réponse du mainteneur (2026-11-18, DEC-128)** : (a), conseil suivi. Une seule tentative : la
   maquette corrige ses trois points, un second tour de `prep-ecs` est mesuré, à un moment calme si
   possible (consigne : `docs/plan/P1-bancs-preparatoires/ecs.md`, « Second tour (DEC-128) ») ; si
   l'écart dépasse encore 10 % sur une opération courante, ou 25 % sur les créations, destructions,
   ajouts et retraits, au-delà du bruit, le stockage est pris à `hecs` sans revenir au mainteneur
   (DEC-114) ; sinon le nôtre reste. Les lectures (a), (b) et (c) de Q-ECS1 sont confirmées.

   **Relue avec DEC-130 (2026-11-18)** : les seuils de 10 % et de 25 % disparaissent. Après le
   second tour, `hecs` est pris s'il est plus rapide au-delà du bruit sur une opération courante,
   quelle que soit la taille du gain, sauf si une combinaison garde les gains des deux ; ses gains
   sur la seule structure se traitent par combinaison ; sinon le nôtre reste.
7. **Quand la mesure ne permet pas de trancher, garder ce que le design prévoyait.** Pour quatre
   choix, les différences mesurées sont plus petites que le désordre causé par la machine
   occupée : la taille des paquets d'objets (la moitié du cache du processeur) ; la façon par
   défaut d'écrire beaucoup d'objets d'un coup, en ne marquant « changé » que ce qui change
   vraiment ; la façon de ranger les marques de changement, jugée sur le cas où un objet sur cent
   change ; et la façon de vérifier que deux parties du jeu qui tournent en même temps ne touchent
   pas les mêmes données. Pour trois d'entre eux, les règles du banc ne disent pas quoi faire dans
   ce cas. Pour le deuxième, la règle écrite dit : si l'écriture qui ne marque que ce qui change
   n'est pas assez rapide, on prend par défaut l'écriture qui marque tout le paquet ; sur les
   chiffres du milieu, elle donnerait donc celle-là. Le design fait le contraire, parce que le
   chiffre ne sort pas du désordre et que marquer tout le paquet ferait retravailler, à chaque
   image, l'affichage, la hiérarchie et le réseau pour des objets qui n'ont pas bougé.
   (a) **recommandé** — garder ce que le design prévoyait pour les quatre, et les remesurer en même
   temps que la seconde mesure de la question 6 (ou seuls, si la question 6 prenait (b)) ;
   (b) suivre les chiffres du milieu même s'ils ne sortent pas du désordre : des paquets quatre
   fois plus gros, l'écriture qui marque tout le paquet par défaut (ce que dit la règle écrite),
   les marques de changement rangées autrement, la vérification faite une fois par partie du jeu
   au lieu d'une fois par morceau de travail ;
   (c) garder ce que le design prévoyait, sans remesurer.
   *Pour l'auteur d'un jeu :* rien ne change dans son code. Avec (a), les quatre choix restent
   ceux du design, et une mesure propre les confirme ou les change avant le premier lot. Avec (b),
   des objets immobiles peuvent coûter du travail à chaque image (deuxième choix), et les trois
   autres changent sur des chiffres qui peuvent s'inverser à la mesure suivante. Avec (c), les
   quatre restent sans jamais avoir été vérifiés sur une machine calme : s'ils sont mauvais, on le
   découvrira par les bancs du moteur, après le code.

   **Réponse du mainteneur (2026-11-18, DEC-128)** : (a), conseil suivi. La taille des paquets (½ du
   cache), la tranche suivie par défaut, la forme des marques et la forme B des vérifications d'accès
   restent celles du design, et se remesurent au second tour (Q-ECS2, Q-ECS3 (1), Q-ECS4 à 1 %,
   Q-ECS10).

**Ce qui attend le second tour (DEC-128), et après lui** (repris le 2026-11-19, DEC-223). Le second
tour de `prep-ecs` tranche, sans nouvelle question au mainteneur, le stockage (le nôtre, ou `hecs`
dans `src/storage/**`) et les quatre points tombés dans le bruit (fraction du cache, tranche suivie
par défaut, forme des marques, forme B), dont le défaut écrit reste tant qu'aucun écart n'est lu
au-delà du bruit (TM-E1 à TM-E5). **Le design n'attend plus ce tour pour être validé** : le code part
sur les défauts, et les résultats s'y reportent par amendement (§10, §12, §14, réglages). Tout ce
qui ne dépend pas du stockage (réflexion, détection de changement, changements différés, systèmes,
placement, commandes) est tranché et ne change pas au second tour ; la place des marques ne change
pas non plus si `hecs` est pris (colonnes parallèles sur le bloc logique, §10).

### Ce qui n'a pas pu être vérifié

- **La vitesse** : les seuls chiffres mesurés de ce design sont ceux du banc préparatoire
  `prep-ecs` (§12), sur des **témoins** écrits dans le banc et non sur le code du moteur, et sur
  une machine **qui n'était pas au repos** (charge des autres programmes de 166 à 1 127 % selon
  les relevés) : les écarts dans le bruit n'ont rien tranché, et ce qui se lit sur plusieurs cœurs
  (efficacité à 8 threads au plus 0,39 pour toutes les candidates) ne dit rien de C-4. Tout autre
  chiffre de vitesse est une proposition ou un seuil.
- **Le code machine** des boucles du banc (tranche suivie, pose `f64`, somme par niveaux, `hecs`
  en A7) a été lu sur le commit `c07be57` en Rust 1.99.1, pas sur le commit mesuré `4979a19` en
  Rust 1.100.0 : il peut avoir changé (`bench/prep-ecs/README.md`, « Code généré »).
- **Les causes du retard du témoin** (§12, second tour) sont des hypothèses tirées des chiffres
  (T0 aussi rapide que `hecs`, accès dépendants, écarts du témoin au design), pas des mesures.
- **La forme R1 entière** a été essayée par `ordonnanceur.md` (`r1-essai`), pas par ce
  design : ses chiffres sont les siens, indicatifs, sur une machine chargée.
- **Le tour d'accord final n'a pas d'essai compilé** : `ReflectReader` nourri par `toml_parser`
  (lu dans sa documentation 1.1.5 : analyseur qui pousse des événements avec leur empan, sans
  `serde`) et par l'arbre de `toml_edit` 0.25.19 ; le refus d'une commande interdite par un
  bloc `const` dans une fonction générique (erreur levée à l'instanciation : son message exact
  n'est pas vérifié) ; l'accès aux ressources par fermeture derrière `WorldAccess`. Chacun est
  repris en test au lot qui le porte (§12, §14).
- **La somme par paires alignées** (§3.8) : son invariance est **essayée** par le banc
  préparatoire (Q-ECS11 : même résultat au bit près à 16 et 256 Kio, à 1 et 8 threads, sur
  1 000 000 et 4 000 000 de lignes), sur une colonne nue, pas sur plusieurs archétypes ni avec
  des lignes filtrées ; le test d'invariance de L5 le reprend dans le monde.
- **La tranche suivie** (comparaison et sélection sans branche) : son code machine est lu dans le
  banc (vectorisée pour `Position` et pour une pose `f64` avec quaternion, à condition de
  comparer les champs sans court-circuit et les motifs de bits, voir ci-dessus pour le commit) ;
  la tranche suivie d'un type suivi **par bloc** (§3.6) n'a pas été mesurée : son coût est attendu
  au plus celui de la tranche suivie mesurée, puisqu'elle n'écrit pas de marque de ligne,
  `bench/ecs-changement` le dira.
- **Flecs** n'a été lu que par sa page de publication (version 4.2.0) et par le registre ; ses
  cases « non vérifié » du §10 le restent.
- **`bevy_ecs`** : l'ordre de ses files de commandes parallèles a été lu en partie
  (`ParallelCommands` applique ses files de threads l'une après l'autre) ; **`bevy_transform`** :
  le seuil de 30 % et l'option de 0.19 viennent de sa documentation et de son source publiés,
  pas d'une mesure.
- **Unity Entities** : lu dans sa documentation publique seulement.
- **Le coût réel des emprunts de la forme B** : mesuré par `prep-ecs` Q-ECS10, dans le bruit
  partout, sur une machine dont le bruit dépasse de loin le seuil de 1 % : le seuil n'est ni tenu
  ni démenti ; le banc « emprunts » de `ordonnanceur.md` le vérifiera.
- **La taille d'un objet de jeu dans un jeu Unreal cuit** : `[à vérifier]` dans la spec ;
  aucun choix n'en dépend.

