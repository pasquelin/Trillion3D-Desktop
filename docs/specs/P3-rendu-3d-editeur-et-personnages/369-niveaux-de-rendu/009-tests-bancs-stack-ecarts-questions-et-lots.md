# Niveaux de rendu — 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes, questions ; 14. Lots

Index : [Sommaire et validation](004-niveaux-de-rendu-sommaire-et-validation.md)

## 10. Stack et dépendances

**Aucune dépendance tierce nouvelle.** La table de politique se lit par le lecteur TOML que `163` emploie
déjà (`toml_parser`, `toml_edit`) ; les faits viennent de `163` et `010` ; les mesures de `032` et
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`.

| Besoin du moteur (et le chantier où il arrive) | Candidate A : lecteur de `163` | Candidate B : format à nous | Si cela manque : ce que coûte de le compléter |
|---|---|---|---|
| lire et valider la table de politique (P3) | offert | absent | rien : A suffit |
| écrire une ligne candidate (outil de mesure, P3) | offert (`toml_edit`) | absent | rien |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|---|---|---|---|---|---|
| aucune nouvelle | — | — | — | — | — |

### Frontières non Rust

Aucune. Les signaux de chaleur et de budget de mémoire sont lus par `010` et `t3dd_topology` (`163`
§3.6), dans leurs crates-frontière existantes.

## 12. Plan de tests et de mesures

### 12.1 Critères

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---|---|---|---|
| `C-1` | graphe des crates, aucune générique publique | `dev.crate_graph.check` | passe |
| `C-2` aucune allocation | régulateur, plan de mémoire, règle de départ | `governor_step_allocates_nothing`, `memory_plan_allocates_nothing`, `start_rule_allocates_nothing` | 0 |
| `C-3` aucune compilation en jeu | bascule entre deux niveaux quelconques | `level_switch_compiles_nothing` ; `bench/niveaux-bascule` | 0 pipeline compilé |
| `C-5` rien ne change, rien ne coûte | vue figée, adaptation éteinte, module absent | `idle_levels_cost_nothing`, `levels_off_costs_nothing` | 0 tâche planifiée |
| `C-10` cadence | départ juste, adaptation, bascule | `bench/niveaux-depart`, `bench/niveaux-adaptation`, `bench/niveaux-bascule` | voir §12.3 |
| `C-11` image | qualité au même temps contre une baisse globale, et stabilité dans le temps des pas d'adaptation | `bench/niveaux-adaptation` : FLIP image par image contre la vérité du niveau choisi, et ColorVideoVDP (Mantiuk et coll., SIGGRAPH 2024) sur la séquence pour voir le scintillement d'un pas | FLIP moyen plus bas que la baisse d'un niveau entier, au même temps ; écart ColorVideoVDP d'un pas sous le seuil fixé par la fiche du banc |

### 12.2 Essais

| Essai | Ce qu'il prouve | Lot |
|---|---|---|
| `unknown_setting_in_a_level_does_not_compile` | une valeur de niveau nomme un champ réel (essai de compilation qui doit échouer) | L0 |
| `default_level_without_levels_does_not_compile`, `adapt_on_simulation_does_not_compile` | les refus de la dérivation (§3.5) | L0 |
| `group_profiles_are_built_from_declarations` | cinq profils par groupe, construits au gel | L0 |
| `unknown_group_is_refused_at_freeze` | liste fermée | L0 |
| `transient_entries_are_never_saved`, `transient_entries_are_removed_exactly` | R-NDR-2 | L0 |
| `levels_state_is_plain_data` | D1 | L1 |
| `every_level_setting_has_a_group`, `every_level_setting_is_read` | EX-13, EX-19 ; un lecteur par réglage | L1 |
| `every_level_profile_passes_its_checks` | `NDR-F12` | L1 |
| `monotone_settings_never_go_down_with_the_level` | `NDR-F13` | L1 |
| `masked_value_names_its_source` | EX-12 | L1 |
| `game_reads_the_group_level` | ressource `RenderLevels` | L1 |
| `level_values_match_the_spec_table` | déclaration et table de la spec identiques (par module, outil de `xtask`) | L1 (outil), chaque module |
| `start_level_is_chosen_before_the_first_image` | EX-3 | L2 |
| `unknown_machine_starts_medium` | DEC-363 | L2 |
| `auto_start_never_above_max`, `browser_start_never_above_web_cap` | §3.9 | L2 |
| `policy_row_with_unknown_fact_is_refused`, `policy_row_without_measure_refused_in_production` | `NDR-F11`, EX-17 | L2 |
| `why_names_the_deciding_fact_per_group` | EX-6 | L2 |
| `player_choice_survives_a_fact_change`, `policy_reload_keeps_the_player_choice` | EX-8 | L2 |
| `rechoice_waits_for_the_next_load` | §3.10 | L2 |
| `explain_matches_a_forced_machine` | `render.level.explain` = départ réel sous `setting.facts_override` | L2 |
| `power_source_change_rechooses_the_level`, `battery_row_is_used_on_battery` | réévaluation au branchement et au débranchement (§3.10) | L2 |
| `absent_object_costs_nothing`, `present_from_follows_the_group_level` | §3.5.1 (avec `014`, R-NDR-11) | L4 |
| `material_branch_is_resolved_at_preparation`, `every_reached_material_branch_is_in_the_inventory` | §3.5.2 (avec `015`, `018`, `013`, R-NDR-12) | L4 |
| `start_rule_allocates_nothing` | C-2 | L2 |
| `memory_plan_allocates_nothing` | C-2 | L3 |
| `flexible_reserves_trimmed_proportionally`, `fixed_reserve_over_envelope_refused` | §3.7 | L3 |
| `memory_settings_declare_a_category` | toute réserve de la carte qui dépend du niveau est comptée | L3 |
| `budget_drop_trims_without_losing_an_image` | §3.7 avec un budget relu plus bas | L3 |
| `only_changed_groups_are_rewritten` | `NDR-F10` | L4 |
| `pending_switch_keeps_old_level` | Q-10 | L4 |
| `level_switch_compiles_nothing`, `level_switch_does_not_stall_the_pipeline` | C-3, D3 | L4 |
| `same_level_writes_nothing` | INV-3 de `001` | L4 |
| `unbounded_has_no_scale_trick` | `NDR-F9` | L4 |
| `governor_step_allocates_nothing`, `governor_never_runs_in_a_frame_node` | C-2, D2 | L5 |
| `adapt_band_never_below_lower_level` | §3.12 | L5 |
| `adapt_never_touches_player_values` | choix explicite | L5 |
| `simulation_settings_are_never_adapted` | D12 | L5 |
| `one_step_per_period`, `no_reverse_step_within_hold` | aucune oscillation | L5 |
| `level_selector_never_changes_during_play` | brief de P3 | L5 |
| `power_layer_is_removed_exactly` | EX-18 | L5 |
| `proposal_never_applies_itself` | §3.14 | L5 |
| `idle_levels_cost_nothing`, `levels_off_costs_nothing` | C-5 | L5 |
| `film_does_not_touch_editor_levels` | EX-20 (avec `367`) | L4 |

### 12.3 Bancs

Chaque banc publie machine, commande et commit. La machine de mesure du moment (M2 Max, Metal, mémoire
unifiée) ne mesure ni carte séparée, ni petite carte, ni Vulkan, ni D3D12 : ce qui n'y tourne pas est
conçu sans être mesuré (DEC-148). Les seuils sont des **propositions** ; la fiche de chaque banc les fixe
avec le mainteneur (`docs/regles/05`).

| Banc | Question | Mesure | Compare à | Seuil proposé |
|---|---|---|---|---|
| `bench/niveaux-depart` | le départ évite-t-il les premières minutes hors budget ? | part des images hors budget pendant 120 s, scène de référence, par classe ; minimum de cadence | départ à `haut` partout (comportement d'Unreal : Epic) ; Unreal lui-même sur la même scène quand elle existe | au plus 1 % d'images hors budget ; Unreal au-dessus |
| `bench/niveaux-inconnus` | `moyen` tient-il sur une machine sans ligne ? | part des classes où `moyen` dépasse, par faits forcés et par machines réelles disponibles | départ plus bas | à rapporter au mainteneur ; DEC-363 fixe le défaut |
| `bench/niveaux-memoire` | l'enveloppe évite-t-elle la falaise ? | temps d'image et allocations refusées, budget abaissé par paliers jusqu'à la moitié (plafond posé sur la machine unifiée) | réserves fixes en Mio (comme Unreal) | 0 allocation refusée ; aucune image au-delà de 2 × le temps médian |
| `bench/niveaux-bascule` | la bascule coupe-t-elle une image ? | images perdues, pipelines compilés, temps jusqu'à « prêt », pour chaque couple de niveaux | changement de palier d'Unreal sur la même scène | 0 image perdue ; 0 pipeline compilé |
| `bench/niveaux-adaptation` | l'étage 2 aide-t-il sans osciller ni scintiller ? | images hors budget, pas par minute, FLIP au même temps, ColorVideoVDP (SIGGRAPH 2024) sur la vidéo d'un pas pour mesurer le scintillement dans le temps, sous charge en marches | `032` seul ; baisse d'un niveau entier ; résolution dynamique d'Unreal à son défaut | moins d'images hors budget que `032` seul ; au plus 1 pas par période ; aucun aller-retour plus court que la tenue ; un pas moins visible (ColorVideoVDP) que la baisse d'un niveau entier |
| `bench/niveaux-chaleur` | la couche de chaleur tient-elle la cadence ? | cadence et état thermique sur 15 minutes au moins (`003` R4) | sans la couche | minimum de cadence plus haut qu'en son absence (conçu sans être mesuré hors macOS) |
| `bench/niveaux-cout` | que coûte chaque niveau, par groupe ? | temps de carte par passe et mémoire, par niveau, par plateforme ; publié (EX-17) | tables de `015`, `024`, `030`, `032` | publication seulement |
| `bench/niveaux-politique` | combien de machines par classe pour une ligne fiable ? | écart entre deux mesures sur une même classe | bruit de mesure d'utilisateurs (`002` S67 : environ 12,5 %) | une ligne publiée avec au moins deux machines, écart dit |

### 12.4 Ce qui reste conçu sans être mesuré

Carte séparée, petite carte, Vulkan, Direct3D 12, consoles, téléphones, navigateur, signaux de chaleur
hors macOS. Les lignes de la table de politique pour ces classes restent vides tant qu'aucune machine de
la classe n'est mesurée : la règle y donne `moyen` (DEC-363), et `render.level.why` le dit.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles

| Écart | Coût | Suite |
|---|---|---|
| Le brief de P3 décrit Trillion3D : « en cours de jeu, les niveaux ne changent pas ; seules la résolution dynamique et la pression mémoire s'adaptent ». L'étage 2 fait glisser des réglages dans la bande sous le niveau | aucun pour le sélecteur, qui ne change jamais seul ; l'étage 2 ajoute une adaptation que T-REG-2 (MUST) demande | question A (§13.6) |
| Les réserves en Mio des tables voisines restent, bornées par l'enveloppe | aucune promesse retirée (DEC-264) ; un plafond plus bas que la table, dit | §3.7 |

### 13.2 Risques

| Risque | Moyen de le lever |
|---|---|
| table de politique pauvre au début (une seule machine de mesure) | règle « inconnue » à `moyen` ; `bench/niveaux-inconnus` ; lignes ajoutées par classe mesurée |
| brevets US 11,413,542 et US 9,811,874 (`002` §3.8, `005` §2.9) | voie différente écrite ; lecture complète par une personne qualifiée avant le lot L5 (question C) |
| R-NDR-2 refusée par `163` | l'étage 2 et la couche d'énergie restent bloqués et dits ; le reste du design ne change pas |
| une valeur interpolée hors des valeurs mesurées donne une image mauvaise | les pas restent dans la bande ; `bench/niveaux-adaptation` mesure FLIP ; un module peut refuser `adapt` |
| les profils du projet font monter l'inventaire de pipelines | `013` compte les variantes et le dit ; `render.levels.offered` retire des niveaux du menu sans les retirer de l'inventaire ; un projet peut retirer des valeurs de ses profils |
| budget de mémoire faux d'un pilote (`002` S32) | borné par la taille du tas (§3.7) |

### 13.3 Demandes aux autres designs

| N° | Envers | Demande | Lot | Repli si refusée |
|---|---|---|---|---|
| R-NDR-1 | `163` (réglages) | (1) attributs `levels(...)`, `default = level`, `monotone`, `adapt(step)`, `memory(category, class)` dans la dérivation `Settings` ; (2) profils de groupe construits des déclarations au gel ; (3) énumérations fermées `RenderLevel` et `LevelGroup` dans `t3dd_settings`, refus d'un groupe inconnu ; (4) `machine.index` devient `render.levels.policy_class` (DEC-363) | L0 | aucun : le design en dépend ; c'est une précision de mécanisme, pas une promesse retirée |
| R-NDR-2 | `163` | entrées **passagères** de la source session, marquées par leur auteur (`adapt`, `power`) : jamais sauvées, retirées exactement, sans effet sur une valeur dont la source effective est utilisateur ou session non passagère | L0 | étage 2 et couche d'énergie bloqués, dits |
| R-NDR-3 | `032` | ses réglages `upscale.*` à valeur par niveau déclarent le groupe `resolution` ; les valeurs restent celles de sa table (aucun chiffre venu d'ici) ; §3.42 renvoie à ce design pour l'étage 2 | lot de `032` | `group = none` : ces réglages ne suivent pas le niveau |
| R-NDR-4 | `010` | `gpu.mesh.mode` dans `detail`, `gpu.rays.mode` dans `indirect_light` (fin de `group = none`, amendement 10 ligne 16) | L8 | `group = none` reste ; ces deux réglages ne suivent pas le niveau |
| R-NDR-5 | `032`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | publier, sans dépendance de crate, une ressource de mesures par image : temps de carte, `fraction_pinned_low_ms`, temps du processeur par pas | L5 | étage 2 bloqué, dit |
| R-NDR-6 | `367` | condition de séquence sur le niveau d'un groupe ; le travail de film pose `render.level = render.levels.film_level` et `render.levels.adapt.enabled = false` à son étage | L4 | la condition attend ; le film pose déjà le niveau sans plafond (DEC-348) |
| R-NDR-7 | `013` | (1) accepter `reached_values` à l'inventaire ; (2) une requête « prêt pour ces valeurs » et une priorité haute | L4 | bascule écrite sans attente : risque de saccade, dit |
| R-NDR-8 | `015`, `016`, `017`, `024`, `026`, `027`, `028`, `030`, `370` et les specs à venir (cheveux, foules…) | chaque réglage à valeur par niveau déclare son groupe (§3.4), `adapt(step)` s'il est adaptable, `memory(category, class)` s'il est une réserve de la carte | lot de chaque module | le réglage garde son défaut unique |
| R-NDR-9 | `009-editeur` (lot L8) | lignes de la page « Niveaux » (« Dans l'éditeur ») | L7 | lecture par commandes seulement |
| R-NDR-10 | conducteur | la métadonnée `design` de `crates/t3dd_render_levels/Cargo.toml` pointe vers ce sommaire, pas vers `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | avant L1 | la porte de validation ne trouve pas le design |
| R-NDR-11 | `014` (rendu de la scène, propriétaire du tri des objets à dessiner) | champ `present_from` (niveau et groupe) dans les composants de rendu, lu par le tri : objet absent = aucun dessin, aucune ombre, aucune ressource demandée ; réglage `render.lod.min_detail` avec ses cinq valeurs dans sa table (§3.5.1) | lot de `014` | aucun contenu ne dépend du niveau ; parité avec Unreal manquante, dite |
| R-NDR-12 | `015` (interface du programme de matière), `018` (préparation des assets), `013` (inventaire) | nœud de choix par niveau dans le programme de matière, résolu à la préparation, une variante par branche atteinte, chaque branche atteinte à l'inventaire de `013` (§3.5.2) | lots de `015`, `018`, `013` | aucun choix par niveau dans une matière ; parité manquante, dite |
| R-NDR-13 | `163` (faits) | fait `power.on_battery` (booléen : l'appareil tourne sur batterie), relu au changement de source d'énergie, fourni par `t3dd_topology` sur chaque plateforme | L0 | réévaluation au branchement absente ; la couche d'énergie seule agit (§3.13) |

### 13.4 Réponses aux questions de l'étude `002` §5 et de `001` §14

Toutes reçoivent leur réponse dans la partie 005 (§2.2). Aucune ne reste ouverte hors du §13.6.

### 13.5 Ce qui n'a pas pu être vérifié

- La lecture complète des quatre brevets (`002` §3.8).
- Comment des jeux récents choisissent leur préréglage au premier lancement (`002` §8).
- Le coût réel de chaque niveau sur une carte séparée, Vulkan, Direct3D 12, consoles, téléphones.
- Les noms du graphe de rendu de film récent d'Unreal (`003` §7).
- La forme exacte des mesures par image que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` publie déjà (R-NDR-5).

### 13.6 Questions pour le mainteneur

Formulées comme des choix, la recommandation en premier. Le travail qui n'en dépend pas continue.

| Question | Recommandation | Autre choix | Ce que cela change pour l'auteur d'un jeu | Tranché le 2026-12-19 (DEC-367) |
|---|---|---|---|---|
| **A.** L'étage 2 (petits pas dans la bande sous le niveau) est-il actif par défaut en jeu ? | **oui**, avec une option du joueur pour le couper (`003` R4) ; T-REG-2 le demande | non : seules la résolution et la mémoire s'adaptent (phrase du brief de P3, qui décrit Trillion3D) | avec : moins d'images hors budget sous charge, sans changer le niveau ; sans : la cadence repose sur la seule résolution | oui, étage 2 actif par défaut |
| **B.** Le départ automatique s'arrête-t-il à `haut` ? | **oui** ; le projet peut monter le plafond pour une machine connue | la table peut donner `sans plafond` à une classe très forte | avec : jamais un budget de film au premier lancement | oui, plafonné à `haut` |
| **C.** Les brevets US 11,413,542 et US 9,811,874 se font-ils lire par une personne qualifiée avant le lot L5 ? | **oui** : L0 à L4 avancent, L5 attend la lecture | lancer L5 sur la voie écrite (§2.9) | avec : aucun risque pris sur l'adaptation | oui, relecture avant L5 |
| **D.** Les libellés `minimal`, `bas`, `moyen`, `haut`, `sans plafond` sont-ils définitifs ? | **oui** (déjà dans `024` et `030`) | d'autres libellés : seuls les textes de l'écran changent | aucun pour le code | oui, noms de la spec |
| **E.** Une mesure anonyme et facultative chez les joueurs affinerait-elle la table après la livraison ? | **non pour l'instant** : DEC-363 ferme le banc chez le joueur ; une télémétrie pose une question de vie privée | oui, sur accord explicite du joueur | sans : la table ne s'affine que par nos mesures | non |

## 14. Découpage en lots

Le nom de chaque lot commence par `niveaux-de-rendu`.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|---|---|---|---|---|
| L0 `niveaux-de-rendu-raccord-reglages` | R-NDR-1, R-NDR-2, R-NDR-13 : attributs de la dérivation, profils construits, énumérations, refus, entrées passagères, fait `policy_class` réservé | `crates/t3dd_settings` : fichiers de la dérivation et des profils nommés par le lot, `levels.rs` (neuf) ; précision écrite dans le texte du design `163` | — | essais L0 du §12.2 ; `tools/check.sh` |
| L1 `niveaux-de-rendu-socle` | crate `t3dd_render_levels` : module, sélecteurs, groupes, ressource `RenderLevels`, `render.level.status`, `table`, `groups` ; outil `xtask` de comparaison spec et déclaration | `crates/t3dd_render_levels/src/{lib,groups,state,commands}.rs` ; `xtask/src/level_table.rs` (neuf) | L0 | essais L1 ; C-1, C-5 |
| L2 `niveaux-de-rendu-depart` | table de politique (format, lecture, refus), fait `policy_class`, règle de départ, `why`, `explain`, `cost`, `policy.*`, réévaluation et prise d'effet ; table livrée avec la seule règle « inconnue » et les lignes mesurées | `crates/t3dd_render_levels/src/{policy,start,why}.rs` ; `assets/engine/render_levels_policy.toml` (neuf) | L1 | essais L2 ; `bench/niveaux-depart` et `bench/niveaux-inconnus` écrits |
| L3 `niveaux-de-rendu-memoire` | enveloppe : plan, faits dérivés, événements, `render.level.memory` | `crates/t3dd_render_levels/src/memory.rs` | L1 | essais L3 ; `bench/niveaux-memoire` écrit |
| L4 `niveaux-de-rendu-bascule` | `reached_values`, attente de « prêt », écriture groupée, événements, film (R-NDR-6 côté de ce module), `unbounded_has_no_scale_trick` | `crates/t3dd_render_levels/src/switch.rs` | L1 ; R-NDR-7 accordée | essais L4 ; `bench/niveaux-bascule` écrit et mesuré |
| L5 `niveaux-de-rendu-adaptation` | régulateur, couche d'énergie, propositions, historique | `crates/t3dd_render_levels/src/{governor,power,proposal}.rs` | L1, L4 ; R-NDR-5 ; question C | essais L5 ; `bench/niveaux-adaptation` et `bench/niveaux-chaleur` |
| L6 `niveaux-de-rendu-mesure` | outil `render.levels.policy.measure` (hôte de banc), fiches et bancs `bench/niveaux-cout`, `bench/niveaux-politique` | `crates/t3dd_render_levels/src/measure.rs` ; `bench/niveaux-*/` | L2 | fiches écrites ; première ligne mesurée sur la machine de mesure |
| L7 `niveaux-de-rendu-editeur` | lignes de la page « Niveaux », diagnostic, bandeau de proposition | fichiers de `t3dd_editor` nommés par le lot L8 de `009-editeur` (`settings_levels.rs`) | L2 à L5 ; `009-editeur` L8 | panneaux n'appelant que §9 ; essais de l'éditeur |
| L8 `niveaux-de-rendu-raccord-modules` | R-NDR-4 (`010`) : groupes de `gpu.mesh.mode` et `gpu.rays.mode` ; aucune écriture dans `032` (R-NDR-3 passe par le lot de `032`) | fichiers de réglages de `010` nommés par le lot | L0 | `level_values_match_the_spec_table` pour `010` |

Deux lots ne possèdent jamais le même fichier. Chaque lot vit dans son arbre de travail git, sur sa
branche (DEC-062).

### 14.1 Ce que chaque lot lit avant de coder

La spec `001`, les études `002` et `003`, ce design en entier, et les sections citées des designs dont il
dépend (`163` §3.3 à §3.10 ; `013` §3.6 ; `032` §3.37 à §3.43 ; `017` §3.26 ; `367` §3.10). Chaque
consigne d'agent les nomme (DEC-260) et rappelle la recherche de l'état de l'art (DEC-313).

### 14.2 Ce que la relecture complète vérifie en plus (DEC-078)

- Aucune valeur de module copiée dans `t3dd_render_levels`.
- Aucun nom de l'app de référence (groupes, niveaux, réglages, commandes).
- Aucune allocation dans le régulateur et le plan.
- Aucune écriture d'une valeur dont la source effective est le joueur.

### 14.3 Toutes les lignes partagées, en un endroit

| Ligne | Écrite par | Lue par |
|---|---|---|
| `levels(...)`, `group`, `adapt`, `memory` d'un réglage | le lot du module | `163` (profils), ce module (table, plan, régulateur) |
| `render.levels.policy_class`, `render.levels.memory.<category>_bytes` (faits dérivés) | ce module | `163` (règles), modules (`fact_limit`) |
| mesures par image | `032`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | régulateur, propositions |
| valeurs atteintes | ce module | `013` |
| `render.level` de l'étage du film | travail de `367` | rendu du film |
