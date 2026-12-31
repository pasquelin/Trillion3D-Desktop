# presentation — 12. Plan de tests et de mesures
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| **C-7** latence de l'entrée à l'affichage | protocole ci-dessous | `bench/latence` | **médiane au plus 1,5 T et p99 au plus 2,5 T**, T la période de l'écran, sur la machine de mesure, à la caméra, une image en vol, à la cadence de l'écran (question 3 (a) du §13.4, DEC-251 ; ligne de C-7 de `05-criteres-chiffres.md`, demandée au §13.6) |
| **C-6** régularité | intervalles entre heures d'affichage successives (côté écran) et entre départs d'image (côté moteur), hors échauffement ; erreur d'animation par image (§3.14) ; à la cadence de l'écran, à 60 Hz, au plafond à la moitié de la cadence, avec et sans fréquence variable, à une et deux images en vol | `bench/pacing` | écart-type du temps d'image < 0,5 ms ; 1 % les plus lents ≥ 90 % de la moyenne ; erreur d'animation publiée (p99) |
| **C-5** scène immobile, part de la présentation | présentations par seconde sans image neuve ; réveils du design par seconde | `bench/scene-immobile-gpu` (partie présentation) | 0 présentation ; **0 réveil** de nos fils sans redessin (le seuil de DEC-241), sauf les exceptions de la table « Les réveils au repos » du §6, chacune comptée à part, avec sa plateforme et la condition qui la fait (dans le repli de Windows : une manette XInput branchée, gilrs lancé ; Linux : gilrs) ; sans manette, et sous macOS : 0 réveil attendu ; **sous Windows par GameInput, 0 réveil de notre fait** : les réveils dus à des lectures d'une manette immobile, s'il y en a, comptés à part par modèle de manette (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)) ; **et, manette posée, ce qui part à l'image** (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive), point 14) : par modèle, lectures par seconde, enregistrements écrits, changements retenus sous le plancher, réveils du conducteur et images dessinées, au plancher par défaut et à 0 ; attendu : 0 image sous le plancher ; les fils propres du moteur d'exécution de GameInput, comptés à part (§13.1) |
| **C-2** zéro allocation | allocateur qui compte, fenêtre ouverte sur une image et sur un pas de `p2-fenetre`, entrées injectées, sans saisie de texte | `input_path_allocates_nothing`, `gameinput_path_allocates_nothing` (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive) : la source GameInput d'essai, partout ; et sur la CI de Windows, le vrai moteur d'exécution), `present_loop_allocates_nothing`, `image_glance_allocates_nothing` | 0 allocation de notre code ; ce qu'alloue winit dans la fenêtre est relevé à part et publié (§13.2) ; GameInput a son propre tas, que l'allocateur qui compte ne voit pas : la CI de Windows publie à part la croissance de la mémoire privée du processus d'essai sur dix mille lectures, relevée hors du processus, et la dit comme telle (§3.9) |
| **C-3** zéro compilation après le chargement | changement de profil HDR en marche | `hdr_profile_change_compiles_nothing` | 0 |
| **C-8**, **C-9** | parité des surfaces ; couverture des réglages | tests de P1 | 100 % |
| **C-1** | construction incrémentale de `t3dd_input`, crate feuille | `bench/temps-de-build` | celui de P0 |
| **C-10**, **C-11** | ce design ne rend rien : rien à mesurer ici ; C-10 se lit en P3 en images **rendues** (T-LAT-15) | — | — |

**Le protocole de `bench/latence` (C-7).** Les pas, dans l'ordre :

1. **La machine et la commande** : la machine de mesure, son système, l'écran (modèle, définition,
   **cadence fixée** pour la série, fréquence variable allumée ou non), la commande, le commit ; un
   build sans instrumentation (DEC-094).
