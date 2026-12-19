# PNJ, navigation et foules — 10. Stack, 12. tests et bancs, 13. écarts et questions, 14. lots (partie 6/6)
Index : [Sommaire et validation](003-pnj-navigation-et-foules-sommaire-et-validation.md)

## 10. Stack et dépendances

| Dépendance | Version (2026-12-19) | Licence | Usage | Décision |
|------------|----------------------|---------|-------|----------|
| `rerecast` | 1.0.0 | MIT OU Apache-2.0 | génération des tuiles (§3.11) | candidate : gardée, adaptée ou réécrite selon `nav-generation` ; vérifiée par `deny.toml` au lot L2 |
| `polyanya` | 0.18.0 | MIT OU Apache-2.0 | recherche à angles libres dans une tuile (§3.14) | candidate, choisie par `nav-chemins` contre A\* et tirage de fil |
| `tract-onnx` | 0.23.12 (2026-12-18) | MIT OU Apache-2.0 | inférence des politiques apprises (§3.39) | candidate, choisie par `pnj-politique` |
| `burn`, `candle-core` | 0.22.1, 0.11.1 | MIT OU Apache-2.0 | inférence (comparateurs) ; `burn` candidat pour l'outil d'entraînement hors du jeu | choix par `pnj-politique` |
| `rkyv` | celle du dépôt | MIT | tuiles cuites | déjà au dépôt |
| `dodgy_2d`, `dodgy_3d` | 0.5.5, 0.5.2 | MIT OU Apache-2.0 | comparateurs d'évitement | bancs seulement, jamais dans le moteur livré |
| Recast C++ | 1.6.0 (2023-05-21) | Zlib | comparateur de génération | banc seulement ; aucun lien au moteur (« Tout en Rust ») |
| `landmass` 0.9.4, `oxidized_navigation` 0.12.0 | — | MIT OU Apache-2.0 | — | rejetées (liées à leur moteur, §11) ; lues comme idées |

Aucune dépendance GPL, LGPL, MPL ou CDLA. Le reste vient du dépôt (`t3dd_math`, ECS, 027, 030).

## 12. Plan de tests et de mesures

### 12.1 Essais (un par promesse ; noms en anglais)

| Essai | Lot | Ce qu'il prouve |
|-------|-----|-----------------|
| `agent_takes_smallest_fitting_profile` | L1 | règle des profils (§3.9) |
| `far_from_origin_paths_are_exact` | L2 | D12 (§3.10) |
| `bake_rebuilds_only_changed_tiles` | L2 | D10 (§3.11) |
| `baked_tile_loads_without_copy` | L2 | D13 |
| `mixed_resolution_tiles_connect` | L2 | précision par tuile (§3.10) |
| `generated_links_are_traversable` | L3 | liens générés rejoués par une capsule (§3.15) |
| `link_state_change_rebuilds_no_tile` | L3 | T-IA-6, T-NON-13 |
| `still_world_rebuilds_no_tile` | L4 | D16 (§3.18) |
| `rebuild_never_blocks_step` | L4 | DEC-357 : pire pas inchangé pendant 100 corrections |
| `nav_query_allocates_nothing` | L5 | D4 |
| `paths_are_shared_for_same_goal` | L5 | §3.13 |
| `every_outcome_is_reported` | L5 | §3.17 : une mire par issue |
| `hierarchical_path_within_bound_of_flat` | L5 | §3.14 : écart publié, borne du banc |
| `npc_walks_around_a_wall` | L6 | EX-24 de Trillion3D |
| `crowd_never_queries_synchronously` | L6 | `PNJ-F10` |
| `decisions_same_on_1_and_n_workers` | L7 | §3.38 |
| `level_change_never_teleports` | L8 | §3.26 |
| `idle_npc_costs_no_work` | L9 | D16 |
| `memory_key_resolved_at_load` | L9 | `PNJ-F8` |
| `program_reload_keeps_npc_state` | L9 | D10 |
| `decision_replay_is_identical` | L9 | T-IA-10 |
| `npc_step_allocates_nothing` | L9 | D4 |
| `hearing_respects_closed_doors` | L10 | `PNJ-F3` (mire « mur ») |
| `prediction_stays_on_navmesh` | L10 | prédiction (§3.34) |
| `claim_is_atomic_under_contention` | L11 | `PNJ-F11` |
| `lanes_follow_navmesh_changes` | L12 | `PNJ-F13` |
| `seeded_crowd_same_on_two_machines` | L12 | T-IA-8 |
| `npc_snapshot_resumes_identically` | L14 | §3.38 |
| `learned_policy_runs_in_one_batch` | L19 | inférence en lot sous le budget (§3.39) |
| `learned_policy_same_on_replay` | L19 | déterminisme de la politique |
| `volume_path_avoids_obstacles` | L20 | §3.40 |
| `crowd_gpu_never_read_in_same_step` | L15 | D3 (le chemin reste éteint) |
| `every_crowd_variant_is_prepared_at_load` | L15 | D6 |
| `editor_panel_calls_only_commands` | L16 | §9 |

