# 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 1/3)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures préparatoires (DEC-223, qui remplace l'ordre
de DEC-107 ; DEC-128, lue avec DEC-130, reste la règle du second tour). Chaque point qui attendait une
mesure porte ici **le défaut que le code prend en attendant**, **le banc qui tranchera** et **la règle
qui choisira** : sauf mention, DEC-103 et DEC-130, l'option plus rapide au-delà du bruit de la règle
commune l'emporte, sans seuil relatif, et dans le bruit le défaut reste. Chaque défaut est un réglage
déclaré, ou une forme cachée derrière une interface interne de la crate (DEC-105) : changer d'option
plus tard est une précision qui change une valeur ou l'intérieur d'un module, jamais l'API ni le code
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
| TM-E7 | clé de cellule et son index (DEC-217, T-MON-1) | `CellKey` sur 64 bits (6/20/18/20), option `cell-key-128` ; index en table triée (§3.19, §3.22.1) | `prep-monde-cle` (fiche écrite, banc pas écrit) | DEC-217 : confirmée ou changée par précision ; la table de hachage seulement si elle gagne la vitesse au-delà du bruit ; si elle la gagne au prix de plusieurs fois la mémoire, la question va au mainteneur |
| TM-E8 | les bancs de l'étude, B1 à B9, et `prep-grande-maquette` (fiches écrites, bancs pas écrits) | B1 : TM-E5 ; B2 : chemins par bloc des opérations en masse ; B3 : photo hybride, `ecs.rollback.block_copy_margin` = 1 ; B4 : `group_by` gardé, la phase par clé de groupe ou par colonne d'un octet au choix du module ; B5 : identité entre architectures (une vérification en CI) ; B6 : constat du code machine ; B7 : magasin de paires ; B8 : positions `f64` absolues ; B9 : témoin « `hecs` + nos marques », lu avec TM-E1 ; grande maquette : `GlobalPlacement` gardé pour toute racine | chaque banc nommé | les règles de `etude-p1-ecs.md` §7 lues avec DEC-130 : la forme en place reste, sauf gain au-delà du bruit ; B5 bloque sur un bit d'écart ; B8 et la grande maquette ne rouvrent la forme que par précision |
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
n'attend plus un banc. Si TM-E1 fait basculer le stockage après L3, la précision ne reprend que
`src/storage/**` et ses tests, et la clé `hecs` est écrite par
`core-L0b` (ou par un correctif de la même main, si `core-L0b` est déjà fusionné).

### Quatrième passe de la précision (2026-11-19) : relecture de cohérence, ce qui a changé, et où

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

### Troisième passe de la précision (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-206 ; les familles T-AUD, T-UI, T-MON,
T-EFX et T-JEU de `docs/regles/03-techniques-de-pointe/00-sommaire.md` ; les études `etude-audio.md`,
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

