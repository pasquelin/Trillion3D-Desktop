# Rendu de la scène — 12. Plan de tests et de mesures
Index : [Sommaire et validation](001-renderer-sommaire-et-validation.md)

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-S1 1 M d'instances, 10 k maillages | 10⁶ instances de 10⁴ maillages générés (`render.mesh.create` avec générateur), une vue, définition et réglages figés dans la fiche ; images par seconde moyennes et au 1 % le plus lent ; temps processeur des nœuds du rendu ; temps de la carte par passe | `bench/rendu-1m-instances` | ≥ 60 images par seconde (brief) ; **cible proposée 120** (le double, DEC-069) ; processeur ≤ 50 µs par image plus 5 µs par vue |
| C-5 scène immobile | une vraie scène (`scene-objets-dynamiques` à l'arrêt, puis une ville de `scale-render`), caméra immobile, puis caméra seule qui bouge | `bench/scene-immobile-gpu` | immobile : **zéro passe de la vue soumise**, temps de carte de la vue nul ; caméra seule : zéro octet envoyé, processeur constant |
| C-10 images par seconde | scènes CMP-1 (objets dynamiques) et CMP-2 (géométrie massive, **en deux scènes** : « beaucoup d'instances de maillages moyens » et « un énorme maillage », §13.2), les fonctions de rendu de P3 seulement (ni ombres, ni ciel, ni post-traitement), réglages dits dans la fiche ; mesure lancée par le mainteneur (DEC-068) | `bench/scene-objets-dynamiques`, `bench/scene-geometrie-massive` | budget de C-10 (`docs/regles/05-criteres-chiffres.md`), en moyenne et sur le 1 % le plus lent ; captures publiées (C-11 non mesuré en P3, DEC-074) |
| C-2 zéro allocation | allocateur qui compte, 10⁴ mouvements et 10³ ajouts par image dans la marge, quatre vues | `image_allocates_nothing_once_warm` | 0 |
| C-3 zéro compilation | compteur `on_demand` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` après le chargement, sur tous les bancs | `render_creates_no_pipeline_after_load` | 0 |
| C-6, C-7 | les bancs de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` avec une vraie scène du renderer | `bench/pacing`, `bench/latence` | seuils de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` |
| C-8, C-9 | annuaire des commandes et des réglages | contrôles de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | 100 % |
| D7 : dessins constants | 10³ à 10⁶ instances, 1 à 10⁴ maillages | `draw_count_does_not_grow_with_the_scene` | au plus 4 dessins par vue et par phase |
| D16 : un mouvement, un enregistrement | une instance déplacée parmi 10⁵ | `one_moved_instance_among_100k_sends_one_record` | 64 octets envoyés |
| Occlusion juste | mille poses tirées au hasard dans `scale-render` ; tampon de visibilité avec et sans occlusion | `occlusion_never_loses_a_visible_meshlet` | identiques au pixel |
| Chemins de tramage, stockage de la visibilité, forme de l'occlusion | `instances`, `indices`, `mesh` direct ; deux plans contre empaqueté ; deux phases contre une ; 10³ à 10⁶ objets | `bench/rendu-chemins`, `bench/rendu-occlusion` (parties de B-GPU-6, B1, B3) | DEC-130 : la plus rapide au-delà du bruit entre dans la table |
| Interpolation sur la carte | 10³ à 10⁶ mobiles : temps de la carte, mémoire, seuil où le processeur gagnerait | `bench/rendu-mobiles` | publié ; le seuil, s'il existe, devient la règle de `frame.interpolation.render_path = auto` |
| Découpeur | notre découpeur contre meshoptimizer 1.0 : temps de construction, remplissage, sphères et cônes, efficacité de l'élimination sur la carte | `bench/geometrie-paquets` | notre découpeur au moins aussi bon au-delà du bruit, sinon défaut à corriger (DEC-130) |
| Tramage logiciel contre matériel des micro-triangles (préparation de P10) | sur la machine de mesure : des paquets de triangles d'un pixel tramés par le matériel et par un calcul à maximum atomique de 64 bits (Apple8, macOS), avec le compteur de rendus partiels d'Apple ; banc préparatoire d'appels de la plateforme seulement, écrit par un agent de mesures | `bench/prep-tramage-micro` | publié ; dit si CMP-2 sera borné par le tramage ici |
| Vue de l'éditeur (DEC-039) | éditeur ouvert en plein écran sur l'écran du mainteneur, vue 3D sur le renderer | `bench/editeur-vue-3d` (de `009-editeur/009-editeur-sommaire-et-validation.md`) | DEC-039 tenu ; un panneau qui change : zéro passe de la vue |

**Essais unitaires et d'intégration**, par lot (le lot qui les écrit est au §14) :

- `rendu-L1` (la première image, court) : `render_without_views_costs_one_word_per_image` ;
  `one_moved_instance_among_100k_sends_one_record` ; `image_allocates_nothing_once_warm` ;
  `burst_beyond_headroom_loses_nothing` ; `add_and_remove_in_one_step_never_enters` ;
  `slot_is_not_reused_while_the_gpu_reads_it` ; `mesh_pending_draws_nothing_and_counts` ;
  `two_instances_share_one_mesh` ; `relative_position_is_millimetric_at_1e7_m` ;
  `camera_is_read_by_address_in_every_pass` ; `failed_section_hook_keeps_the_view` ;
  `stale_view_id_is_refused` ; `render_image_never_waits_on_the_gpu` ;
  `transform_record_layout_matches_its_shader_mirror` ; `shared_structs_match_their_slang_source` ;
  `render_creates_no_pipeline_after_load` ; `first_image_matches_the_reference_rasterizer` (une scène de
  formes de base, tramée aussi par un tramage de référence sur le processeur dans l'essai : même
  objet à chaque pixel, hors arêtes) ; `extent_change_under_capacity_recompiles_nothing` ;
  `view_image_change_requests_a_redraw_without_dirtying_the_ui` ;
  `plain_light_is_declared_only_without_the_lighting_module` ; `scene_memory_is_its_arrays` ; `visible_overflow_is_counted_and_said` ;
  `double_sided_surface_draws_both_sides` ;
  **pour deux sorties à des instants différents** : `two_outputs_at_different_instants_each_show_their_own` (deux sorties d'un même appareil,
  deux τ différents : chacune montre son instant, la scène n'applique chaque pas qu'une fois) et
  `a_step_is_applied_once_per_device` ; **pour les disparitions et les publications complètes** : `vanished_instance_stops_drawing`,
  `vanished_then_reborn_index_takes_a_new_slot`, `complete_publication_replaces_without_interpolating`,
  `complete_channel_publication_drops_absent_instances`, `cpu_membership_change_does_not_make_a_mover`,
  `added_mesh_on_a_still_entity_gets_its_placement`.
  **Où tournent ces essais** (M7) : le backend de référence de `010-carte-graphique/001-gpu-sommaire-et-validation.md` exécute les bandes (copies,
  effacements, remplissages, arguments indirects) **mais aucun shader** ; tout essai qui lit une image ou
  un résultat de la carte tourne donc **sur Metal seulement** (et sur Vulkan et Direct3D 12 en CI quand
  leurs réalisations existent). **Sur la référence et sur Metal** : ce qui se joue sur le processeur ou
  dans la forme des bandes : `render_without_views_costs_one_word_per_image`,
  `one_moved_instance_among_100k_sends_one_record` (octets écrits dans l'anneau d'envoi),
  `image_allocates_nothing_once_warm`, `burst_beyond_headroom_loses_nothing`,
  `add_and_remove_in_one_step_never_enters`, `slot_is_not_reused_while_the_gpu_reads_it`,
  `two_instances_share_one_mesh`, `failed_section_hook_keeps_the_view`,
  `stale_view_id_is_refused`, `render_image_never_waits_on_the_gpu`, `transform_record_layout_matches_its_shader_mirror`,
  `shared_structs_match_their_slang_source`, `render_creates_no_pipeline_after_load` (compte des
  créations), `extent_change_under_capacity_recompiles_nothing`,
  `view_image_change_requests_a_redraw_without_dirtying_the_ui`,
  `plain_light_is_declared_only_without_the_lighting_module`, `scene_memory_is_its_arrays`,
  `a_step_is_applied_once_per_device`, `vanished_then_reborn_index_takes_a_new_slot`,
  `complete_channel_publication_drops_absent_instances`, `cpu_membership_change_does_not_make_a_mover`,
  `added_mesh_on_a_still_entity_gets_its_placement`. **Sur Metal seulement** (une image ou un résultat
  de shader est lu) : `first_image_matches_the_reference_rasterizer`,
  `relative_position_is_millimetric_at_1e7_m`, `camera_is_read_by_address_in_every_pass` (le bloc relu
  par chaque passe), `double_sided_surface_draws_both_sides`,
  `two_outputs_at_different_instants_each_show_their_own`, `vanished_instance_stops_drawing`,
  `complete_publication_replaces_without_interpolating`, `visible_overflow_is_counted_and_said`,
  `mesh_pending_draws_nothing_and_counts` (aucun dessin). La
  même règle vaut pour les lots suivants : un essai qui lit une image est marqué « carte » et ne tourne
  que sur une réalisation.
- `rendu-L2` (le socle complet) : `still_view_submits_none_of_its_passes` ;
  `draw_count_does_not_grow_with_the_scene` ; `opaque_one_and_two_sided_groups_sort_in_order` ;
  `meshlet_cull_balances_an_instance_with_many_meshlets` (un maillage de 10⁴ paquets parmi des petits :
  même liste visible que la forme du premier lot : chaque paquet de chaque objet, une fois) ; `more_meshlets_than_a_sum_holds_are_refused` ; `backface_cone_and_small_meshlet_never_drop_a_covered_pixel` ;
  **interrupteurs** : `a_still_view_is_switched_off_by_processor_facts_only` (aucun interrupteur ne lit
  un compte de la carte), `view_histories_do_not_advance_while_the_view_is_off` ; la table de politique :
  `unmeasured_policy_row_says_so`.
  **Où tournent ces essais** : dans `R/src/module/switch_tests.rs`, sur la référence, pour les interrupteurs ;
  dans `R/src/module/sealed_tests/`, sur une vraie carte, pour les images et les listes. Le banc d'essai du
  module est interne à la crate : un fichier `R/tests/socle.rs` ne pourrait pas l'atteindre.
  Les commandes se jouent par le registre dans `R/src/module/command_tests.rs`, un essai par commande
  (`scene_trim_is_played_through_the_registry` et les cinq suivants).
  `double_sided_surface_draws_both_sides` remplace l'essai du premier lot, qui attendait une seule face.
- `rendu-tardif` : `late_presented_instance_reads_the_late_block`, `late_out_returns_to_interpolation`.
- `geometrie-L1` : `meshlets_respect_their_limits` ; `quantized_positions_hold_the_requested_precision` ;
  `shared_vertices_quantize_identically` (aucune fissure) ; `oversized_meshlet_is_split_or_its_grid_coarsened` ; `bounds_and_cones_are_conservative` ;
  `built_mesh_bytes_are_upload_ready` ; `build_is_deterministic_across_threads` ; une forme de base de
  chaque sorte.
- `rendu-mobiles` : `gpu_and_cpu_interpolation_agree` (la règle de `002-boucle-d-image/001-frame-sommaire-et-validation.md` et l'interpolateur du processeur, au même τ) ; `interpolation_matches_the_cpu_rule` (la règle de `002-boucle-d-image/001-frame-sommaire-et-validation.md`, vérité calculée) ;
  `teleport_does_not_interpolate` ; `mover_pool_full_snaps_and_counts` ; `still_instances_cost_no_mover` ;
  `velocity_is_written_for_every_pixel` ; `sheared_instance_draws_its_exact_matrix`.
- `rendu-occlusion` : `occlusion_never_loses_a_visible_meshlet` ; `camera_cut_stays_correct` ;
  `pyramid_is_conservative_on_odd_sizes` ; `subpixel_meshlet_never_hides_a_covered_sample` ;
  `single_phase_shape_gives_the_same_image` ; `lod_change_voids_the_meshlet_bits_for_one_image`.
- `rendu-blocs` : `moved_still_instance_is_culled_correctly_in_the_same_image` ;
  `ranging_never_waits_on_the_gpu` ; `every_instance_goes_through_the_same_cull`.
- `rendu-niveaux` et `geometrie-niveaux` : `lod_error_uses_the_largest_scale_axis` ;
  `lod_is_stable_under_camera_oscillation` ; `forced_lod_wins_at_every_scope` ;
  `error_is_monotone_or_refused` ; `meshlet_hierarchy_matches_its_reference` (géométrie dense) (`geometrie-hierarchie`, contre `clusterlod` dans le banc) ; le corpus des cas minces et dégénérés de Trillion3D (EX-36) ; `overflow_never_leaves_a_hole` ; `overflow_coarsening_releases_with_its_margin`.
- `rendu-chemins` : `all_raster_paths_give_the_same_visibility` ; `opaque_groups_are_drawn_before_masked_ones` ; `visibility_contract_is_one`
  (deux plans et empaqueté lus de même) ; `mesh_path_blocked_without_capability_is_said`.
- `rendu-vues`, `rendu-xr`, `rendu-ids`, `rendu-aides`, `rendu-diagnostic` : les essais nommés à leur
  ligne du §14.

**Exemple exécutable** : `examples/p3-scene`, une scène dense (formes de base et maillages générés,
objets qui bougent, deux vues), pilotée tout entière par commandes (le brief).

**Modules au choix (DEC-101)** : `render_without_views_costs_one_word_per_image` ; pour `render_ids`,
`render_diag`, `render_xr` : `off_module_declares_no_pass_and_no_setting` ; le poids d'un jeu livré
avec et sans `render` (la taille du binaire de `examples/p3-scene` contre un hôte sans rendu) est
publié au rapport de P3.

**La géométrie dense (géométrie dense, point 12).** Les essais sont aux lignes des lots du point 10.
`cut_covers_each_surface_once` compare à une coupe de référence calculée par le processeur, **dans les
essais seulement**. **Bancs** :
- `bench/geometrie-hierarchie` : construction, contre `clusterlod` ;
- `bench/geometrie-compacte` : octets en mémoire et sur disque, en 16 et 10 bits, contre le §3.7, les
  bandes optimales, DGF et les codecs de meshoptimizer 1.1 ; débit de décodage par cœur ;
- `bench/prep-tramage-micro` : circuit contre calcul ;
- `bench/rendu-dense` (neuf), **sur chaque plateforme disponible** (la machine de mesure d'abord ; les
  autres dès qu'une machine les mesure, DEC-148) : temps de la carte par passe ; tours, arité,
  regroupement ; par tours contre fils persistants (permis partout, sauf sous WebGPU) ; listes de rejet avec et sans,
  part employée ; format contre §3.7 et option à 10 bits ; coût de lecture par chemin de tramage ;
  triangles tramés contre le choix objet par objet ; effacement ; lecture double ; marge ; **résidence** :
  mémoire résidente en fonction de la règle par pixel et de `normal_error_weight`, octets lus,
  **vitesse d'arrivée du détail** après des sauts, avec et sans anticipation, débit par chemin de
  lecture ; **fidélité** : écart FLIP (Andersson et al., NVIDIA, 2020, outil du banc, licence lue au
  lot) à la référence unique, stabilité sous la mire `fine-detail-flicker`, fondu avec et sans ;
- `bench/scene-geometrie-massive` : CMP-2, mesuré contre ses budgets (point 10).

#### Précisions de réalisation des essais (`rendu-L1`)

- Sur la réalisation de référence : `src/module/image_tests.rs`. Elle joue les copies, jamais un shader.
- Sur une vraie piste : `src/module/step_tests.rs`, avec le conducteur des essais de la boucle d'image.
- Sur la carte : `src/module/sealed_tests/`, étape `sealed-draw`. L'image de comparaison vient d'un lancer de
  rayons du processeur, qui ne partage aucun code avec le rendu.
- **Essais ajoutés** : `the_image_is_the_same_far_from_the_origin` (carte ; dix mille kilomètres) et
  `a_step_of_a_lost_image_is_carried_by_the_next_one` (l'image d'un emplacement prêté est perdue).
- **Zéro allocation, en deux essais.** `image_allocates_nothing_once_warm` compte une image entière sur
  l'appareil de référence : têtes, copie du lot, enregistrement des passes. `extraction_allocates_nothing_once_warm`
  compte le pas qui l'alimente : déplacement, extraction, publication. Les deux jouent 10⁴ mouvements et
  10³ ajouts sur le fil de l'essai, le seul que le compteur suit. Le premier montre quatre vues.
- `one_moved_instance_among_100k_sends_one_record` lit les octets mis dans l'anneau d'envoi, avec et sans
  mémoire partagée. `relative_position_is_millimetric_at_1e7_m` relit la position que la carte a calculée.
- `mesh_pending_draws_nothing_and_counts` se joue sur la carte : il prouve qu'aucun dessin ne part.
  `a_mesh_on_its_way_is_counted_by_instance` garde le compte du processeur.
- `a_long_compilation_after_two_growths_gives_no_form_up` garde la précision 24 de la partie 003.
  `passes_whose_next_ones_are_refused_are_given_up` garde son cas de la suite refusée.
  `an_image_before_the_first_head_sends_nothing` garde la précision 23 pour une image sans tête.
- Au premier lot, un mobile n'est pas interpolé. `two_outputs_at_different_instants_each_show_their_own`
  vérifie donc que chaque sortie montre l'état lu par sa propre image, et qu'un pas s'applique une fois.