### 12.2 Mires (crate `t3dd_test_scenes_npc`)

`mires-pnj-mur` (un PNJ contourne un mur) ; `mires-pnj-place` (place de ville, 1 000 figurants, 20
gardes) ; `mires-pnj-goulet` (sortie de stade, 5 000 agents vers une porte) ; `mires-pnj-immeuble`
(étages, escaliers, ascenseur à capacité) ; `mires-pnj-monde-ouvert` (cellules qui entrent et
sortent, tuiles calées) ; `mires-pnj-chantier` (obstacles posés et retirés en jeu) ; `mires-pnj-
infiltration` (gardes, bruits, portes). Exemple livré : `examples/p6d-foule` (brief).

### 12.3 Bancs

Un banc à la fois, sur la machine de mesure ; chiffres publiés avec machine, commande et commit.

| Banc | Dossier | Mesure | Cible (à confirmer par le banc) | Promesse |
|------|---------|--------|---------------------------------|----------|
| B-pnj-1 | `bench/foule-120` | 99,9e centile du pas à 120 Hz ; temps par famille ; PNJ par niveau ; mémoire par PNJ ; accélération 1 à N cœurs | pas jamais au-dessus du budget de l'IA ; ≥ 10 000 PNJ au niveau 2 et ≥ 200 aux niveaux 0-1 sur la machine de mesure (Q-PNJ-2) | DEC-171, D2, D15 |
| B-pnj-2 | `bench/nav-generation` | temps d'une tuile, taille cuite, taille des voxels, contre Recast C++ | au moins égal à Recast C++ par tuile ; fixe `nav.tile.size_m` | T-IA-4 |
| B-pnj-3 | `bench/nav-chemins` | chemins par seconde, temps d'un chemin de 2 km, écart à l'optimal, mémoire ; candidats : A\*, Polyanya, étiquetage par concentrateurs euclidien, bases de chemins compressées (tuiles non corrigées) ; chemins en volume | 2 km sous 1 ms de calcul ; écart publié | `NAV-F3`, `NAV-F5` |
| B-pnj-4 | `bench/nav-mise-a-jour` | temps d'une correction de tuile, par précision (basse, normale, haute) ; pire pas pendant 100 corrections | pire pas inchangé ; correction au moins 3 fois plus rapide qu'une tuile entière | DEC-357, `NAV-F1` |
| B-pnj-5 | `bench/nav-champs` | temps d'un champ, mémoire, contre N chemins | gain dès `crowd.flow.auto_min_agents` agents | §3.22 |
| B-pnj-6 | `bench/evitement` | agents par ms (ORCA, positions, dynamique projective, léger) ; cas difficiles de Chen et Weiss (croisement, dépassement, flux opposés, goulet) ; débit d'un goulet contre la loi de temps de collision | ≥ ORCA de `dodgy_2d` par cœur ; débit dans l'écart publié des mesures de piétons | `NAV-F2`, T-IA-5 |
| B-pnj-7 | `bench/perception` | retard de détection, coût par garde, coût par bruit | 200 gardes sous le budget ; coût de l'ouïe linéaire | `PNJ-F3`, `PNJ-F4` |
| B-pnj-8 | `bench/pnj-decision` | décisions par seconde et par cœur ; allocations | zéro allocation | `PNJ-F5`, D4 |
| B-pnj-9 | `bench/pnj-photo` | octets par pas de réseau pour 10 000 et 100 000 PNJ ; taille et temps d'une photo | foule semée sous 1 % des octets d'une réplication par agent | T-IA-8, `PNJ-F12` |
| B-pnj-10 | `bench/pnj-langage` | latence et tenue de la liste fermée | après P8 | DEC-172 |
| B-pnj-12 | `bench/pnj-politique` | temps d'inférence par PNJ en lot (1, 100, 10 000 PNJ) pour `tract-onnx`, `burn`, `candle-core` ; allocations | 1 000 PNJ d'une politique sous le budget de `npc_decide` ; zéro allocation au pas | §3.39 |
| B-pnj-11 | `bench/cmp-pnj-foule` | même place peuplée dans Unreal (Mass, arbre de comportement) et ici, même machine : temps de processeur de l'IA, images par seconde | au plus 50 % du temps d'Unreal (C-10) | §1 |

