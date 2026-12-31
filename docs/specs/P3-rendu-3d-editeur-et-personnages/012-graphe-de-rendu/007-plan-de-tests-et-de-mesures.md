# Graphe de rendu — 12. Plan de tests et de mesures
Index : [Sommaire et validation](001-render-graph-sommaire-et-validation.md)

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5 (graphe, processeur) | une image demandée où aucune passe ne change : temps des trois nœuds du graphe, rassemblement et encodage de la bande de tête compris | `bench/graphe-rendu` (scénario « immobile demandée ») | **proposé : au plus 3 µs plus 30 ns par passe** sur la machine de mesure (9 µs pour 200 passes, 0,43 % de la période à 480 Hz) ; zéro enregistrement ; zéro allocation ; zéro compilation (contre 1,6 µs de compilation seule par image annoncés par *myth-engine*, qui réenregistre en plus tout) |
| C-5 (graphe, carte) | une image demandée où seule l'interface change : passes de la vue soumises, et temps de la carte de la liste du graphe (horodatages de `010-carte-graphique/001-gpu-sommaire-et-validation.md` autour de la bande de tête) | `bench/scene-immobile-gpu`, `bench/editeur-vue-3d` | **proposé : zéro passe de la vue soumise**, et au plus **20 µs** de temps de la carte pour la liste du graphe (la bande de tête seule) ; la composition du chemin `compose` est comptée à part, par `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` |
| C-5 (rien ne change) | aucune image demandée | `bench/scene-immobile-gpu` | zéro tâche du module, zéro soumission (seuil de `010-carte-graphique/001-gpu-sommaire-et-validation.md` et de `002-boucle-d-image/001-frame-sommaire-et-validation.md`) |
| C-3 | cent recompilations du graphe après la fin du chargement (étendue, niveau, variante, capture) | `recompiling_the_graph_compiles_no_pipeline` ; `bench/pipelines-chargement` | **une recompilation du graphe ne compile aucun pipeline** : le compteur de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ne bouge pas |
| C-2 | allocateur de comptage, cent images après échauffement | `image_graph_allocates_nothing_once_warm` | 0 |
| C-6 | images régulières pendant une recompilation et un glissé de fenêtre | `bench/pacing` (scénario « recompilation en fond ») | écart-type < 0,5 ms |
| C-7 | le verrou de la caméra placé juste avant la soumission | `bench/latence` (avec `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) | seuil de C-7 |
| C-8, C-9 | parité et réglages | essais de parité du registre | 100 % |
| C-10 | fusion (B-GPU-4), temps processeur du graphe (B-GPU-9), passes sautées, coupures par carte | `bench/prep-gpu-tuiles`, `bench/graphe-rendu`, puis `scene-*` en P3 | budget de C-10 (`docs/regles/05-criteres-chiffres.md`) (P3) |
| C-11 | sans objet ici : aucun pixel changé ; captures côte à côte en P3 | — | — |
| B-GPU-9 graphe immobile | temps processeur par image et nombre d'enregistrements : immobile, caméra seule (avant et après G1), un panneau, résolution qui glisse, une passe changée sur 200, recompilation, allers et retours de niveaux | `bench/graphe-rendu` (annoncé, écrit au lot `graphe-L1`) | publié ; décide `order`, `extent.headroom_permille`, `cache.variants` |
| B-GPU-5 partage de mémoire | pic, borne basse, écart à elle, écart à l'optimum exact (MiniMalloc, outil du banc), somme des tailles, ordre `memory` contre `declared`, regroupement par sorte de commande | `bench/prep-gpu-alias`, `bench/graphe-rendu` | **écart à la borne basse au plus 10 %** (proposé) |
| Réservoir par appareil contre par image en vol | temps de la carte et pic, deux sorties et une | `bench/graphe-rendu` (scénario « réservoir ») ; `render_graph.arena.measure` | décide `arena.scope` sur la machine de mesure |
| Coupures `precise` contre `coarse` | temps de la carte d'une forme réelle | `render_graph.cuts.measure` ; B-GPU-2 | décide la ligne de la table de la machine de mesure |
| Fusion, et longue passe coupée en 1, 2, 4, 8 bandes sur tuiles | temps de la carte | B-GPU-4 `bench/prep-gpu-tuiles` | décide la table de la fusion et la coupe des passes `splittable` sur tuiles |
| Compilation | durée pour 50, 300 et 1 000 passes | `bench/graphe-rendu` | proposé : 1 ms pour 300 passes et 1 000 ressources |

**Essais unitaires et d'intégration** (chacun avec sa faute posée, vue rouge) :

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `cuts_are_derived_never_written` | toute coupure vient d'une déclaration ; aucune API n'en pose une à la main | `graphe-L1` |
| `undeclared_resource_cannot_be_bound` | un jeton d'une autre passe ne résout pas (compile : essai de non-compilation pour l'absence d'API ; exécution : refus du jeton étranger) | `graphe-L1` |
| `strict_replay_accepts_every_compiled_form` | chaque forme compilée, rejouée contre le modèle de Direct3D 12 et de Vulkan, ne manque aucune coupure, sur des graphes tirés au hasard (graine fixe) | `graphe-L1` |
| `drawn_forms_are_right_whatever_is_skipped` | des graphes tirés au hasard, dont une image peut sauter des passes, passent le rejeu strict pour chaque ensemble de passes sautées (demande 153) | `graphe-L1` |
| `an_output_leaves_right_without_its_last_optional_pass` | la sortie part dans sa disposition quand sa dernière passe, facultative, est éteinte (demande 153) | `graphe-L1` |
| `memory_order_lowers_the_peak` | sur un graphe connu, l'ordre `memory` baisse le pic sous l'ordre `declared` | `graphe-L1` |
| `memory_and_declared_orders_give_the_same_image` | l'ordre de référence : les deux ordres donnent la même image, au pixel près, sur le backend de référence | `graphe-L1` |
| `anchors_hold_in_both_orders` | une passe ancrée reste après son ancre, en `memory` comme en `declared` | `graphe-L1` |
| `aliased_transients_share_ranges_on_every_backend` | deux transitoires de vies disjointes partagent une plage ; la coupure `Alias` est posée ; sur le backend de référence et Metal | `graphe-L1` |
| `aliased_transients_on_two_queues_never_overlap_in_time` | deux transitoires aliasées sur deux files différentes sans attente entre elles : séparées par le placement, ou leur vie étendue jusqu'au point de synchronisation | `graphe-politiques` (deux files) ; sa forme à une file dans `graphe-L1` |
| `first_use_of_an_aliased_resource_initializes_it` | la première passe d'un occupant écrit tout, ou reçoit un `Discard` d'entrée ; une première passe qui lit est refusée | `graphe-L1` |
| `arena_change_drops_the_kept_tapes_of_its_forms` | un réservoir refait rend les bandes gardées de ses formes ; aucune bande d'une génération passée n'est soumise | `graphe-L1` |
| `kept_tapes_do_not_survive_a_new_form` | à l'échange d'une forme, ses bandes gardées sont rendues ; la première image enregistre tout | `graphe-L1` |
| `one_mip_costs_one_range` | une passe qui touche un niveau d'une texture de douze niveaux produit un seul intervalle | `graphe-L1` |
| `metal_form_has_no_layout_cut` | aucune coupure `Layout` dans une forme compilée pour Metal | `graphe-L1` |
| `coarse_cuts_compile_a_correct_form` | `cuts.mode = coarse` passe le rejeu strict et donne la même image | `graphe-L1` |
| `shape_unchanged_compiles_nothing` | une image sans contribution neuve ne lance aucune compilation | `graphe-L1` |
| `extent_change_under_capacity_never_recompiles` | une étendue qui glisse sous la capacité ne recompile rien et ne recrée rien | `graphe-L1` |
| `compilation_never_stalls_the_image` | une compilation longue (simulée) laisse les images partir avec l'ancienne forme | `graphe-compilation-de-fond` |
| `at_most_one_compilation_in_flight_per_output`, `a_new_demand_cancels_an_idle_compilation_by_its_ticket`, `a_cancelled_compilation_gives_back_its_work_and_keeps_the_form`, `a_cancel_by_command_keeps_the_form_until_a_new_demand`, `an_interrupted_compilation_keeps_the_form_and_waits_for_a_new_demand`, `steady_demands_never_starve_the_form`, `compile_priority_follows_what_the_person_sees`, `a_busy_module_posts_again_at_its_next_service`, `cases_held_by_an_ended_life_are_waited_by_the_retry_delay`, `a_full_job_table_posts_again_after_the_retry_delay`, `a_stopping_scheduler_is_never_asked_again`, `outputs_past_the_cap_take_their_turn_by_priority_then_age`, `a_new_arena_alone_binds_again_without_compiling`, `a_code_deposited_during_the_flight_enters_with_the_form`, `a_compilation_end_downcasts_to_its_work`, `a_cancelled_work_compiles_nothing`, `status_says_the_compilation_in_flight`, `stats_read_counts_posted_cancelled_interrupted_and_refused` | la compilation en travail de fond : une en vol par sortie, la dernière demande, l'annulation d'un travail qui n'a pas commencé, la non-famine, la priorité, les poses refusées, la surface (chaque faute posée à R3.10) | `graphe-compilation-de-fond` |
| `module_reload_recompiles_in_place` | un contributeur rechargé : la forme est remplacée en place, la fenêtre gardée | `graphe-sortie` |
| `still_image_records_nothing_and_allocates_nothing` | empreintes inchangées : aucune bande enregistrée, zéro allocation | `graphe-L1` |
| `kept_output_skips_its_passes` | une vue `keeps_output` inchangée n'est pas soumise ; son exportation garde son image, que la lecture d'un consommateur d'essai (à la place de la composition du chemin `compose`) retrouve intacte | `graphe-L1` |
| `unchanged_view_submits_none_of_its_passes` | le passage en arrière saute aussi les passes qui ne servent qu'à la vue (profondeur, éclairage d'essai) ; aucune n'est soumise | `graphe-L1` |
| `a_texture_awaiting_residency_reads_the_neutral_texture_and_keeps_the_image` | une texture importée en attente est lue par la texture neutre ; l'image est présentée ; une image est redemandée | `graphe-L1` (Metal : en attente de `metal-L2`) |
| `a_lost_import_from_another_process_reads_the_neutral_texture` | une importation marquée perdue est lue par la texture neutre ; aucune passe sautée, aucune image perdue | `graphe-L1` |
| `a_refused_tape_loses_one_image_at_most` | une bande refusée saute son groupe ; l'image est perdue si le groupe atteint la sortie ; l'image suivante passe | `graphe-L1` |
| `pipeline_not_ready_skips_its_group` | une passe dont le pipeline n'est pas prêt saute avec son groupe, comptée | `graphe-L1` (en attente de `gpu-L6` sur une carte) |
| `recompiling_the_graph_compiles_no_pipeline` | C-3 | `graphe-L1` (en attente de `gpu-L6`) |
| `declared_unused_is_reported_and_dropped` | un usage que la réflexion dit inutilisé est retiré, sauf `keep_declared` ; un jeton seulement jamais résolu est dit, jamais retiré | `graphe-L1` (la voie de la réflexion : en attente de `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`) |
| `binding_a_removed_token_gives_the_neutral_index_and_recompiles` | `bind` d'un jeton retiré rend l'indice neutre, compte, et la sortie est recompilée avec l'usage rétabli | `graphe-L1` |
| `pass_kind_is_derived` | la nature de la passe vient de ses usages | `graphe-L1` |
| `read_stage_narrows_the_cut` | une lecture par les seuls fragments donne une coupure qui n'arrête pas les sommets, en `precise` | `graphe-L1` |
| `optional_pass_skips_its_group` | une passe facultative éteinte saute son groupe ; `render_graph.optional_reaches_output` sans repli | `graphe-L1` |
| `an_unchanged_pass_takes_its_kept_tape_back` | l'ordre tête, plan, enregistrement, rassemblement, prêt, encodage, verrou, soumission, reprise, avis | `graphe-L1` (crochets d'essai) |
| `lock_node_rewrites_the_camera_block_seen_by_every_pass` | un **nœud de verrou d'essai** posé en crochet réécrit le bloc ; toutes les passes qui le lisent voient la valeur verrouillée (backend de référence) | `graphe-L1` ; le nœud réel de `present` : son essai au lot `presentation-L4` |
| `guard_band_enlarges_the_rendered_extent` | la marge de reprojection agrandit l'étendue rendue de chaque côté | `graphe-L1` |
| `recording_spreads_over_participants` | à 1, 4 et tous les workers, les unités se répartissent et la liste garde l'ordre de soumission | `graphe-L1` |
| `contributions_never_wait` | file pleine : la contribution revient, rien n'attend | `graphe-L1` |
| `render_graph_without_outputs_costs_nothing` | module pris sans sortie : aucune tâche, aucune allocation, aucun objet de la carte | `graphe-L1` |
| `pass_timings_are_read_without_serializing` | les temps par passe se lisent sans soumettre une passe seule | `graphe-L1` (Metal : en attente de `gpu-L7` et `metal-L2`) |
| `every_setting_combination_compiles_the_strict_replay` | chaque combinaison des réglages de forme, sur les profils de capacités simulés de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, passe le rejeu strict | `graphe-L1`, puis chaque lot qui ajoute un réglage de forme |
| `every_form_starts_and_ends_on_the_main_queue` | aucune forme ne bifurque hors de la file principale de son image ni ne finit sans jonction | `graphe-politiques` |
| `fusion_and_async_coexist` | une chaîne coupée au seul point de synchronisation | `graphe-tuiles` |
| `chain_respects_the_tile_budget` | une chaîne qui dépasserait le budget de tuile lu est coupée ; une cible multiéchantillon n'est relue sous Vulkan que si l'appareil le dit | `graphe-tuiles` |
| `tile_phase_resolves_multisample_in_the_tile` | une phase `tile_dispatch` de résolution sous Metal ; ailleurs, une passe de calcul après la chaîne, même image | `graphe-tuiles` |
| `history_holes_hold_other_transients` | un historique à deux couches : d'autres transitoires dans ses trous, placement tourné à chaque image, mêmes images | `graphe-historiques` |
| `encoder_group_gives_one_encoder_under_metal4` | des passes de calcul et de copie voisines partagent un encodeur sous Metal 4 | `graphe-encodeurs` |
| `level_switch_back_reuses_the_variant` | une clé de forme déjà vue reprend la variante sans compiler | `graphe-variantes` |
| `image_graph_allocates_nothing_once_warm` | C-2 | `graphe-L1` |

Un essai dit « en attente » d'un lot de `010-carte-graphique/001-gpu-sommaire-et-validation.md` tourne sur le backend de référence dès son lot, et
sur Metal dès que le lot nommé est fusionné.

Toutes les mesures de cette table et du §8 qui citent
`bench/graphe-rendu` (C-5, le pic et la borne basse, l'ordre, le réservoir, la résolution qui glisse)
sont **transférées au lot `graphe-banc`**, avec le banc, ses fichiers et son critère ; `graphe-L1`
n'en écrit aucune.

**Exemple exécutable** : `examples/p2-fenetre` (brief de P2) passe par le graphe au lot `graphe-sortie` :
la mire est une passe de copie déclarée ; la commande `render_graph.graph.get` la montre ; sans fenêtre,
l'exemple tourne hors écran.

**Module au choix** : `render_graph_without_outputs_costs_nothing` prouve qu'il ne coûte rien sans
sortie ; le poids du module dans un jeu livré (avec et sans lui) se mesure au lot `graphe-L1` par la
taille de l'exécutable de `examples/p2-fenetre`.


#### Règles de réalisation

Chaque règle porte un identifiant stable `R1.n`, cité par les autres parties.

**R1.42** **Les essais du §12** (critère de fin) :
    - écrits dans ce lot : `guard_band_enlarges_the_rendered_extent`,
      `recording_spreads_over_participants` (à un et quatre participants, les unités et leurs
      éléments dans l'ordre de soumission, enregistrées dans le désordre),
      `every_setting_combination_compiles_the_strict_replay` (ordre, coupures, alias, portée, sur
      les cinq colonnes simulées), `kept_tapes_do_not_survive_a_new_form`,
      `a_refused_tape_loses_one_image_at_most`, la forme à une file de
      `aliased_transients_on_two_queues_never_overlap_in_time`, `undeclared_resource_cannot_be_bound`
      (avec son essai de non-compilation), `lock_node_rewrites_the_camera_block_seen_by_every_pass`,
      `declared_unused_is_reported_not_removed` (la voie de l'observation de
      `declared_unused_is_reported_and_dropped` : un usage jamais lié est dit, jamais retiré),
      `a_lost_import_from_another_process_reads_the_neutral_texture` (une importation perdue est
      lue par l'objet neutre de sa sorte, texture ou tampon, à chaque image, jusqu'à son retour ;
      la passe qui l'écrit est sautée ; R1.47) ;
    - **ne peuvent pas encore s'écrire**, chacun avec ce qui le portera :
      `memory_and_declared_orders_give_the_same_image` — comparer deux images au pixel près demande
      des passes qui dessinent (pipelines, `gpu-L6`) et la relecture d'une ressource du graphe
      (`render_graph.resource.export`, lot `graphe-diagnostic`) ; avec des effacements et des copies
      seuls, l'égalité est vraie par construction ; il part avec `graphe-diagnostic` ;
      `binding_a_removed_token_gives_the_neutral_index_and_recompiles` et
      `declared_unused_is_reported_and_dropped` lui-même, sa voie de retrait — toujours promis : aucun
      jeton n'est retiré sans la réflexion des
      pipelines (`013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`, demande S1) ; ils partent avec son premier lot ;
      `a_texture_awaiting_residency_reads_the_neutral_texture_and_keeps_the_image` — la couche ne
      publie que le compte des ressources en attente (`awaiting_residency`), pas l'état d'une
      ressource : **demande G10 à `010-carte-graphique/001-gpu-sommaire-et-validation.md`** (l'état de résidence d'une texture importée, lu par
      le plan) ; il part avec elle ; `pipeline_not_ready_skips_its_group` et
      `recompiling_the_graph_compiles_no_pipeline` — la couche n'a pas encore d'état des pipelines
      ni le compteur de C-3 (`gpu-L6`) ; `pass_timings_are_read_without_serializing` — les portées
      de temps sont posées (R1.32), leur relecture attend `gpu-L7` ; la forme à deux files de
      `aliased_transients_on_two_queues_never_overlap_in_time` part avec `graphe-politiques` ;
    - la valeur vue par chaque passe dans `lock_node_rewrites_the_camera_block_seen_by_every_pass` :
      l'essai vérifie que chaque passe lit l'adresse que le verrou réécrit ; la réécriture elle-même
      (`rewrite_before_submit`, P166) n'est pas publique dans la couche : la valeur lue part avec le
      lot de `010-carte-graphique/001-gpu-sommaire-et-validation.md` qui la publie.

**R1.43** **Le poids du module dans un jeu livré** (§12, « Module au choix ») se mesure au lot
    `graphe-sortie`, quand `examples/p2-fenetre` passe par le graphe.

**R1.51** **Metal** (critère de fin du §14) : le vrai backend Metal n'exécute pas encore de dessin ni de
    copie enregistrés par une bande — les lots `metal-pont-dessin` (la frontière qui pose les commandes
    de rendu) et `metal-dessin` (leur réalisation) ne sont pas fusionnés. **Sont en attente sur Metal**,
    pour cette raison, tous les essais qui jouent une image sur un appareil : ceux de `nodes_tests`
    (le plan, l'enregistrement, le rassemblement, les bandes gardées, les unités d'une passe longue,
    `lock_node_rewrites_the_camera_block_seen_by_every_pass`,
    `a_lost_import_from_another_process_reads_the_neutral_texture`,
    `a_refused_tape_loses_one_image_at_most`, `recording_spreads_over_participants`,
    `image_graph_allocates_nothing_once_warm`) et ceux de `graphs_tests` qui font des objets et jouent
    des images (`compilation_never_stalls_the_image`, `kept_tapes_do_not_survive_a_new_form`,
    `undeclared_resource_cannot_be_bound`, les réservoirs par image en vol, les objets neutres), en
    attente de **`metal-pont-dessin` puis `metal-dessin`**. Les essais de la compilation et du plan
    (`compile/tests.rs`, `image_tests.rs`), sans appareil, tournent partout. Le critère de fin du §14
    le dit.

**R1.53** **Le banc** `bench/graphe-rendu`, ses fichiers et son critère sont **transférés au lot
    `graphe-banc`** (§12, §14), qui le mesure avant et après `graphe-compilation-de-fond` (l'ancien texte `084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande` (archive) point 12 bis).
