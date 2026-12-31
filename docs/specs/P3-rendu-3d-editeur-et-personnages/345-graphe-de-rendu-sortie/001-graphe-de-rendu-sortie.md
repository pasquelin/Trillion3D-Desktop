# 345 — `graphe-sortie`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : la fenêtre rendue par le graphe de rendu ; la demande P1

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/009-decoupage-en-lots.md` (table du §14, lot `graphe-sortie`)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md` (ordre 2 ; « Sans le mainteneur ? » oui)

- **Lot** : `graphe-sortie`
- **Contenu** : `present` construit son graphe par `RenderGraphs` ; sa copie de la mire devient une contribution ; ses crochets ; la marge de bord dans `OutputDesc` ; `requires = ["gpu", "render_graph"]` ; `examples/p2-fenetre` passe par le graphe ; la composition reste sur le chemin `compose`
- **Fichiers** : la liste exacte est en P1.17, en deux temps (le graphe, puis la présentation)
- **Dépend de** : `graphe-L1`, `graphe-compilation-de-fond`, `presentation-L1`, `frame-graphe-remplace`
- **Critère de fin** : P1.18 (les essais et leurs fautes) et P1.19
- **Ce qu'il apporte à l'image** : la fenêtre rendue par le graphe (ordre 2, `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`)
- **Débloque** : les specs 401 (`present-consommateurs`), 335 (`present-passe-finale`) et 336 (`rendu-L1`)

## La précision P1

**État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).** Le texte complet est en deux endroits :