Critères C-1 (carte des crates), C-2 (aucune allocation chaude), C-5 (déterminisme), C-6 (rien ne
bloque), C-8 (tout pilotable), C-9 (tout réglable) : vérifiés par les essais ci-dessus et les
contrôles du dépôt.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief

| Écart | Pourquoi |
|-------|----------|
| quatre designs prévus, un seul ici | DEC-357 et DEC-360 font une spec « PNJ, navigation et foules » ; les quatre crates restent séparées et le découpage en lots suit les quatre sujets |
| crate `t3dd_crowd` porte aussi les niveaux et le marché | le marché décide la foule autant que la décision ; il lit et écrit les colonnes de la foule |

### 13.2 Demandes aux autres specs

| # | À qui | Demande | Bloque quoi | Repli |
|---|-------|---------|-------------|-------|
| R-PNJ-1 | 372 (en écriture) | l'index de cases unique du monde, avec la taille de case et l'accès « qui est dans cette case » en lot | perception, évitement, objets intelligents | aucun : DEC-334, DEC-362 le posent déjà |
| R-PNJ-2 | 372 | les événements d'activation et de désactivation de cellule (T-MON-6), la grille de cellules multiple de `nav.tile.size_m`, et le graphe de routes par cellule (T-MON-14) | chargement des tuiles, voies | tuiles chargées par distance au joueur, signalé |
| R-PNJ-3 | 027 | la forme allégée de personnage de la foule (D-14, déjà écrite) ; un mode cinématique le temps d'un lien | niveau 1, liens | personnage complet |
| R-PNJ-4 | 019 | lire `MoveIntent` (vitesse, cap, posture) pour `CrowdClipTable` et la trajectoire ; l'importance d'écran par `AnimViewers` | foule animée, marché | aucune animation de foule |
| R-PNJ-5 | 020 | lire `ZoneGraph` publié (déjà demandé par 020) | — | — |
| R-PNJ-6 | 029 | inscrire les prédicats d'IA comme sources de conditions ; les tâches du jeu comme `NpcTask` ; le dialogue par modèle de langage par §3.37 | programmes du jeu | programmes en Rust seul |
| R-PNJ-7 | 028 | répliquer l'état des liens, carrefours et réservations ; la foule par graine | multijoueur | — |
| R-PNJ-8 | 365 | les vues et catégories du §9 « Dans l'éditeur » ; la trace dans le journal visuel | débogage | `npc.trace.read` seul |
| R-PNJ-9 | 030 | `nav_geometry(cell)` (déjà `R-TV-13`) et un événement « terrain changé » par boîte | tuiles du terrain | correction par cellule entière |
| R-PNJ-10 | 367 | une séquence qui prend un PNJ pose `NpcScripted` à son point déclaré | cinématiques | — |

### 13.3 Risques

| # | Risque | Parade |
|---|--------|--------|
| R-1 | `rerecast` trop lent ou mal adapté à la correction en jeu | réécriture de l'étape fautive, chiffres de `nav-generation` à l'appui |
| R-2 | chemins à deux niveaux trop éloignés de l'optimal | dernier tronçon plat ; écart publié ; seuil `nav.paths.flat_below_m` |
| R-3 | brevets : US 10,702,778 (correction de maillage), US 8,810,590 (foule sur la carte), US 12,403,402 (parole vers réseau de tâches) | DEC-172 : le conseil relit **avant le code** des lots L4, L15 et du modèle de langage ; d'ici là, liens à état seuls, chemin de la carte éteint, aucune parole brute vers un plan ; si le conseil refuse, repli écrit et retour au mainteneur |
| R-4 | marché instable (PNJ qui changent sans cesse de niveau) | hystérésis, cadence 30 Hz, essai `level_change_never_teleports` |
| R-5 | 372 n'est pas encore écrite | les demandes R-PNJ-1 et R-PNJ-2 sont minimales et suivent DEC-334, DEC-362 |
| R-6 | foule dense instable avec ORCA | réalisation « positions » ; banc `evitement` |