### Seconde passe de la précision (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-144, DEC-145, DEC-148, DEC-150 à DEC-152,
DEC-154, DEC-172, DEC-174, DEC-176, DEC-180, DEC-181 ; les lignes T-ECS-1 à T-ECS-10, T-PIL-5,
T-PIL-8, T-IO-3, T-IA-8 de `docs/regles/03-techniques-de-pointe/00-sommaire.md` ; les parties « P1 » des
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
`docs/regles/03-techniques-de-pointe/00-sommaire.md` : il n'entre pas, et l'ordonnancement selon les conflits reste
celui de `ordonnanceur.md`. Le témoin « bit sale qui remonte » de Bevy dans `bench/ecs-hierarchie`
(étude, L7) est ajouté aux charges du banc par L9, sans changer la règle de §3.12.

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/001-chantier-reseau.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/002-chantier-serveurs.md`, l'étude
`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`. Le design reste `SOUMIS`.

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
| lots | `ecs-L3`, `L4`, `L5`, `L6`, `L8` complétés (sans code d'option) ; **deux lots neufs** : `ecs-L10` (la mécanique sous l'option `rollback`) et `ecs-L11` (banc `bench/ecs-instantane`) | §14 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` |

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
| Q4, **lectures de l'architecte, confirmées par le mainteneur le 2026-11-18 (DEC-128)** (DEC-114 ne les disait pas) | (a) la même bascule au-delà de 25 % sur un changement de structure ; (b) si aucune candidate admissible ne fait mieux que notre témoin optimisé, notre stockage reste et l'écart est publié ; (c) un tour d'optimisation et une seconde mesure avant la bascule, puis la candidate admissible la plus rapide sur l'opération en cause, si elle n'est pas plus lente de plus de 10 % sur les autres | §10 (« Rapide », « Si le seul stockage bascule »), §12 (Q-ECS1), §13 (risques) ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (Q-ECS1) |
| Q5 (DEC-115) : possession partagée d'infrastructure admise à trois conditions ; règle amendée | plus d'écart à la règle ; la part de stockage cite la règle | §3.9 (« La part de stockage »), §7 (D1) |
| `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §4 (points 2, 7, 9, 13, 18, 19), décisions de l'agent qui conduit le chantier | dépendances nommées par lot (`core-L*`, `ordonnanceur-L3`, `reglages-L1`, `reglages-L4`, `commandes-L1`, `L2`, `core-L7`) ; `ecs-L5` dépend de `commandes-L1` ; `ecs-L8` de `reglages-L4` et de `core-L7`, propriétaire de l'exemple, qui crée la coquille `world_demo/` ; `ecs-L3` déclare dans le manifeste toutes les dépendances de L4 à L8 et dépend de `core-L5` ; clés de `[workspace.dependencies]` écrites par `core-L0` et `core-L0b` seulement (l'inscription I1 par l'agent qui conduit tombe), L2 et L3 attendent `core-L0b` ; renvoi faux aux « `lib.rs` vides du lot L0 de `core.md` » retiré | §14, §3.9 (forme B, bibliothèque), §13 (réponses à `ordonnanceur.md`, point 8) |
| Lecture de conformité courte, point 9 (crates neuves de P1) | la ligne d'`ecs-L3` dit que les six crates neuves de P1 sont attendues par leur lot ; vérifié : le manifeste n'en nomme que deux, `t3dd_collections` (`core-L4`, par L1) et `t3dd_journal` (`core-L5`, déjà dépendance de L3) | §14 (L3) |
| DEC-116 : un nouveau jeu avance 120 fois par seconde | exemple du budget de chargement recalculé à 120 ; `ecs.log.retained_ticks` (`auto`) vaut 32 pas à 120 au lieu de 16 à 60, la même durée (environ 267 ms) ; le plafond `ecs.log.max_bytes` n'est pas atteint plus souvent si les changements suivent le temps, deux fois plus tôt s'ils sont les mêmes à chaque pas (`bench/ecs-structure` le dépassait déjà à 60) ; aucune règle ne change (budgets en fraction du pas, rétention en pas) | §9 (`ecs.apply.batch_budget_fraction`, `ecs.log.retained_ticks`, réglages retirés) |
| **Résultats de `prep-ecs`** (`bench/resultats/P1/prep-ecs.json`, commit `4979a19`, Rust 1.100.0, 2026-11-18, machine pas au repos ; règles de la demande appliquées) | **Q-ECS1** : notre témoin est hors du seuil de DEC-114, au-delà du bruit (lecture par handle 1,85 à 2,37 fois `hecs`, parcours à 4 000 000 d'entités 1,6 à 1,8 fois) : DEC-114 s'applique, `hecs` est la candidate ; le tour d'optimisation et la seconde mesure avant la bascule, décidés ensuite (question 6 (a), DEC-128) ; la pose de la classe en A7 est gardée dans le verdict (dans le bruit, sans effet) ; **Q-ECS3** : `ecs.change.default_tracking = chunks`, marques de ligne d'office pour les types répliqués, spatiaux et `authored` ; **Q-ECS7** : positions `f64` en une colonne ; **Q-ECS8** : budget de dérivation = `serde`, 11,1 ms par type ; **Q-ECS11** : `ReduceInOrder` par paires, niveau par niveau, identique au bit près et 7 fois plus rapide qu'une somme en suite ; **Q-ECS5, Q-ECS6** : rien ne change pour `ordonnanceur.md` ; **Q-ECS4** à 0 % : 0,77 ns pour 10⁶ entités ; **Q-ECS9** publié ; **dans le bruit, défaut écrit gardé** (question 7) : fraction ½ (Q-ECS2), tranche suivie (Q-ECS3 (1)), forme des marques à 1 % (Q-ECS4), forme B (Q-ECS10) ; deux questions nouvelles au mainteneur (6 et 7), répondues (a) le 2026-11-18 (DEC-128, ligne suivante) ; demandes à `frame.md` et `ordonnanceur.md` ci-dessous | en-tête, §1, §2 (Q-12, EX-24, Q-16), §3.4, §3.5, §3.6, §3.8, §3.9, §3.11, §3.12, §6.1, §6.6, §7, §8, §9, §10, §11, §12 (« Résultats »), §13, §14 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` |
| **Réponses du mainteneur aux questions 6 et 7 (2026-11-18, DEC-128)** | conseil suivi, (a) et (a) : un second tour de `prep-ecs` après correction de la maquette, puis `hecs` si l'écart reste au-delà de 10 % sur une opération courante ou de 25 % sur un changement de structure, sinon le nôtre ; les quatre points dans le bruit gardés et remesurés ; lectures (a), (b), (c) de Q-ECS1 confirmées ; consigne du second tour écrite dans la demande ; le design attend ce second tour pour être représenté (DEC-107) | en-tête, §3.1, §3.5, §10 (« Rapide »), §11, §12 (« Résultats », second tour), §13 (questions 6 et 7, risques, ce qui attend), §14 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (« Second tour (DEC-128) ») |
| **DEC-130 (2026-11-18) : tout gain lisible compte, plus de seuil de 10 % ni de 25 %** | DEC-114 et DEC-128 relus : `hecs` est pris s'il est plus rapide au-delà du bruit sur une opération courante, quelle que soit la taille du gain, sauf si une combinaison garde les gains des deux ; la lecture (a) perd son seuil de 25 %, les gains sur la structure se traitent par combinaison ; au premier tour, T1 est derrière au-delà du bruit sur 10 lignes courantes (6 sous l'ancienne lecture), devant sur aucune ; les seuils relatifs des autres règles (5 %, 10 %, 90 %, 1,3 fois, 1 %, 1,5 fois) retirés et chaque règle relue (§12, « Ces règles, lues avec DEC-130 ») ; Q-ECS7 rouvert (trois colonnes gagnent la distance à 65 536, au-delà du bruit) et remesuré au second tour ; la vérification de `bench/ecs-hierarchie` lue sans marge ; budgets absolus gardés (1 µs à 0 %, budget de `serde`, C-1, C-2, C-4) ; deux risques (§13) | §3.1, §3.5, §3.9, §3.12, §9, §10 (« Rapide », lectures (a), (b), (c)), §11, §12 (règles, résultats, second tour), §13 (réponses, risques, question 6), §14 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (« Second tour (DEC-128) ») |

### Demandes nées de `prep-ecs` aux autres designs

| À | Demande | Pourquoi |
|---|---------|----------|
| `frame.md` (§3.9, extraction) | déclarer `tracking = rows` sur les types qu'il filtre ligne par ligne par `AnyRowsChanged` et qui ne sont ni répliqués, ni spatiaux, ni `authored` au sens du §3.6 (`LatePresented`, `CpuInterpolated`) ; `GlobalPlacement` est suivi par ligne d'office | `ecs.change.default_tracking` vaut `chunks` (Q-ECS3, partie 2) : sans déclaration, son filtre verrait tout le bloc changé |
| `ordonnanceur.md` (§3.7, §9, §12) | information, rien à changer : `task.min_blocks_per_batch` garde 1 (Q-ECS5 : 8 blocs à 16 Kio, 1 à 256 Kio, dans le bruit) ; plages contiguës (Q-ECS6 : entrelacement 0,87 à 1,15 fois, dans le bruit) ; emprunts de la forme B dans le bruit, seuil de 1 % à vérifier sur son banc « emprunts » sur une machine calme (Q-ECS10) | les questions Q-ECS5, Q-ECS6 et Q-ECS10 sont des informations pour lui |