2. **La scène** : `examples/p2-fenetre` à partir d'`exemple-L2` : une commande d'entrée de visée
   (`look`, genre `motion`) liée à la souris par une ligne de la carte ; la caméra en tient le lacet.
   **Comment l'image en est une fonction pure, sans shader** : la mire est une bande panoramique plus
   large que la fenêtre ; chaque image copie dans l'image de sortie la fenêtre de la bande décalée de
   « lacet × pixels par radian » (modulo sa largeur), par une copie d'encodeur de copie (`010-carte-graphique/001-gpu-sommaire-et-validation.md`
   §3.10), puis la présente par `copy`. **Aucune valeur en dur** : la largeur de la bande est celle
   de l'image de la mire, lue ; les pixels par radian sont une règle (la largeur de la bande pour un
   tour, ÷ 2π) ; la sensibilité de `look` est le profil de source de la souris dans la carte de
   l'exemple (`input/map.ron`), une donnée que le joueur règle par `input.shape.set`. À partir d'`exemple-L3`, la même règle par un rendu (une
   passe qui lit le bloc de la caméra), ce qui permet le cas « relue avant la soumission ».
3. **Le stimulus injecté** (série A) : un script appelle `input.event.simulate` avec un mouvement de
   souris à intervalles **qui ne sont pas un multiple de la période de l'écran** (fixés dans la
   fiche du banc), sur un nombre d'événements fixé ; chaque injection a son identifiant et l'heure
   de son acceptation. C'est **le même chemin** que l'entrée réelle (§3.10).
4. **Le stimulus réel** (série B) : la souris bougée par une personne ou un appareil, datée par le
   chemin de la plateforme (heure de réception, ou du système quand elle existe : la source d'heure
   est publiée avec le chiffre).
5. **La correspondance** : pour chaque événement, la première image **affichée** dont
   l'enregistrement de marqueurs le contient (§3.14 : identifiant d'injection, ou heure de l'entrée la
   plus récente lue). Latence = heure d'affichage rapportée − heure de l'événement, avec sa
   décomposition (événement → lecture, lecture → soumission, soumission → fin GPU, fin GPU →
   affichage).
6. **Les cas** : une et deux images en vol ; `fifo_paced` contre `mailbox` et `immediate` là où ils
   existent ; caméra relue au début de l'image seulement (dès `exemple-L2`) contre aussi avant la
   soumission (dès `exemple-L3`, qui demande `presentation-L4`) ; fréquence variable allumée et
   éteinte ; à la cadence de l'écran et à 60 Hz.
7. **Ce qui est publié** : médiane, p90, p99, maximum, par cas ; la part des heures d'affichage
   **estimées** (attendue nulle sous Metal avec `gpu.metal.presented_times = keep`, hors images
   lâchées par la borne de la garde, comptées ; toutes avec `estimate`) ; la latence de la caméra et celle d'une commande qui
   passe par la simulation (le personnage), séparément ; la machine.
8. **Ce que la mesure ne contient pas, écrit à côté du chiffre** (DEC-157, T-LAT-16) : la pile
   d'entrée du système avant l'heure de l'événement ; le balayage de l'écran et la réponse de la
   dalle après l'heure d'affichage rapportée. C-7 se publie comme **latence mesurée par le moteur**,
   jamais comme latence de bout en bout. Aucun capteur ne sert (DEC-157) : nos
   marqueurs font la mesure, sous Metal aussi (LAT-R8).

**Les bancs, et où ils tournent** (code et fiches écrits par un agent de mesures, `docs/regles/gabarits/banc.md`, dans les lots `bancs-L1` à `bancs-L3` du §14) :

