# 094 — `frame-L9`

- **Famille** : P1
- **État** : EN COURS (pistes jumelles, file, registre des effets et branche du journal faits ; le reste est dit sous « Reste à faire »)
- **Ce que c'est** : frame-L6b ; de tout ecs-L10, ecs-L10a et ecs-L10b seulement (`002-boucle-d-image/001-frame-sommaire-et-validation.md` A62 point 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-L9`
- **Contenu** : **`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`008-commandes-les-commandes-de-jeu-une-estamp.md` §3.16](../007-commandes-et-pilotage/008-commandes-les-commandes-de-jeu-une-estamp.md)** (validé, 2026-12-16) : son crochet de groupe passe toujours sa propre piste comme `received_by`, essai `the_group_hook_passes_its_own_track`. **`002-boucle-d-image/001-frame-sommaire-et-validation.md` A62** (brouillon, 2026-12-16) : il appelle `World::set_rollback_share` au lot de service de chaque piste qui prédit (`rollback_share_split_between_predicting_tracks`) ; il prouve lui-même la rafale (`world_batch_same_cuts_solo_pair_burst`, `dated_cell_entry_replays_under_rewind`) ; l'appel de l'étalonnage de la photo, au même endroit que `calibrate_propagation`, est au lot `frame-etalonnage-photo` ; **DEC-136** : tout le code des options `paired-tracks` et `rollback` de la crate, branché sur les points d'accroche de L1 à L3 et L6 : un miroir par autorité, naissance du miroir, copie des actions (`PairQueue`, estampille entière), joueurs et réglages au même pas, reprise de la paire si les mondes sont égaux, marche liée, `frame.resim.enable`/`disable` et la règle de la portée `all` (vérifiée à chaque compilation), `frame.rewind.from_start`, la page `docs/manual/rewind.md`, le `PlayLog` de `commandes-L1` tenu pour chaque piste `predicting`, rafales et étalement, graphe de resimulation, rembobinage, clés d'effet et `EffectLedger` bornés ; `EffectOutbox` ; commandes et réglages des options ; un fichier de test neuf de l'exemple ; seconde passe : `frame.effects.cancel_fade_ms` ; **troisième passe** : `dated_cell_entry_replays_under_rewind` (origine `BatchOrigin::Cell` d'`ecs-L10`) ; **`008-commandes-les-commandes-de-jeu-une-estamp.md` §3.16, précisé** : la couche de paire dépose un changement de joueurs daté sous l'invocation de l'appel, et son application au pas daté finit l'appel resté `pending` (`done` avec l'identifiant du joueur) ; **second tour de relecture de `frame-L3`** (2026-11-27) : avant d'apporter des versions de réglages datées à leur propre pas, trancher la file datée pleine d'une piste en pause (ne pas relancer un lot sans pas quand la file est pleine et que rien n'est dû, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` A13.79) ; la mise en pause sur `Ended` et le crochet de fin décident par le même fait ; les nœuds de côté dans l'ensemble du nœud 10 quand une variante peut déclarer ce qu'ils écrivent (point 78) ; **`011-commandes-modele-d-execution.md` §5** (2026-11-28) : il implémente `player_change` (qui rend un `Result`) et `player_changed`, choisit la date d'un changement et sa marge, impose la même `command.play.max_players` à ses mondes et dit un écart d'issue entre eux ; **`002-boucle-d-image/003-graphe-d-un-pas.md` et `002-boucle-d-image/004-point-de-service-et-publication.md` et `002-boucle-d-image/003-graphe-d-un-pas.md` A17.149 et A17.153** : un groupe ne se forme, ne change et ne se défait que pour des pistes chez elles ; la formation d'un groupe qui a un contrôle compile la variante de service avec S0 pour sa première piste (et la retire quand il se défait) ; `frame.pairing.*` et la reprise d'une paire passent par la table des décisions du `002-boucle-d-image/006-multijoueur-par-defaut.md` A17.154 ; **2026-11-29** : la règle des modules hors de la piste principale est `002-boucle-d-image/004-point-de-service-et-publication.md` A20.185 et `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 74 ; la forme possédée du contrôle du crochet : `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 118 ; **`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `034-les-cinq-arrets-de-core-l7b-defaut-et-precision` (archive) point 2 (g)** (brouillon, à valider par DEC-233) : son essai à deux pistes compte aussi les attentes du conducteur pour une commande déposée pendant qu'un lot de la piste principale est dehors et qu'un lot de la seconde piste rentre : pas une attente de plus qu'avec une seule piste (le prêt de l'hôte suit l'hôte, pas les lots)
- **Fichiers possédés** : `src/pairing/**`, `src/resim/**`, `src/effects/**` (coquilles de L0), `tests/l9_*.rs` ; `examples/p1-simulation/tests/pairing.rs` (neuf), `docs/help/en/frame/rewind.md` (neuve, sa propre page à la place de `docs/manual/rewind.md`, avec sa ligne d'index dans `docs/help/en/README.md` et un renvoi à `docs/help/en/world/rewind.md`, la page du monde d'`ecs-L10a` ; `002-boucle-d-image/014-decoupage-en-lots.md` A62.6) ; par exception (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4` (archive) point 6 (a)), `crates/t3dd_frame/src/lib.rs` (la constante `PAIRED_TRACKS_BUILT`) et une ligne de `crates/t3dd_engine/src/engine_commands/mod.rs` (`engine.info`)
- **Dépend de** : `frame-L6b` ; de tout `ecs-L10`, `ecs-L10a` et `ecs-L10b` seulement (`002-boucle-d-image/014-decoupage-en-lots.md` A62.3, brouillon : `ecs-L10c` part en même temps que lui) ; `ecs-L8c` (la démonstration rembobinable, pour `rewind_from_start_needs_one_command`) ; `commandes-L1`, `L2` ; `reglages-L1`, `L4b` ; `core-L7b` ; `commandes-L13`
- **Critère de fin** : dans la crate : `pair_player_changes_apply_same_step`, `pair_resumes_only_when_worlds_match`, `pair_pause_step_resume_stays_matched`, `pair_lockstep_never_deadlocks`, `pair_follows_mirror_clock`, `rewind_all_scope_restores_births_and_deaths`, `resim_reads_world_position_like_first_pass`, `rewind_keeps_world_position_coherent`, `rewind_publishes_a_teleport`, `rewind_before_load_refused`, `world_batch_same_cuts_solo_pair_burst`, `resim_rejects_unpredicted_structural_writer`, `resim_rejects_predicted_writer_of_local_type`, `resim_spawn_by_predicted_system_not_duplicated`, `resim_check_reruns_on_recompile`, `resim_enable_refused_without_predicted_types`, `pair_queue_holds_a_catchup_lot`, `resim_enable_changes_nothing`, `resim_enable_refused_in_group`, `resim_on_unmarked_track_is_identity`, `resim_without_change_is_identity`, `resim_has_no_outside_effects`, `resim_spreads_over_lots`, `rollback_restore_rewinds_clock_and_log`, trois tests d'allocation, `effects_over_step_bound_dropped`, `pairing_commands_reachable`, `debug_tools_change_nothing` (seconde passe, venu de `frame-L7`, `tests/l9_debug_tools.rs`) ; dans l'exemple : `solo_matches_paired`, `local_pair_role_starts_a_pair`, `script_and_ui_same_player_in_pair`, `rewind_from_start_needs_one_command` ; tests avec et sans chaque option
- **Tests et bancs portés** : `tests/l9_*.rs`, `examples/p1-simulation/tests/pairing.rs` ; **question ouverte, à faire trancher par un architecte avant ce lot** (`002-boucle-d-image`) : un module n'est installé que dans le monde de la piste principale ; dire comment une piste appariée reçoit ses ressources ; **`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4` (archive) point 6 (a)** : la constante `PAIRED_TRACKS_BUILT` (dans `crates/t3dd_frame/src/lib.rs`) et sa ligne dans `engine.info`, par exception d'une ligne dans `crates/t3dd_engine/src/engine_commands/mod.rs`

## Précision (2027-01-01, vue à la relecture de `frame-L11`)

**Les curseurs des familles** : à un retour en arrière, ce lot remet l'état de chaque membre rejoué (`MemberLap`, dans `FamilySteps` : curseur, versions des deux tours, fenêtre notée) à celui du pas repris, et compte la fenêtre déjà servie d'un membre non rejoué, que `FamilySteps` oublie quand le pas recule.

## Précisions (premier temps, 2027-01-01)

**Ce que le premier temps livre.** Un hôte forme une paire de pistes par `FrameConductor::pair_tracks`. Il la
défait par `unpair_tracks`, lit son état par `pair_status` et compare ses mondes par `pair_differs`. Il
change ses bornes par `set_pair_max_ticks` et `resize_pair`. Aucune commande ne l'appelle encore.

1. **Le graphe.** Les deux pistes jouent le graphe ordinaire du pas. Rien ne se compile de nouveau quand la
   paire se forme. `BoundaryHook::open_inputs` (neuf, vide par défaut) ouvre les entrées d'un pas au nœud 1,
   après les changements de joueurs datés et avant les actions. L'autorité y joue les copies.
2. **La file.** Une entrée porte son pas. L'autorité la joue à ce pas, avec les contrôles du nœud 1
   (`PairConsumer::play_step`, à la place de `take_next`). Le départ d'une source suit la même file. Sans
   lui, les fenêtres de doublons des deux tables de joueurs divergent.
3. **La marche.** Elle compte en pas. `L` est l'avance au plus du miroir, fixée à 2 J quand la file est
   réservée. Le miroir joue au plus min(J, L − (M − A)) pas. J change en marche ; L change en pause.
4. **L'horloge de l'autorité.** Son crochet la mène (`TrackHook::drives_clock`) : elle joue dès que le
   miroir a fini un pas. La vitesse et le mode du miroir sont donc ceux de la paire.
5. **Le sommeil.** Une piste d'une paire ne s'endort pas (`TrackHook::may_sleep`). Une piste endormie saute
   des pas sans lot, et l'autre les attendrait.
6. **Un changement de joueurs.** Le miroir le date à son premier pas non commencé. L'autorité le date à son
   premier pas non commencé plus L. Aucune des deux pistes n'a commencé ce pas.
7. **Une action envoyée à l'autorité** est refusée (`frame.pairing_input_to_authority`) : jouée là seule, elle
   séparerait les mondes.
8. **Deux pistes de réglages différents** (cadence, bornes des actions, pas variable) sont refusées
   (`frame.pairing_settings_differ`).
9. **La reprise** compare les empreintes des composants et les issues des changements de joueurs. Elle ne
   compare pas les ressources : `World::fingerprint_components` ne les lit pas.
10. **La fin d'une paire.** L'autorité joue encore, à leur pas, les actions des pas qu'elle n'avait pas joués.
11. **Le registre des effets** (`EffectLedger`) a une table par pas de la fenêtre. `open_step` et
    `close_step` encadrent un pas ; `close_step` rend les clés annulées. `effect_key` donne l'empreinte de la
    clé du monde (A11.48). `EffectOutbox` n'est pas écrit : `EventOutbox::send_from` du monde tient ce rôle.
12. **La branche abandonnée** (A24.1) vit dans `PlayLog` : `keeping_branch`, `abandon_after`, `swap_branch`,
    `forget_branch`. Ses places sont réservées avec le journal.

13. **La constante `PAIRED_TRACKS_BUILT`** est dans `t3dd_frame`, et sa ligne dans `engine.info`.

**Fichiers touchés hors de la ligne** : `t3dd_command` (`pair_queue.rs`, `play_log.rs`, `play.rs`, `boundary.rs`,
`decl.rs`, `lib.rs`, essais) et `t3dd_frame/src/conductor/{hook,cycle}.rs`, par de petites lignes.

**Sources** (lues par leur résumé de recherche, le 2027-01-01) : l'avance bornée entre deux simulations
(Baughman et Levine, https://courses.cs.duke.edu/compsci512/spring14/15-744/S07/papers/p1-baughman.pdf) ; les
états suivis en retard (Cronin et autres, https://www.eecg.utoronto.ca/~ashvin/courses/ece1746/2003/reading/cronin-netgames02.pdf) ;
la comparaison d'empreintes d'un pas (https://gafferongames.com/post/deterministic_lockstep/) ; l'annulation
paresseuse, qui compare les sorties rejouées avant d'annuler (West,
https://eecs.ceas.uc.edu/~paw/classes/ece975/sp2011/papers/west-88.pdf). Le registre des effets suit ce dernier principe.

**Reste à faire.**

- **Bloqué par la question ouverte de la ligne** : un module ne s'installe que dans le monde de la piste
  principale. Tant qu'un architecte n'a pas dit comment un miroir reçoit ses ressources,
  `frame.pairing.create`, le rôle `local_pair` et l'exemple ne peuvent pas naître.
- Essais de la paire qui manquent : `pair_queue_holds_a_catchup_lot` et `world_batch_same_cuts_solo_pair_burst`.
- Commandes, sujets et réglages : `frame.pairing.*`, `frame.resim.*`, `frame.rollback.*`, `frame.effects.*`,
  `frame.rewind.from_start` ; rôle `local_pair` ; naissance du miroir au nœud S2.
- Tenue du journal par une piste `predicting`, nœuds de photo dans son graphe, part de mémoire (A62.1).
- Retour d'une piste : monde, horloge, journal, curseurs des familles. L'anneau des publications garde ses
  places dans l'ordre des pas (`FrameRing::place_of`) : il faut d'abord dire ce qu'il fait d'un pas qui recule.
- Graphe de resimulation, rafales, étalement, effets branchés dans le pas.
- Essais de l'exemple et page d'aide `docs/help/en/frame/rewind.md`.
- La marque `no_way_back` n'existe pas encore dans `t3dd_command`, alors que la ligne la demande.
  `activity_reset_carries_its_mark` et `resim_commands_carry_their_mark` l'attendent.

## Rapport

**Premier temps (2027-01-01), pas encore relu.** Le contrôle Linux du passage 53096939642 (`af466c9`) est vert :
3 721 essais sans option, 3 871 avec toutes les options.

**Essais du critère de fin faits** : `pair_player_changes_apply_same_step`, `pair_resumes_only_when_worlds_match`,
`pair_pause_step_resume_stays_matched`, `pair_lockstep_never_deadlocks`, `pair_follows_mirror_clock`,
`pairing_destroy_equal_loses_nothing` (par l'appel de l'hôte), `the_group_hook_passes_its_own_track`,
`paired_forward_allocates_nothing` (le fil du conducteur ; la file se mesure dans
`pair_queue_input_full_and_slot`), `effects_over_step_bound_dropped`.

**Fautes vues rouges** (travail Linux du passage 53096955568, branche jetable supprimée ; les deux dernières lignes disent leur passage) :

| Faute | Essai rouge |
|-------|-------------|
| la copie d'une action écrite un pas trop tard | `the_authority_plays_the_actions_of_its_mirror`, `pair_pause_step_resume_stays_matched`, `pairing_destroy_equal_loses_nothing` |
| le crochet nomme l'autre piste | `the_group_hook_passes_its_own_track`, `pair_player_changes_apply_same_step` |
| la reprise ne compare plus les mondes | `pair_resumes_only_when_worlds_match` |
| l'avance du miroir sans borne | `one_of_the_two_tracks_always_plays` |
| une allocation dans la marche | `paired_forward_allocates_nothing` |
| la branche du journal garde ses pas à l'envers | `play_log_swaps_its_one_branch` |
| l'autorité suit sa propre horloge : vrai défaut du lot, trouvé par l'essai à double vitesse, puis corrigé (passage 53099416467) | `pair_follows_mirror_clock` |
| un effet de plus que la borne d'un pas (passage 53099411197) | `effects_over_step_bound_dropped` |