### 13.4 Questions au mainteneur

| # | Question | Recommandation (en premier) | Autres choix | Tranché le 2026-12-19 (DEC-367) |
|---|----------|-----------------------------|--------------|---|
| Q-PNJ-1 | Le planificateur hiérarchique dans la première version ? | **Oui, en module éteint** (lot L13) : il sert les jeux d'infiltration et de stratégie, il ne coûte rien éteint | le reporter après P8 | oui, dans un module éteint |
| Q-PNJ-2 | Cible de foule des bancs sur la machine de mesure ? | **≥ 10 000 au niveau 2, ≥ 200 aux niveaux 0-1, à 120 Hz** : mieux que Hitman 2 et à hauteur d'AC Unity, avec le budget | viser 50 000 au niveau 2 ; ne fixer aucune cible et publier seulement | 10 000 personnages en foule et 200 de près, à 120 images par seconde |
| Q-PNJ-3 | La circulation des véhicules (flux, agrégé, simulé) : ici ou dans 372 ? | **Ici** (lot L12) : elle partage voies, carrefours, graines et marché avec les piétons ; 372 fournit les routes | dans 372 ; dans une spec « véhicules » à part | dans la spec 373 |

Choix faits sans le mainteneur (DEC-090), à confirmer : un seul design pour quatre sujets (DEC-357,
DEC-360) ; `nav.rebuild.enabled` vrai par défaut sous réserve du conseil (DEC-357 contre DEC-172 :
le code attend le conseil, le défaut suit DEC-357).

## 14. Découpage en lots

Chaque fichier a un seul lot propriétaire. Réglages et commandes par lot : `src/settings/<lot>.rs`,
`src/commands/<lot>.rs` de la crate du lot. Les lots L4, L15 et le futur lot du modèle de langage ne
partent qu'après la relecture des brevets (DEC-172).