| Banc | Question | Machine |
|------|----------|---------|
| B1 `bench/pilote-de-rythme` | notre pilote contre un outil de fabricant ; une et deux images en vol ; carte à pleine charge puis à 70 % ; règle et hystérésis de `auto` ; marges du départ tardif | Metal ici ; Windows (Reflex, Anti-Lag 2) et Vulkan dès qu'une machine existe |
| B2 `bench/modes-de-presentation` | `fifo_paced`, `mailbox`, `immediate` : latence, images jetées, énergie ; lien d'affichage à une et deux images ; lien posé sur le fil principal contre une boucle propre | Metal ici ; Vulkan sur pilote réel |
| B3 `bench/reprojection-tardive` | coût et latence de la rotation tardive, largeur de la marge, artefacts de bord ; coût du verrou par la carte graphique | Metal, après le premier shader |
| B4 `bench/regularite` (fondu dans `bench/pacing`) | C-6 avec erreur d'animation, avec et sans fréquence variable ; marge du plafond variable | partout |
| B5 `bench/precision-limiteur` | précision de l'attente du fil de présentation à 60, 120, 240 et 480 Hz ; processeur brûlé par l'attente active | macOS ici ; Windows, Linux ensuite |
| B6 `bench/entree-haute-frequence` | coût d'une souris à 1 000 et 8 000 Hz sur son producteur ; âge de l'entrée par genre et par chemin (winit, natif, GameInput, gilrs, XInput) ; coût de l'interrogation de XInput sur une case vide ; écart de l'heure de réception à l'heure du système là où elle existe ; **sous Windows (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive))** : par modèle de manette (Xbox filaire et sans fil, DualSense, Switch Pro, une manette HID générique), l'âge par GameInput contre le repli, les lectures produites au repos et ce qu'elles font dessiner (au plancher par défaut et à 0), le coût par lecture, le comportement de la poignée du répartiteur (PW46), les fils propres du moteur d'exécution, l'erreur de la paire d'horloges, ce qu'alloue GameInput, le moteur d'exécution de Windows d'origine contre celui du jeu | macOS ici ; Windows dès qu'une machine existe |
| B7 `bench/hdr-sortie` | coût de la passe de sortie en flottants de 16 bits et en PQ | Metal (EDR) ici |
| B8 `bench/latence-materielle` | conçu, non lancé (DEC-157) | — |
| B9 `bench/generation-images` | P3 | — |
| B10 `bench/carte-entrees` | coût d'un pas sans événement avec 10, 100 et 1 000 lignes ; coût d'un front ; précision d'un `held` et d'un `double` contre l'heure injectée ; coût de l'échange de la carte d'un joueur | partout (aucun appareil réel) |