- la fenêtre : spec de la présentation, [partie 024, « Le graphe de l'image construit par le graphe de rendu »](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md) (P1.1 à P1.20) ;
- le graphe : spec du graphe de rendu, [partie 005, « La sortie branchée sur `present` »](../012-graphe-de-rendu/005-api-publique.md) (R5.1 à R5.12).

En bref :

- `present` ouvre une sortie du graphe par fenêtre et y dépose une passe, `present.copy`.
- Le graphe de rendu compile en fond, garde les formes et refait un graphe. `present` dépose, le conducteur échange.
- L'image de sortie et l'image montrée sont lues à chaque image : une taille neuve ne compile rien.
- Une forme neuve est à l'essai jusqu'à sa première image. Deux images perdues de suite ramènent la forme d'avant.
- Les objets d'une forme remplacée tombent après la première image de la neuve.
- L'ancienne chaîne de `present` disparaît.

**Les défauts D1 à D16** sont en P1.15, les techniques connues en P1.13, les solutions écartées en P1.16.

## Dépendances, vérifiées dans git et dans le code le 2026-12-21

| Ce qu'il faut | État |
|---|---|
| `graphe-L1` | **fusionné** (`101736b96`) |
| `graphe-compilation-de-fond` | **fusionné** (code `0ccdd96d1`) |
| `presentation-L1` | **fusionné** (`a2008b9ae`) |
| `frame-etages-en-marche` | **fusionné** (`fb44a9650`) |
| `gpu-porte-image` | **fusionné** (`14df4c6a0`) |
| `frame-graphe-remplace` (spec 400) | **fusionné** (`82b38d786`) |
| P1 et R5 | **validées** le 2026-12-21 |
| G6, l'empreinte d'une ressource (`010-carte-graphique/001-gpu-sommaire-et-validation.md`) | absente du code ; **ne bloque pas ce lot** (R5.11) ; elle bloque la première forme du renderer et n'a pas de ligne au plan |

## Attend

- Aucune question au mainteneur : l'ordre 2 du chemin de la première image dit « Sans le mainteneur ? : oui ».
- La validation de P1 et de R5 revient à l'agent qui conduit.

## Rapport

**Auteur, 2026-12-24. Relu par un relecteur neuf le même jour.** Le code de la spec était déjà dans `develop`. Il manquait des preuves, pas du comportement.

### Ce que ce passage ajoute

- Quatre essais, pour quatre cas de la spec qu’aucun essai ne montrait : l’appareil parti puis revenu, l’appareil remplacé par un autre, la période de l’écran donnée au graphe, la copie éteinte par commande.
- La preuve que chaque faute de P1.18 rend son essai rouge, pour les essais de la fenêtre. Leur commentaire dit maintenant « seen failing ».
- La mesure du poids du module (R1.43).
- Le comportement livré ne change pas, ni l’interface publique. `t3dd_render_graph::test_support::timing_images` sert l’essai de la période : elle n’existe que sous l’option des essais.

### Les points

| Point | État | Ce qu’il demande | Code | Essai qui le prouve |
|---|---|---|---|---|
| P1.1 | tenu | une sortie du graphe par fenêtre ; l’ancienne chaîne a disparu | `graph.rs:410` `graph.rs:543` | `the_window_draws_through_the_render_graph` (stage_tests.rs:3182) : octets de l’image, nom de la sortie, une seule passe |
| P1.2 | tenu | types publics de la sortie et de la texture courante | `output.rs:237` `current.rs:84` | le même, et `a_new_texture_shown_is_read_at_the_next_image` (graphs_tests.rs:3167) |
| P1.3 | tenu | partage des rôles : `present` dépose, le conducteur échange | `graph.rs:631` `module.rs:1272` | `a_form_that_loses_its_images_gives_way_to_the_one_before` (stage_tests.rs:3487) |
| P1.4 | tenu | ordre des nœuds d’une image | `nodes.rs:1774` `graph.rs:104` | `image_nodes_in_gpu_order` (stage_tests.rs:3238) |
| P1.5 | tenu | la copie est une passe facultative | `graph.rs:350` | `a_redraw_asked_by_the_system_copies_nothing` (stage_tests.rs:3308) |
| P1.6 | tenu | deux textures courantes, contrôle du format | `stage.rs:323` `nodes.rs:751` | `an_image_of_another_format_is_not_copied` (stage_tests.rs:3390), `a_current_texture_that_changes_allocates_nothing` (nodes_tests.rs:1613) |
| P1.7 | tenu ; trois cas n’avaient aucun essai | taille, format, écran, appareil, fenêtre cachée, module rechargé | `module.rs:948` `module.rs:1300` | `a_window_resized_compiles_nothing` (stage_tests.rs:3283), `a_hidden_window_takes_its_form_and_proves_it_on_return` (stage_tests.rs:3918), `module_reload_recompiles_in_place` (stage_tests.rs:3967) ; **ajoutés** : `a_device_gone_closes_the_outputs_and_the_next_opens_them` (stage_tests.rs:1702), `a_device_replaced_takes_the_outputs_to_the_next` (stage_tests.rs:1736), `the_period_of_the_display_sizes_the_ring_of_the_times` (stage_tests.rs:2136) |
| P1.8 | tenu | perte d’une image, essai d’une forme, retour à celle d’avant | `stage.rs:1249` `graph.rs:719` `graphs.rs:1588` | les essais de P1.18 sur les pertes, tous vus rouges |
| P1.9 | en partie : au repos, des formes remplacées restent tenues par l’ordonnanceur (demande 242), hors du code de ce lot | les objets restent jusqu’à la première image de la forme neuve | `graphs.rs:1512` | `the_objects_of_a_form_stay_until_the_new_one_draws` (graphs_tests.rs:1022), `four_forms_at_most_for_one_window` (graphs_tests.rs:3323) |
| P1.10 | tenu | aucune allocation, aucune attente par image | `stage.rs:1106` `current.rs:113` | `the_image_path_of_the_conductor_allocates_nothing` (tests.rs:1289), `resize_never_waits_for_gpu_idle` (stage_tests.rs:2515) |
| P1.11 | tenu ; la copie éteinte n’avait aucun essai sur une fenêtre | état et événements dans les commandes | `graph.rs:778` | `the_window_draws_through_the_render_graph` (stage_tests.rs:3182), `the_example_takes_the_render_graph` (tests.rs:580) ; **ajouté** : `a_copy_switched_off_keeps_the_image_of_the_window` (stage_tests.rs:3340) |
| P1.12 | tenu | un seul réglage neuf ; l’éditeur le montre par le module | `settings.rs`, ensemble `render_graph.trial` ; `engine_host.rs` de l’éditeur, lu seulement | liste `declared-names.txt` de l’éditeur, ligne `render_graph.trial.lost_images` |
| P1.13 | sans code | techniques connues | — | relu, non revérifié sur internet |
| P1.14 | en partie | C-10 et C-11 prouvés ; le coût de la première compilation n’est pas mesuré | `graphs.rs:2098` | mêmes essais que P1.7 et P1.8 ; le seuil du graphe immobile revient au lot `graphe-banc` |
| P1.15 | tenu | D1 à D16 | voir les lignes ci-dessus | `a_fault_on_one_window_leaves_the_other_running` (stage_tests.rs:4005), `present_off_costs_nothing` (stage_tests.rs:1786) ; les lignes « revue » (D1, D5, D6, D7, D13) : relues dans `graph.rs`, `stage.rs` et `module.rs`, tenues |
| P1.16 | sans code | solutions écartées | — | aucune n’est dans le code |
| P1.17 | tenu | les fichiers des deux temps ; `requires = ["gpu", "render_graph"]` | `crates/t3dd_present/Cargo.toml` | `the_example_takes_the_render_graph` (tests.rs:580) : sans le module, le moteur refuse de partir |
| P1.18 | tenu | tous les essais nommés existent, et chaque faute de la fenêtre est vue rouge | voir plus bas | voir « Les fautes » |
| P1.19 | en partie | critère de fin | voir « Le critère de fin » | il manque la mire sur l’écran réel et le contrôle complet |
| P1.20 | ouvert, comme la spec le dit | marge de bord, verrou, machines Vulkan et Direct3D 12 | `graph.rs:85` | attend `presentation-L4` et ces machines |
| P1.21 | tenu | précisions de réalisation du temps 2 : noms, contribution, fenêtre sans taille, listes, borne de l’essai d’une forme | partie 024, points (a) et suivants | `a_form_put_back_in_force_is_not_on_trial` et `a_form_that_draws_after_all_is_not_given_up` (tests.rs) pour la borne |
| P1.22 | tenu | les deux règles sur toute machine : dispositions d’image, fil de la surface | `current.rs:58` (`WithoutContent`) `handoff.rs` (`SurfaceThread`) | `every_image_leaves_on_a_card_that_keeps_layouts` (stage_tests.rs:3212) ; `shutdown_releases_surfaces_before_windows` et `off_apple_shutdown_releases_surfaces_before_windows` (tests.rs) pour les deux fils |
| P1.23 | tenu | la présentation part de ce que le graphe laisse | `nodes.rs:203` | `a_present_starts_from_what_the_graph_leaves` (final_pass.rs) |
| R5.1 | tenu | importation courante | `current.rs:84` | `a_new_texture_shown_is_read_at_the_next_image` (graphs_tests.rs:3167), `the_output_enters_its_first_image_without_content` (nodes_tests.rs:1685), `a_shader_read_of_a_current_texture_is_refused` (tests.rs:1667) |
| R5.2 | tenu | une passe dit si elle est due | `record.rs:104` | `a_pass_not_due_is_skipped` (image_tests.rs:517) |
| R5.3 | tenu | les crochets reçoivent l’image de la forme | `output.rs:469` | `image_nodes_in_gpu_order` (stage_tests.rs:3238), `an_import_holds_its_content_once_written_or_unchanged` (nodes_tests.rs:1982) |
| R5.4 | tenu | résultat d’une image, par sortie | `output.rs:101` | `a_passing_loss_never_rejects_a_form` (graphs_tests.rs:3285), `an_image_lost_is_recorded_again` (nodes_tests.rs:1959) |
| R5.5 | tenu | le propriétaire est réveillé | `graphs.rs:2278` | `the_owner_is_asked_when_there_is_something_for_it` (graphs_tests.rs:3453), `a_compilation_without_a_form_is_said_to_the_owner` (graphs_tests.rs:3485) |
| R5.6 | tenu | formes tenues, essai, rejet | `graphs.rs:1444` `graphs.rs:1588` | `a_rejected_form_is_not_compiled_again_by_itself` (graphs_tests.rs:3204), `a_form_not_on_trial_is_never_rejected` (graphs_tests.rs:3602) |
| R5.7 | tenu | capacité sans borne d’une forme sans ressource relative | `graphs.rs:2098` | `a_window_resized_compiles_nothing` (stage_tests.rs:3283) |
| R5.8 | tenu ; rien ne prouvait que `present` donne la période | anneau des temps | `graphs.rs:1667` `graphs.rs:1682` | `the_ring_of_the_times_follows_the_fastest_output` (graphs_tests.rs:3417) ; **ajouté** : `the_period_of_the_display_sizes_the_ring_of_the_times` (stage_tests.rs:2136) |
| R5.9 | tenu | un réservoir appartient à une porte | `graphs.rs:2868` | `an_arena_of_a_dead_device_is_never_used_again` (graphs_tests.rs:3368), `two_outputs_ask_their_own_device` (graphs_tests.rs:4263) |
| R5.10 | tenu | commandes, événement, codes | `commands.rs` du graphe | `a_form_that_loses_its_images_gives_way_to_the_one_before` (stage_tests.rs:3487) : `render_graph.form_rejected` entendu |
| R5.11 | tenu | G6 ne retient pas ce lot | — | aucun code à écrire |
| R5.12 | tenu | précisions du temps 1 | `nodes.rs:1396` | `a_texture_replaced_during_the_image_blames_no_form` (nodes_tests.rs:1932) |

`stage_tests.rs`, `tests.rs`, `stage.rs`, `module.rs` et `graph.rs` sont dans `crates/t3dd_present/src`. `graphs.rs`, `nodes.rs`, `output.rs`, `current.rs`, `record.rs` et leurs essais sont dans `crates/t3dd_render_graph/src`.

### Les fautes

Une branche à part, supprimée depuis, a posé 35 fautes une par une, sous Linux, sur les machines de GitHub. Chaque essai était vert sans la faute.

- 34 fautes ont rendu leur essai rouge. Elles couvrent les vingt-quatre essais de P1.18 dont aucun texte ne disait la faute vue, ceux de P1.22 et de P1.23, et les trois essais neufs.
- Une faute posée en plus est restée verte : les textures d’une forme jamais mises en place, contre `every_image_leaves_on_a_card_that_keeps_layouts`. La spec ne la demande pas à cet essai, dont la forme n’a aucune texture à elle. Les deux fautes que la spec lui donne sont rouges.
- Les essais de `t3dd_render_graph` disaient déjà leur faute vue. Ce passage ne les a pas refaits.
- Passages GitHub : 51481162348, 51483511336, 51485583408.
- La relecture a posé cinq fautes, sur les quatre essais neufs : chacun est rouge sous sa faute (passage 51493563638). Une d’elles, un second appareil pris pour le premier, laissait vert `a_device_gone_closes_the_outputs_and_the_next_opens_them` : `a_device_replaced_takes_the_outputs_to_the_next` la voit.

### Le critère de fin (P1.19)

| Critère | État |
|---|---|
| essais verts, chacun vu rouge | tenu |
| affirmations de `presentation-L1` inchangées | tenu, comparé fonction par fonction avec `b6529e029`. Deux essais ont changé de nom : `a_lost_list_rebuilds_the_output_once` et `a_stage_not_built_is_tried_again_within_the_bound`, devenu `a_graph_refused_is_opened_again_within_the_bound` |
| `render_graph.*` dans les réglages de l’éditeur par le module | tenu, lu dans le code |
| la mire à l’écran aux mêmes pixels | **à faire sur la carte** |
| poids du module | mesuré, ci-dessous |
| deux manuels écrits | tenu : `docs/help/en/gpu-and-display/present.md`, `docs/help/en/rendering/render-graph.md` |
| relecture complète, conformité | faites le 2026-12-24 |
| contrôle complet | **à lire** sur `develop`, après la fusion |

### Le poids du module

| Exemple `p2-fenetre`, profil `release` | Octets |
|---|---|
| sans `present` ni `render_graph` | 14 233 288 |
| avec les deux | 15 255 240 |
| écart | 1 021 952 |

- Les deux modules se pèsent ensemble : `present` requiert `render_graph`, et l’exemple les prend par la même option.
- Dans le profil `profiling`, qui garde les symboles, ceux qui nomment `t3dd_render_graph` font 407 302 octets ; ceux qui nomment `t3dd_present`, 167 021. Un symbole peut nommer les deux : ces deux nombres sont indicatifs.
- Machine : GitHub `ubuntu-latest`, x86_64, `rustc` 1.100.0. Code mesuré : celui de `1159b2580`, plus les essais de ce passage, absents du programme.
- Passage GitHub qui donne tous ces nombres : 51483511336.
- Commandes : `cargo build -p p2-fenetre --release --no-default-features --features module-input,module-window`, puis `cargo build -p p2-fenetre --release` ; la taille est celle de `target/release/p2-fenetre`.
- Ces nombres valent pour Linux x86_64 seulement.

### À faire sur la vraie carte

1. Lance `cargo run -p p2-fenetre --release` sur ce lot, puis sur `b6529e029`, le dernier commit avant le graphe. Garde la même taille de fenêtre et le même écran.
2. Capture la fenêtre dans les deux cas. Les pixels de la mire doivent être les mêmes.
3. Change la taille de la fenêtre pendant dix secondes. Aucune image noire ni figée ne doit paraître.
4. Lance `cargo run -p p2-fenetre --release --features t3dd-development` et appelle `present.output.list`. `graph_state` doit dire `in_force`.
5. Appelle `render_graph.stats.read` et note `last_compile_us` : c’est le coût neuf de la première image (P1.14).

### Ce qui n’est pas vérifié

- Aucun essai de ce passage n’a tourné sur une vraie carte ni dans une vraie fenêtre.
- Le module `gpu` ouvre un seul appareil pour toute sa vie. Les deux essais de l’appareil disent donc à `present` quel appareil il trouve, par un interrupteur absent d’un programme livré.
- Le coût du graphe immobile attend `bench/graphe-rendu`, du lot `graphe-banc`.
- Aucun essai ne change le format d’une fenêtre que le graphe a déjà dessinée (P1.7). Deux essais en couvrent des parties : `an_image_of_another_format_is_not_copied` et `a_window_moved_to_another_display_follows_its_range`.
- Une dernière passe facultative sautée laisse l’image dans une disposition fausse, sous Vulkan et Direct3D 12 (demande 153). La copie seule n’est pas touchée.