| Lot | Contenu | Fichiers possédés | Lignes de déclaration ajoutées ailleurs | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------------------------------------|-----------|----------------|
| `pnj-navigation-et-foules-L1-socle` | crates, modules, profils, composants, familles déclarées vides, commandes `*.status` | `t3dd_nav/src/{lib,module,profiles,components}.rs`, `t3dd_crowd/src/{lib,module,components}.rs`, `t3dd_ai/src/{lib,module,components}.rs`, `t3dd_npc_language/src/lib.rs`, `src/settings/l1.rs`, `src/commands/l1.rs` des quatre crates | carte des crates (`docs/regles/16-…`), `Cargo.toml` de l'espace | design validé | contrôles verts ; `agent_takes_smallest_fitting_profile` |
| `pnj-navigation-et-foules-L2-cuisson` | génération des tuiles, empreinte, rkyv, voxels compacts, `NavSurface` | `t3dd_nav/src/{gen,bake,tile,voxels,surface}.rs` | inscription du cuiseur dans P4 | L1 | essais du L2 ; `nav-generation` publié |
| `pnj-navigation-et-foules-L3-liens` | liens posés et générés, état, capacité, réservation | `t3dd_nav/src/links/*.rs` | — | L2 | `generated_links_are_traversable`, `link_state_change_rebuilds_no_tile` |
| `pnj-navigation-et-foules-L4-correction` | tuiles sales, correction en fond, publication, obstacles | `t3dd_nav/src/rebuild/*.rs` | — | L2 ; relecture des brevets | `still_world_rebuilds_no_tile`, `rebuild_never_blocks_step` ; `nav-mise-a-jour` publié |
| `pnj-navigation-et-foules-L5-chemins` | requêtes, file, deux niveaux, issues, composantes | `t3dd_nav/src/{query,queue,hierarchy,outcome}.rs` | — | L2 | essais du L5 ; `nav-chemins` publié |
| `pnj-navigation-et-foules-L6-suivi` | couloir, `MoveIntent`, branchement au personnage de 027 et à 019 | `t3dd_crowd/src/{follow,intent}.rs` | lecture de `MoveIntent` dans 027 et 019 (une ligne d'inscription chacun) | L5 | `npc_walks_around_a_wall`, `crowd_never_queries_synchronously` |
| `pnj-navigation-et-foules-L7-evitement` | ORCA à formes, léger, positions (module `crowd_dense`) | `t3dd_crowd/src/avoid/*.rs` | — | L6 | `decisions_same_on_1_and_n_workers` ; `evitement` publié |
| `pnj-navigation-et-foules-L8-niveaux` | marché, importance, niveaux, promotion, simulation lointaine | `t3dd_crowd/src/{levels,market,far}.rs` | — | L6 | `level_change_never_teleports` ; `foule-120` premier chiffre |
| `pnj-navigation-et-foules-L9-decision` | programme, utilité, emplois du temps, mémoire, trace, rejeu | `t3dd_ai/src/{program,utility,schedule,memory,trace}/*.rs` | sources de conditions inscrites à 029 | L1 | essais du L9 ; `pnj-decision` publié |
| `pnj-navigation-et-foules-L10-perception` | vue, ouïe, zones et portails, autres sens, rumeurs | `t3dd_ai/src/perception/*.rs`, `t3dd_nav/src/zones.rs` | lecture de `ZoneGraph` par 020 | L5, L9 | `hearing_respects_closed_doors` ; `perception` publié |
| `pnj-navigation-et-foules-L11-objets` | objets intelligents, places, réservations, requêtes de lieux | `t3dd_ai/src/{smart_objects,place_query}/*.rs` | — | L9, L10 | `claim_is_atomic_under_contention` |
| `pnj-navigation-et-foules-L12-voies` | voies, carrefours, population semée, circulation (flux à simulé), champs de flux | `t3dd_crowd/src/{lanes,crossings,population,traffic,flow}/*.rs` | — | L8 | `lanes_follow_navmesh_changes`, `seeded_crowd_same_on_two_machines` ; `nav-champs` publié |
| `pnj-navigation-et-foules-L13-plan` | planificateur (module `npc_plan`) et comportements de base (`npc_basics`) | `t3dd_ai/src/{plan,basics}/*.rs` | — | L9 ; Q-PNJ-1 | essais du planificateur |
| `pnj-navigation-et-foules-L14-reseau` | réplication, photo, graines | `t3dd_ai/src/net.rs`, `t3dd_crowd/src/net.rs` | inscriptions de réplication dans 028 | L8, L9 | `npc_snapshot_resumes_identically` ; `pnj-photo` publié |
| `pnj-navigation-et-foules-L15-carte` | évitement et champs sur la carte (module `crowd_gpu`), éteint | `t3dd_crowd/src/gpu/*.rs`, nuanceurs Slang du module | passes déclarées au graphe de rendu | L7 ; relecture des brevets | essais du L15 ; chemin toujours éteint |
| `pnj-navigation-et-foules-L16-editeur` | panneau « IA », vues de 365, outil « chemin d'essai », mires | `t3dd_editor/src/ai_panel.rs`, `t3dd_test_scenes_npc/**`, `examples/p6d-foule/**` | vues et catégories au catalogue de 365 | L5, L8, L9 | `editor_panel_calls_only_commands` ; essai de chaque commande |
| `pnj-navigation-et-foules-L17-mesures` | bancs B-pnj-1 à B-pnj-9 et B-pnj-11 ; défauts « à mesurer » écrits au §9 | `bench/{foule-120,nav-*,evitement,perception,pnj-*,cmp-pnj-foule}/**` | table des réglages de ce design | L2 à L14 | chiffres publiés ; défauts écrits |
| `pnj-navigation-et-foules-L19-apprentissage` | module `npc_learned` : tâche « politique apprise », observations, inférence en lot, enregistrement de démonstrations ; outil d'entraînement hors du jeu (imitation puis renforcement) | `t3dd_ai/src/learned/*.rs`, `tools/t3dd_learn_tool/**`, `bench/pnj-politique/**` | inscription du modèle ONNX comme donnée cuite (P4) | L9 | `learned_policy_runs_in_one_batch`, `learned_policy_same_on_replay` ; `pnj-politique` publié |
| `pnj-navigation-et-foules-L20-volume` | module `nav_volume` : octree de voxels creux, chemins et évitement en volume, liens d'envol | `t3dd_nav/src/volume/*.rs` | — | L5, L7 ; tardif, après L17 | `volume_path_avoids_obstacles` ; chemins en volume dans `nav-chemins` |

Le lot du modèle de langage (`pnj-navigation-et-foules-L18-langage`) vient après P8 et la relecture
des brevets ; il s'inscrit au plan à son départ.