**Le cas « garde des images présentées contre sans garde », sous Metal** (demandé par `010-carte-graphique/001-gpu-sommaire-et-validation.md`
§13.6, l'ancien texte `005-le-contrat-des-modules-repris` (archive), ligne 13 ; porté par `bench/pacing`, le banc que `010-carte-graphique/001-gpu-sommaire-et-validation.md` nomme et que son
réglage `gpu.metal.presented_times` cite en `to_measure` ; dans ce design, B2 est
`bench/modes-de-presentation`, et `bench/pacing` celui de C-6). Sous Metal, pour avoir les heures
vraies d'affichage, la surface garde chaque image présentée jusqu'à ce qu'elle ait son heure (P149).
Le cas fait varier : le nombre d'images de la couche (`maximumDrawableCount`) à 2 puis à 3, par
`present.layer_images` (§9 ; la règle `auto` est k + 1, et le banc la force pour séparer le nombre
d'images de k) ; avec
et sans lien d'affichage ; `gpu.metal.presented_times` à `keep` puis à `estimate`. Il relève, par
combinaison : les acquisitions qui attendent et celles qui expirent (comptes de la surface), les
mises à jour du lien sans image, les images lâchées par la borne de la garde, et la régularité de
C-6. **Ce qu'il tranche** : si la garde coûte une image à la couche, au-delà du bruit (DEC-103,
règle 9 de `05-criteres-chiffres.md`) (des acquisitions qui attendent ou expirent avec `keep`, et non
avec `estimate`, au plus grand nombre d'images), le retour du bloc
d'heures d'`addPresentedHandler:`, qui ne revient que par un amendement de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, la mesure à
l'appui (DEC-086) ; sinon, la voie sûre reste. Lot : `bancs-L1` ; sur la machine de mesure ; Metal
seulement, la question ne se posant pas ailleurs (`010-carte-graphique/001-gpu-sommaire-et-validation.md`, ligne du réglage).

**Les essais.** Chacun est nommé là où le design le promet ; la liste, par crate :

- `t3dd_platform` : `window_off_costs_nothing`, `window_off_in_operation_costs_one_parked_thread`,
  `stale_window_handle_refused`, `window_native_destroyed_on_main_thread`,
  `shutdown_releases_surfaces_before_windows`, `window_visibility_requests_reach_the_system`,
  `focus_loss_releases_held_keys`, `cursor_recenter_never_jumps`, `pump_runs_no_engine_task`,
  `display_rate_read_not_assumed` (source d'écrans d'essai à 144 Hz), `display_list_read_is_bounded`,
  `window_conformance` (le jeu d'essais de §3.20, sur winit et la réalisation d'essai) — lot
  `fenetre-L1` ; `surface_released_before_suspend_returns` (poignée de main d'Android, simulée sur le
  backend de référence), `display_change_notice_rereads`, `idle_window_never_polls` — lot `fenetre-L2`.
- `t3dd_input` : `input_off_costs_nothing`, `device_slot_reused_with_new_generation`,
  `ring_overflow_resyncs_held_buttons`, `stamp_rejected_on_skew`, `board_read_is_bounded`,
  `input_path_allocates_nothing`, `input_conformance` — lot `entrees-L1` ; `input_age_same_for_every_kind`,
  `injected_input_takes_the_real_path`, `injected_motion_seen_by_image_glance`, `input_replay_is_exact`,
  `two_local_players_two_sources`, `sub_step_press_is_never_lost`, `input_map_round_trips`,
  `input_map_load_off_frame`, `input_map_reload_keeps_held_keys`, `input_map_swap_waits_for_image_glance`,
  `ambiguous_rows_refused_at_load`, `held_gesture_timed_on_event_clock`,
  `player_row_written_through_settings`, `single_player_uses_the_only_profile`,
  `players_without_profile_are_refused_by_name`, `idle_step_costs_one_compare_per_ring`,
  `mouse_smoothing_off_by_default`, `image_glance_allocates_nothing`, et, par l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive) points
  26 et 27 : `resting_pad_noise_under_floor_writes_nothing` (une manette posée qui rapporte un bruit
  sous le plancher : aucun enregistrement, la case prend la valeur exacte, rien de neuf pour le
  conducteur ; au-dessus, un enregistrement à sa valeur exacte), `slow_drift_crosses_the_floor`,
  `trigger_released_step_by_step_reads_zero`, `axis_value_read_is_exact_under_the_floor`,
  `pad_path_falls_back_when_gameinput_is_missing`, `pad_path_blocks_when_fallback_is_refused`,
  `pad_path_forced_by_setting`, `windowless_auto_loads_no_pad_path` (sans fenêtre, `auto` vaut
  `off`), `xinput_path_off_windows_reads_as_auto` — lot `entrees-L2` ;
  `pad_thread_only_where_gilrs_serves`, `gilrs_threads_counted_after_stop` — lot `entrees-L3` ;
  `gameinput_brief_press_gives_two_fronts`, `gameinput_age_is_that_of_a_key`,
  `gameinput_reading_keeps_its_system_time`,
  `gameinput_history_lost_is_counted_and_resynced`, `gameinput_departure_releases_held_buttons`,
  `gameinput_buttons_map_by_position`, `gameinput_rest_wakes_nothing`,
  `gameinput_path_allocates_nothing`, `gameinput_missing_runtime_falls_back`,
  `gamepad_status_tells_the_path_and_its_reason`, et, après la troisième conformité (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive),
  points 11 et 25) : `gameinput_work_left_is_resumed_without_wait` (une source d'essai dont la
  tranche laisse du travail : rappelée sans attendre, le relâché d'une manette immobile écrit à la
  tranche suivante), `gameinput_stuck_handle_falls_back_to_aims` (une poignée d'essai qui reste
  levée file vide, puis un `Dispatch` d'essai qui dit toujours « il reste du travail » sans rien
  livrer : déclarée bloquée après `input.gameinput.stuck_handle_wakes` passages vides, puis lue aux
  visées, rien perdu, l'état dit) — lot `entrees-gameinput` (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive)) ;
  `one_press_one_front_per_platform`, `pad_kind_has_one_producer_on_windows`,
  `xinput_unseen_change_is_counted`, `xinput_read_aimed_before_each_use` — lot `entrees-L4`.
- `t3dd_win32_bridge`, pour GameInput (l'ancien texte `012-gameinput-des-p2-pour-les-manettes-sous-windows` (archive) ; lot `entrees-gameinput`) :
  `gameinput_session_is_not_send` (compilation), `gameinput_callbacks_removed_before_their_state`,
  `gameinput_departure_during_walk_releases_once`, `gameinput_runtime_stays_loaded_after_the_session`,
  `gameinput_reopens_the_same_runtime`, `gameinput_device_callback_state_pinned_before_registration`,
  `gameinput_loader_searches_only_known_dirs`, `gameinput_wrong_machine_falls_back`,
  `gameinput_failed_candidate_tries_the_next`,
  `gameinput_refuses_an_older_api` — sur la CI de Windows, avec un moteur d'exécution d'essai quand
  la frontière le permet ; et, **le vrai moteur d'exécution présent sur la CI de Windows** (question 10
  du §13.4), sinon sautés et dits : `gameinput_every_used_method_answers`,
  `gameinput_runtime_rest_wakes_nothing` (dix secondes sans lecture : aucun signal de la poignée),
  `gameinput_handle_rearms_after_dispatch` (PW46 : la poignée après une tranche qui vide la file,
  puis après une tranche qui en laisse ; le comportement relevé au rapport),
  `gameinput_runtime_threads_counted` (les fils du processus avant le chargement, la session
  ouverte sans manette, avec une manette synthétique, après l'arrêt d'`input` : la liste au rapport),
  `gameinput_synthetic_pad_reaches_the_ring` (une manette synthétique par l'interface
  d'automatisation de la version 4.1, GI1, si elle sert sans redistribuable installé `[à vérifier]`),
  `gameinput_leaves_raw_input_registration_alone`.
- `t3dd_present` : `present_off_costs_nothing`, `every_present_wait_is_bounded`,
  `lost_image_is_counted_with_reason`, `no_wait_on_frame_threads_for_present`,
  `present_loop_allocates_nothing`, `resize_never_waits_for_gpu_idle`,
  `notice_ring_never_fills_when_present_thread_lags`, `apple_surface_loan_round_trip`,
  `surface_loan_keeps_the_rendered_image`, `apple_surface_destroyed_on_main_thread`,
  `metal_child_view_hosts_the_layer_on_winit_view` (sur
  la machine de mesure : la vraie vue de winit, adossée et sans couche à elle, reçoit la vue fille
  de `010-carte-graphique/001-gpu-sommaire-et-validation.md` sous ses sous-vues, et les clics, le curseur et le redimensionnement passent ; l'essai
  de `010-carte-graphique/001-gpu-sommaire-et-validation.md` du même objet tourne sur une vue nue dans `metal-pont-L1`. **Sur une machine sans
  écran ni carte au plancher**, CI comprise, il se dit « skipped » sans paniquer, comme les essais
  à carte de `010-carte-graphique/001-gpu-sommaire-et-validation.md` (l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive), ligne 23) : `tools/check.sh` ne casse pas, et la preuve est
  tenue par le contrôle complet d'avant fusion sur la machine de mesure), `present_stop_keeps_windows`,
  `restart_never_makes_two_surfaces_on_one_window`, `failed_output_restarts_a_bounded_number_of_times`,
  `stale_layer_image_is_replaced_once`,
  `present_reload_recreates_surfaces_in_kept_windows`,
  `failed_present_thread_hands_its_surface_to_the_main_thread` — lot `presentation-L1` ; `idle_present_thread_sleeps`, `in_flight_auto_switches_with_hysteresis`,
  `fixed_display_cap_uses_integer_divisor`, `vrr_cap_below_range_top`,
  `missed_image_never_doubles_present`, `present_mode_change_without_restart`,
  `present_mode_change_is_announced`, `late_start_goes_at_signal_when_wait_is_imprecise`,
  `late_start_margin_comes_from_measured_wait`, `system_image_requests_coalesce_into_one_image`,
  `present_passes_no_target_time_while_a_link_serves`, `link_settings_go_through_the_control`,
  `present_thread_rereads_the_link_after_every_park`, `display_link_ends_and_comes_back_with_its_surface`,
  `device_loss_keeps_windows_and_recreates_surfaces` — lot `presentation-L2` ;
  `late_marker_never_lands_in_a_reused_slot`, `milestone_is_read_with_its_image`,
  `markers_always_written` — lot `presentation-L3` ; `camera_relatched_before_submit`,
  `hdr_profile_change_compiles_nothing` — lot `presentation-L4`. Tous sur le backend de référence de
  `010-carte-graphique/001-gpu-sommaire-et-validation.md`, avec une source de rythme d'essai (heures inventées), en CI sur les trois systèmes.
- `t3dd_vendor_latency` : `vendor_sleep_called_on_present_thread`, `markers_posed_with_module_off` —
  lot `basse-latence-L1`.
- `t3dd_xr` : `gaze_and_hands_never_logged` ; `xr_busy_retry_is_bounded_by_the_runtime_deadline`
  (l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive) : la règle de la reprise, une fonction sûre essayée sans runtime ni casque, avec un
  appel d'essai qui rend `gpu.queue_busy` un nombre choisi de fois et une échéance inventée : la
  reprise cède son tour et refait l'appel tant que l'échéance moins la marge n'est pas passée,
  s'arrête à la borne, compte `busy_retries` et `busy_lost`, rend `LostReason::RuntimeQueueBusy`,
  et ne prend aucun verrou ni sommeil) ; `xr_card_refusal_is_returned_unchanged` (l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive) :
  un refus `gpu.path_blocked { capability: "xr_session" }` de la création de la session revient
  tel quel par `xr.session.create`, sans être changé en `xr.blocked` ; la création est remplacée
  par une fonction d'essai, sans runtime) — lot `xr-L1` ;
  `xr_compositor_blocked_until_a_layer_is_received` (l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive) : sous visionOS, sans couche
  reçue, `xr.session.create` rend `xr.blocked { reason: "compositor_layer_not_received" }` avant
  tout appel à `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; la décision est une fonction sûre, essayée sur toute machine) — lot `xr-L2`.
- `t3dd_openxr_bridge` : les essais des entrelacements et des classes du §10 — lot `openxr-pont-L1`.
  L'essai `xr_session_refused_until_audited` est à `010-carte-graphique/001-gpu-sommaire-et-validation.md`, avec la création de la session
  (question 8 (a), DEC-251) : réécrit par les retouches de son ancien texte `007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees` (archive), il couvre les trois
  frontières, Metal compris (F34), sans instance ni runtime ; ses essais qui ont besoin d'une
  instance prennent `openxr` avec `loaded` en dépendance d'essai, sur le runtime de simulation là où
  il tourne, sinon sautés et dits : **`xr-L1` ne les porte pas**, et ne dépend pas d'`openxr-pont-L1`
  pour eux (l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive)).
- frontières : les essais des entrelacements et des classes du §10, sous les sanitiseurs de leur
  plateforme quand l'outil le permet — chacun dans le lot de sa frontière.

**Ce que prouvent les essais du lien d'affichage et des fins de la surface, et comment ils
tournent hors d'Apple.** Le chemin d'Apple (prêt sans retour, réglages par le contrôle, réveil par
le lien) n'est pas choisi à la compilation : il est pris quand la surface l'exige (Metal) **ou
quand l'essai le force**, par la réalisation d'essai de `WindowBackend` (§3.20), qui joue le fil
principal et compte ce qu'elle a fait sur ce fil. Le lien et son contrôle sont vus du fil de
présentation par deux ports privés de `t3dd_present` (des traits de la crate, jamais publics) :
`LinkUpdates` (que la surface de Metal remplit par `link_update`, et l'essai par une `ArrayQueue` d'une
place, la plus récente gagnante, et `Thread::unpark`, U1) et `LinkControlPort` (que `DisplayLinkControl` remplit, et l'essai
par un enregistreur qui note le fil de chaque appel). Hors d'Apple, ces essais tournent donc en CI
sur le backend de référence ; sur la machine de mesure, ils tournent aussi sur Metal.
- `apple_surface_destroyed_on_main_thread` (`presentation-L1`) : à la fermeture d'une fenêtre, la
  surface passe par la case de prêt sans retour ; le fil principal invalide le lien **avant** de
  retirer la vue fille, puis la surface lâche son porteur de la fenêtre, **puis** le fil principal
  lâche le sien ; aucune surface n'est lâchée par le fil de présentation. (Ce que devient le lien
  est à `display_link_ends_and_comes_back_with_its_surface`, `presentation-L2`.)
- `device_loss_keeps_windows_and_recreates_surfaces` (`presentation-L2`, qui dépend aussi de `gpu-L8`, où la réouverture s'écrit ; le chemin qu'il essaie est celui de `presentation-L1`) : une perte de la carte
  provoquée sur le backend de référence, avec `gpu.lost.policy = reopen` : les fenêtres gardent
  leurs identifiants et leurs générations et restent ouvertes ; l'arrêt de `present` rend la main
  sans attendre (sa durée dans le lot de service est relevée contre la part de S3) ; chaque
  surface est détruite une fois, par le fil principal ; après la réouverture, une surface neuve par
  fenêtre, jamais deux à la fois, et une image par fenêtre.
- `present_stop_keeps_windows` (`presentation-L1`) : `module.disable present` : les fenêtres
  restent ouvertes et leurs entrées lues ; plus aucun fil de présentation (`task.thread.list`),
  aucune image due, aucun réveil de nos fils pendant la fenêtre de l'essai ; `module.enable present`
  rend une surface et une image par fenêtre.
- `present_reload_recreates_surfaces_in_kept_windows` (`presentation-L1`) : un réglage appliqué par
  rechargement (`present.wait.method`) : mêmes fenêtres, surfaces et fils neufs, une image chacune.
- `failed_present_thread_hands_its_surface_to_the_main_thread` (`presentation-L1`) : une source de
  rythme d'essai rend une erreur, puis, dans un deuxième cas, panique, et, dans un troisième, la
  sortie est arrêtée par le jeton pendant un prêt de taille (l'essai déroule la panique,
  comme le jeu livré) : dans les trois cas, la surface passe par la case de prêt marquée « à
  détruire », sans la file des demandes, et le fil principal la détruit ; la fenêtre reste ouverte.
  Puis les mêmes fins **pendant un prêt** : une panique pendant un prêt de création, et une pendant
  un prêt de taille ; le fil principal, en finissant l'appel, trouve le mot « orpheline » et
  détruit la surface au lieu de la rendre (la surface tout juste créée comprise) ; à la fin de
  l'essai, aucune surface, aucune entrée de la frontière et aucun prêt ne restent (`present.output.list`).
- `restart_never_makes_two_surfaces_on_one_window` (`presentation-L1`) : un `module.enable present`
  posé juste après un `module.disable present`, avant que le fil principal ait fait la destruction
  (l'essai retient la réalisation d'essai de la boucle un tour), puis, dans un second cas, **l'ancien
  fil retenu dans un appel de présentation d'essai qui ne rend pas** : le fil neuf ne pose aucune
  demande de création tant que son échange « aucune surface » → « prêtée » (ailleurs : → « chez le
  fil de présentation ») échoue, il est réveillé par celui qui libère la case, et non par une
  relecture, et il n'a consommé aucune reprise ; à aucun moment deux surfaces ne tiennent la même
  fenêtre ; `present.output.list` passe par `releasing` (« ancienne surface pas encore remise »),
  `creating`, `running` ; le jeton d'arrêt du fil neuf le sort de son attente.
- `failed_output_restarts_a_bounded_number_of_times` (`presentation-L1`) : une source d'essai qui
  échoue à chaque départ : la sortie est relancée par `present.output.restart` posée en interne
  (`reason = failure`), qui avance le compte d'un, `present.output.max_restarts` fois et pas une de
  plus, chaque reprise comptée, écrite au journal et dite par `present.output_restarted`, chaque
  échec par `present.output_failed` ; puis la sortie reste `failed`, `present.status` dit la cause,
  le compte et la commande ; `present.output.restart` lancée de dehors (sans `reason`) la relance et
  remet le compte à zéro ; une source qui échoue après `present.output.healthy_run_ms` de marche
  (une horloge d'essai) voit son compte repartir de zéro ; avec `stay_failed`, aucune reprise ; un
  arrêt par le jeton ne pose aucune reprise.
- `stale_layer_image_is_replaced_once` (`presentation-L1`) : une image de la couche dont la taille
  a changé est refusée `gpu.surface.image_stale` ; ce design en prend une seule autre dans le même
  tour (sans lien) et présente l'image rendue sur `compose`, ou la compte `Lost(Recreating)` sur
  `copy` ; jamais deux reprises dans un tour.
- `display_link_ends_and_comes_back_with_its_surface` (`presentation-L2`) : les clauses du lien des
  fins de la surface : à la fermeture d'une fenêtre, à l'arrêt et au rechargement de `present`, le
  lien est invalidé avant le retrait de la vue fille, et un réglage de l'ancien contrôle est refusé
  `gpu.surface.link_ended` ; au rallumage, un lien neuf, posé avec la poignée du fil neuf, réveille
  ce fil ; jamais deux liens sur une fenêtre. Hors d'Apple, par les deux ports privés ; sur la
  machine de mesure, sur Metal.
- `link_settings_go_through_the_control` (`presentation-L2`) : pause, reprise, bascule de k et
  changement de plage passent par le contrôle, chaque appel sur le fil principal, **sans aucun prêt**
  (le compte des prêts ne bouge pas, `present.loan_delayed` reste nul) ; un réglage après la fin de
  la surface est refusé `gpu.surface.link_ended`, jeté et compté (`link_setting_refused`) ; une file
  des demandes pleine garde la dernière valeur voulue et la réessaie au tour suivant
  (`link_setting_retried`) ; une plage refusée laisse la valeur d'avant, dite.
- `present_passes_no_target_time_while_a_link_serves` (`presentation-L2`) : tant que la surface a
  un lien (qui tourne, en pause, ou qui ne sert que de signal), le fil de présentation passe
  `target` vide à `present` ; sans lien (`[clock]` forcé à `timer`, ou lien refusé à la création),
  l'heure visée revient ; et la réaction au refus `gpu.surface.target_time_with_link`, une fonction à
  part, essayée en lui donnant ce code, compte `target_time_refused` et présente l'image tenue par
  un second appel, sans heure, dans le même tour. L'essai du même objet côté frontière,
  `display_link_image_is_never_presented_at_a_time`, est celui de `metal-pont-L1` (`010-carte-graphique/001-gpu-sommaire-et-validation.md`).
- `present_thread_rereads_the_link_after_every_park` (`presentation-L2`) : l'essai joue les deux
  pas du délégué (dépôt, puis `unpark`) à chacun des trois moments de l'entrelacement du §3.6
  (avant la lecture, entre la lecture et le sommeil, pendant le sommeil) et pendant l'attente
  précise : le fil voit chaque mise à jour et n'atteint jamais sa borne avec une mise à jour en
  attente ; un garde-fou de l'essai, qui n'est pas la mesure, le fait échouer s'il reste garé. Il
  ne dépend que de la bibliothèque standard : il tourne tel quel sur les trois systèmes de la CI.
  Celui de la frontière, `display_link_wakes_the_present_thread`, est à `metal-pont-L1`.

**L'exemple `examples/p2-fenetre`**, en trois lots (§14), jusqu'à ce que demande le brief de P2
(« une fenêtre, un rendu bindless minimal, une caméra à late latching ») :
1. `exemple-L1`, **le premier résultat visible** : une fenêtre qui montre la mire de
   `p2-image-d-essai` par le chemin `copy` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; pilotable par commandes (`window.*`,
   `input.event.simulate`, `present.status`) et lançable sans fenêtre (§3.19) ; aucune caméra ;
2. `exemple-L2` : la mire en bande panoramique, décalée par le lacet d'une caméra que pilote la
   commande `look` (une ligne de la carte de l'exemple), lue au début de l'image : l'image est une
   fonction pure du lacet, sans shader (protocole de C-7, pas 2) ;
3. `exemple-L3` : un rendu bindless minimal (une passe qui lit le bloc de la caméra par son adresse
   dans l'anneau d'envoi), et la caméra relue juste avant la soumission ; il attend les premiers lots
   de `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` et de `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`. **L'exemple entier est un critère de la
   porte de P2** (l'ancien texte `009-la-reponse-du-mainteneur-au-controle-des-specs` (archive)) : la porte attend `exemple-L3` ; aucun arrêt à `exemple-L2`.

**Modules au choix** (DEC-101) : les trois essais « éteint ne coûte rien » ci-dessus ; le poids de
chaque module dans un jeu livré, avec et sans lui, se publie au rapport, mesuré par la taille du
binaire de `examples/p2-fenetre`.

**La ligne des événements et les fenêtres filles (§3.9.1).** Sans fenêtre réelle : chaque événement arrive à
la ligne, la table à jour ; une touche sans place n'atteint pas l'anneau ; un curseur verrouillé ne donne
pas de position ; cent déplacements du pointeur et les événements du clavier n'allouent rien ; un réveil
demandé pendant que la ligne est servie n'est pas perdu ; la ligne demande ses fenêtres à la vie servie ; une fille se ferme avant sa mère, même si
une surface la tient ; une fille sans mère est refusée. À la main, sur chaque système : les touches mortes,
une méthode de saisie, une palette qui reste au-dessus de sa mère et jamais au-dessus d'une autre application,
une palette rouverte à la place lue sur un second écran (`OnDisplay`), une fille et sa mère sur deux écrans d'échelles différentes.
