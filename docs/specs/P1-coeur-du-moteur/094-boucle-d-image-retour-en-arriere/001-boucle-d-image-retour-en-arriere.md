# 094 — `frame-L9`

- **Famille** : P1
- **État** : EN COURS (tout le code est écrit ; le reste est dit sous « Reste à faire »)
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
change ses bornes par `set_pair_max_ticks` et `resize_pair`.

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
9. **La reprise** compare les empreintes des composants et les issues des changements de joueurs. Le second temps
   y ajoute les ressources de simulation (ci-dessous, point 8).
10. **La fin d'une paire.** L'autorité joue encore, à leur pas, les actions des pas qu'elle n'avait pas joués.
    D'un lot du miroir encore sorti, elle reçoit les actions déjà copiées. Une paire mise en pause d'abord
    n'en perd aucune. Le retrait d'une des deux pistes finit la paire ; le miroir resté seul est une vue.
11. **La constante `PAIRED_TRACKS_BUILT`** est dans `t3dd_frame`, et sa ligne dans `engine.info`.
12. **La marque « paire en marche »** (A40.2 (c)) est sur les deux mondes tant qu'une des deux pistes n'est pas
    en pause. Le conducteur la pose avant chaque départ de lot, et non au nœud S2 : il connaît l'état des deux
    pistes, une faute et la fin d'une paire comprises. Un monde marqué n'est pas prêté.
13. **Les appels d'une piste qui attend l'autre** se jouent dans un lot sans pas (`LotChoice::NotYet`). Sans cela, un
    `frame.resume` envoyé au miroir ne recevait aucune réponse quand une faute avait mis l'autorité en pause.
    Tant que l'autre piste est en pause, ou tenue par un rejeu, ce lot sans pas vide aussi la boîte de réglages : pleine, elle retenait le lot de service de la piste principale, donc la réponse que le rejeu attend (essai `a_side_held_by_a_replay_leaves_the_mailbox_of_the_other_emptied`). L'autre piste joue : la boîte attend avec les pas, comme avant.

**Fichiers touchés hors de la ligne** : `t3dd_command` (`pair_queue.rs`, `play.rs`, `boundary.rs`,
`decl.rs`, `lib.rs`, essais) et `t3dd_frame/src/conductor/{hook,cycle}.rs`, par de petites lignes.

**Sources** (lues par leur résumé de recherche, le 2027-01-01) : l'avance bornée entre deux simulations
(Baughman et Levine, https://courses.cs.duke.edu/compsci512/spring14/15-744/S07/papers/p1-baughman.pdf) ; les
états suivis en retard (Cronin et autres, https://www.eecg.utoronto.ca/~ashvin/courses/ece1746/2003/reading/cronin-netgames02.pdf) ;
la comparaison d'empreintes d'un pas (https://gafferongames.com/post/deterministic_lockstep/) ; l'annulation
paresseuse, qui compare les sorties rejouées avant d'annuler (West,
https://eecs.ceas.uc.edu/~paw/classes/ece975/sp2011/papers/west-88.pdf), principe du registre des effets à venir.

## Précisions (second temps, 2027-01-01) : la naissance d'une paire

Ce texte répond à la question ouverte de la ligne. Le choix vient de la consigne du lot.

1. **Rien n'est copié, aucun module n'est installé deux fois.** Chaque monde fabrique ses ressources de
   simulation à sa naissance, avant le pas 0, dans l'ordre des modules. Ce que `install` place reste de session,
   dans le seul monde de la piste principale.
2. **Trois portées** (`ResourceDecl::scope`) :

   | Portée | Écriture | Qui la place | Comparée |
   |--------|----------|--------------|----------|
   | session | rien (défaut) | `install`, monde principal seul | non |
   | de chaque monde | `#[resource(per_world = f)]` | le monde, par `f`, ou le moteur | non |
   | simulation | `#[resource(simulation = f)]` | le monde, par `f` | oui |

   `f` est une fonction pure de la graine du monde et de ses réglages (`ResourceFacts`). Une ressource de
   simulation est lisible par la réflexion : la déclaration le vérifie à la compilation.
3. **Les systèmes du second monde.** Un système simule s'il est `predicted` ou exclusif, s'il change la structure,
   ou s'il écrit un composant non `cosmetic`, une ressource qui n'est pas de session, ou un événement qui n'est pas
   de présentation. Les autres ne sont pas dans le graphe du second monde.
4. **Une ressource de session dans un système qui simule refuse la paire** (`ecs.session_resource_in_simulation`).
   L'erreur nomme le système, la ressource et son module. Ce que lit un système exclusif n'est pas vérifiable : la
   page d'aide le dit.
5. **Qui naît.** La piste principale devient le miroir, et la piste née est l'autorité, de même graine et de mêmes
   réglages. La spec dit « le miroir devient la piste principale » : le rôle est le même, aucun monde ne change de
   place, et la session reste où les modules l'ont installée. À la fin de la paire, la piste née part et la piste
   principale redevient `authority`. Conséquence : quand les mondes ont divergé, c'est le monde de l'autorité qui est
   perdu, et non celui du miroir. L'essai à blanc le dit.
6. **Le chemin de naissance** est celui de `world.track.open` : demande, graphes compilés hors de la boucle
   (`ModuleHost::twin_recipe`), monde fait au nœud S2, paire formée quand ce lot revient. La paire attend que les
   modules du démarrage soient en service.
7. **Le rôle `local_pair`** dépose la même demande au démarrage. La piste principale naît en pause et joue dès que la
   paire est formée. Une paire refusée la laisse en pause, et le journal dit la cause.
8. **La reprise compare** les composants non `cosmetic`, les ressources de simulation et les issues des changements de
   joueurs. Ceci remplace le point 9 du premier temps.
9. **`frame.pairing.compare`** : chaque piste écrit au nœud 1 les empreintes de son monde, avant toute action du pas,
   dans un anneau à elle, sans verrou. `frame.pairing.status` compare le dernier pas que les deux ont ouvert. Il donne
   ce qui diffère ; avec `equal`, aussi ce qui est égal. L'anneau naît au premier pas qui le demande.
10. **Un module basculé pendant une paire en marche** peut séparer les mondes : ses deux graphes changent à deux pas
    différents. La reprise le dit. La page d'aide le déconseille.
11. **`frame.pairing.create` ne prend pas `authority`** : une seule piste peut porter la session, la piste principale.
    L'argument viendra avec une seconde piste de modules.

## Précisions (second temps, 2027-01-01) : les réglages d'une paire

1. **Une valeur par réglage.** Le nœud S2 impose au miroir les réglages `simulation` de l'autorité, et à l'autorité
   `frame.time_scale` du miroir. Il le fait dans la version qui les change, avant de la fermer. Il ne lit rien
   quand aucune version n'est ouverte et qu'aucune paire ne naît ni ne finit. `frame.clock_mode` vaut pour tout
   l'hôte : il n'a pas à être imposé. `command.play.max_players` est un réglage `simulation` : il suit la règle.
2. **Une écriture visée** sur la piste qui ne décide pas est refusée (`setting.imposed_by_authority`), dans les
   deux sens. Une écriture commune change les deux mondes.
3. **Un seul pas.** Le conducteur date les tampons d'une paire au retour du lot de service : au plus grand des
   premiers pas non planifiés des deux pistes. Une boîte déjà pleine se vide au lot suivant, d'un pas au moins :
   la date recule alors d'un pas. Une seule date, prise à un seul endroit, remplace une marge.
   Les deux tampons attendent encore : le conducteur les date de nouveau. Un seul attend, et son pas est déjà joué : la
   paire le compte dans `differing` et le journal le dit. La reprise compare alors les deux mondes.
4. **La cadence.** `frame.sim.rate_hz` change la durée d'un pas quand l'horloge se recharge, hors de tout pas. Dans une
   paire en marche, la nouvelle valeur attend la pause de la paire : les deux pistes sont alors au même pas.
5. **Les pas d'un lot.** La marche suit `frame.sim.max_ticks_per_job` de l'autorité à chaque cycle. L'avance et la file
   gardent leur réserve jusqu'à `resize_pair`.
6. **La file datée pleine (A13.79).** Une piste sans pas à jouer, dont la file datée est pleine et n'a rien de dû, ne
   lance plus de lot pour sa boîte de réglages : ce lot ne pourrait rien y prendre.
7. **La fin d'une paire** rend à chaque piste ses propres sources, à la version suivante.
8. **Quand une commande répond.** `frame.pairing.create` et `frame.pairing.status` répondent tout de suite.
   `frame.pairing.destroy` répond à la frontière du pas suivant.
9. **La graine.** La façade donne sa graine à chaque monde, avant le pas 0 : le rang de création du monde, puis la graine
   de la session. Le monde principal a le rang 0. L'autorité d'une paire reçoit la graine de son miroir.
10. **Les crochets d'une paire finie** partent quand leur piste est chez elle. Celui de l'autorité part après la dernière
    action copiée.

## Précisions (second temps, 2027-01-01) : le retour d'une piste

1. **Quand et où.** `frame.resim.enable`, `frame.resim.disable` et `frame.rollback.restore` répondent à la frontière du
   pas suivant. Elles agissent sur la piste de l'appel, comme `frame.pause`. Le conducteur applique l'acte quand le
   lot revient. L'ouverture de la fenêtre alloue à cette frontière : c'est un acte rare, hors du régime établi.
2. **La fenêtre.** Son nombre de pas vient de `window_ms`. Sans lui, il vient de `ecs.rollback.window_ticks`. Sans ces
   deux valeurs, il vient de `command.play.max_lead_ms` à la cadence de la piste. Il est borné à 4 096 pas. Une fenêtre de
   0 pas est refusée (`frame.no_rollback_window`).
3. **Le pas demandé** est celui dont la piste retrouve la fin. Un pas que la piste n'a pas joué est refusé. L'état
   d'avant le pas 0 n'est pas atteignable.
4. **Ce qui revient ensemble** : le monde, l'horloge, le journal des actions et l'état de chaque famille
   (`MemberLap`, `FamilySteps`).
5. **L'anneau des publications.** Il range ses places par le rang du pas dans tous les pas joués, et non par le numéro du
   pas. Ce rang ne recule jamais. Les places déjà publiées restent, avant celles des pas rejoués.
6. **Un seul ordre par frontière.** Un retour coupe le lot comme un ordre de contrôle. Il est refusé pendant un
   `frame.step` (`frame.control_in_progress`).
7. **Le rôle.** Le tableau d'état émet `frame.track.role_changed`, pour toute cause de changement.
8. **La part de mémoire.** Le conducteur compte les pistes qui prédisent. Chacune reçoit une part égale de
   `ecs.rollback.max_bytes` (A62.1).
9. **Limites, dites dans la page d'aide.** Le retour défait aussi les actions de jeu de sa propre frontière. Le journal ne
   garde pas un changement de joueurs : il note le pas comme incomplet. Une commande envoyée par un système et non
   encore jouée n'est pas dans la photo. Un réglage changé après le pas repris garde sa nouvelle valeur. Les
   échéances des systèmes non prédits ne reviennent pas. Une piste en pause publie de nouveau à son pas suivant.

## Précisions (second temps, 2027-01-01) : les pas rejoués

1. **Le troisième graphe** naît avec le graphe de pas, un par portée, dans tout monde qui prédit : un module y
   déclare un type ou un système `predicted`. Le placement et la hiérarchie, `predicted` dans tout monde, ne
   comptent pas. Un monde qui ne prédit rien n'a aucun nœud de plus, et `frame.resim.enable` y est refusée. Le graphe
   attend dans le monde. `frame.resim.enable` le lie, et répond à la frontière. Ceci remplace l'attente du point de
   service suivant : aucune compilation n'a lieu à ce moment. Après un graphe de pas neuf, le premier rejeu lie le sien.
2. **Un système absent** garde son nœud, qui ne fait rien. Chaque système a donc le même rang dans les deux graphes :
   l'état des familles et l'ordre des changements différés servent aux deux.
3. **Le retour se fait dans l'appel**, à la frontière, et non au premier nœud de la rafale. Un refus ne change donc rien.
4. **Les lots d'une rafale** partent avant tout autre lot de la piste, dans la bande `Urgent`. Le dernier pas part seul :
   lui seul publie. Si une vue est en retard, le pas suivant de la piste dit tout.
5. **Le budget.** Le coût d'un pas rejoué s'apprend en jouant. La première rafale part donc entière. Une rafale est
   « étalée » quand plus d'un lot précède son dernier pas.
6. **Les actions de la frontière de l'appel** restent au journal. Elles se jouent à leur pas, après les pas rejoués. Il
   en va de même d'une action appliquée à ce pas par une frontière d'avant : celle d'une pause, ou d'une autre rafale.
7. **Un pas rejoué qui échoue** met la piste en pause à ce pas. Le journal est coupé là, et l'appel rend la faute.
8. **`frame.rollback.replay`** garde aussi l'horloge de chaque pas de la branche. `frame.rollback.keep_abandoned` est
   lu à `frame.resim.enable`.
9. **Un graphe de pas qui viole la portée `all`** est refusé à sa liaison au monde (`frame.resim_unpredicted_writer`), et
   non par `TrackHook::validate_graph` : le monde connaît sa portée, le crochet ne la connaît pas.
10. **Le numéro d'une entité** détruite sert plus tard à une autre dans un monde qui garde ses pas. Deux mondes de même
    partie peuvent donc donner des numéros différents. L'identité stable, elle, reste la même.
11. **Limites, dites dans la page d'aide.** Les commandes et les événements envoyés au pas de retour ne sont pas relus.
    Une entité née d'une commande d'un système prend une identité stable neuve. Les lecteurs directs et les systèmes non
    prédits ne rejouent pas. Une commande de contrôle envoyée par un système ne fait rien dans un pas rejoué.

## Précisions (second temps, 2027-01-01) : les effets et la partie à rembobiner

1. **Qui émet, qui joue.** Un système prédit prend `EffectOutbox<E>` et donne à chaque effet sa clé. `E` est un
   événement de présentation. Un consommateur lit `EffectBook`, qui dit chaque effet une seule fois : le jouer, ou
   l'annuler. C'est un système non prédit, joué à chaque pas.
2. **Le livre et le registre.** `EffectBook` est la ressource de chaque monde. Il tient une liste par type d'effet
   et un `EffectLedger` borné. Les 16 bits bas de la clé notée disent la liste.
3. **Sur une piste qui prédit, un effet s'entend un pas après le sien.** Le livre ne le juge qu'une fois le pas fini,
   quand il sait s'il est neuf, déjà joué ou disparu. Sur toute autre piste, il s'entend à son pas.
4. **Un pas rejoué** rend son effet sous la même clé : rien n'est dit. Un effet neuf au pas rejoué se joue avec son
   retard (`late_by`), ou se tait au-delà de `frame.effects.late_max_ms`. Un effet disparu est annulé, avec le fondu
   de `frame.effects.cancel_fade_ms`.
5. **Les effets en trop d'un pas** sont abandonnés et comptés (`frame.effects.max_per_step`,
   `effects_dropped` de `frame.resim.status`).
6. **La branche abandonnée** du journal garde maintenant qu'un pas a perdu des actions (`broken`). L'écriture du
   commit `2f592b4` l'oubliait. Le journal connaît seulement la dernière perte. Après un retour avant elle, il tient
   donc pour perdus les pas d'avant le pas du retour : une rafale partie de plus loin est refusée, jamais fausse.
7. **`frame.rewind.from_start`** ouvre la fenêtre de la piste principale au premier nœud 1 de son pas 0, avant toute
   action. Il n'ouvre rien sur une autre piste, ni sur une piste déjà avancée. Une seule commande suffit ensuite.
8. **`debug_tools_change_nothing`** est dans `examples/p1-simulation/tests/pairing.rs`, et non dans
   `tests/l9_debug_tools.rs` : tous les outils de mise au point existent dans cet exemple, et pas dans la crate.
9. **Le banc `bench/resimulation`** est écrit, pas encore mesuré. Le lot `frame-L10` le lance et écrit ses chiffres.
10. **Les deux interrupteurs d'affichage** (`frame.cpu_interpolated`, `frame.late_presented`) sont `predicted`, comme le
   placement qu'ils accompagnent. Sans cela, un système prédit qui fait naître une entité affichée viole la portée
   `all`, et aucun jeu de ce genre ne se rembobine.

**Sources** (lues le 2027-01-01) : garder pour chaque pas les sons qu'il veut, puis comparer les deux histoires
(https://slowrush-com.pages.dev/news/sound-for-rollback-networking/) ; annuler un son que le retour a retiré et
entrer plus loin dans un son en retard (https://mysteriousj.github.io/rollback_friendly_audio.html).

**Reste à faire.**

- Mesurer `bench/resimulation`. Le banc est écrit, mais pas encore compilé ni lancé : aucun chiffre n'existe. La
  mesure est remise à plus tard (2027-01-02) ; elle n'arrête pas le lot. Sa commande :
  `cargo run --locked --manifest-path bench/resimulation/Cargo.toml --target-dir target/bench/resimulation --`.

## Rapport

**Premier temps (2027-01-01), relu en entier.** Le contrôle du passage 53102272963 (`ec4c33d`, avant la relecture) est
vert sous Linux et macOS. La relecture a corrigé cinq défauts :

- une piste qui attendait l'autre ne jouait plus aucun appel : après une faute de l'autorité, le miroir, piste
  principale, ne répondait plus à `frame.resume` ;
- les deux mondes d'une paire ne portaient pas la marque que A40.2 (c) demande à ce lot : un prêt pouvait
  déplacer des entités d'un seul des deux mondes ;
- le miroir d'une autorité retirée gardait le rôle de miroir d'une piste disparue ;
- une paire défaite pendant un lot du miroir perdait les actions déjà copiées ;
- la documentation ne disait ni les ressources non comparées, ni les réglages changés en marche.

**Essais du critère de fin faits** : `pair_player_changes_apply_same_step`, `pair_resumes_only_when_worlds_match`,
`pair_pause_step_resume_stays_matched`, `pair_lockstep_never_deadlocks`, `pair_follows_mirror_clock`,
`pairing_destroy_equal_loses_nothing` (par l'appel de l'hôte), `the_group_hook_passes_its_own_track`,
`paired_forward_allocates_nothing` (le fil du conducteur ; les crochets d'un worker se mesurent dans
`the_hooks_of_a_pair_allocate_nothing`, la file dans `pair_queue_input_full_and_slot`).

**Essais ajoutés à la relecture** : `the_mirror_waits_at_its_lead`, `a_pair_resumes_after_a_step_of_one_side_failed`,
`a_pair_ends_with_one_of_its_tracks`, `the_hooks_of_a_pair_allocate_nothing`,
`the_pair_mark_follows_resume_and_pause`, `a_pair_that_plays_lends_neither_world`,
`a_mirror_that_waits_empties_its_mailbox` (seconde relecture). `pair_lockstep_never_deadlocks` ne
rougit pas pour une avance sans borne : l'autorité y rattrape son miroir à chaque tour. Le premier de ces essais
retient un lot de l'autorité, et rougit.

**Second temps (2027-01-01), étapes 1 à 6.** Tout le code est écrit : la naissance d'une paire et ses réglages, le retour
en arrière, les pas rejoués, le registre des effets, la branche du journal, la partie à rembobiner dès son début et le
banc `bench/resimulation`. Les étapes 3 à 6 sont parties ensemble : elles tiennent par le même code. Les essais ont
trouvé six défauts, corrigés dans ce lot :

- une fenêtre fermée gardait la place de ses listes et de ses photos : elle la rend (passage 53191427009, rouge dans
  `resim_enable_changes_nothing`) ;
- les systèmes de l'exemple `p1-simulation` ne disaient pas leur structure : `frame.rewind.from_start` était refusé
  (même passage, rouge dans `rewind_from_start_needs_one_command`) ;
- ses interrupteurs d'affichage n'étaient pas `predicted` : même refus (passage 53196476383, même essai) ;
- le journal d'une piste disait perdus les pas joués avant sa première action : une rafale partie de l'un d'eux était
  refusée à tort (passage 53196476383, rouge dans `dated_cell_entry_replays_under_rewind`) ;
- `frame.rollback.replay` perdait l'action jouée à la frontière même où la piste était repartie en arrière : la branche
  la rend au pas qui s'ouvre (vu à la relecture des fautes ; `an_action_of_the_boundary_of_the_going_back_goes_with_it`) ;
- un retour plus long que les précédents agrandissait la liste des naissances et des morts défaites, au milieu de
  l'image : sa place suit maintenant celle du journal de la structure (passages 53210680868 et 53226644844, rouge dans
  `a_track_that_predicts_allocates_nothing`).

**Relecture (2027-01-02).** Elle a trouvé trois défauts, corrigés dans ce lot :

- la liste des entités déplacées par un retour prenait une place par valeur rendue et par pas défait : un retour plus
  long que les autres l'agrandissait au milieu de l'image. C'est maintenant un bit par entité, réservé avec la table des
  entités, compté dans la mémoire du retour et rendu à la fermeture
  (`a_longer_rollback_of_placements_allocates_nothing`) ;
- une action appliquée à la frontière d'une pause était perdue par la rafale demandée pendant cette pause
  (`an_action_of_the_boundary_of_a_pause_comes_after_each_burst`) ;
- le journal oubliait une perte ancienne quand la piste revenait avant une perte plus récente : une rafale pouvait alors
  rejouer des pas sans leurs actions (`play_log_swaps_its_one_branch`, `play_log_remembers_a_loss_before_its_branch`).

**Reste connu** : un retour qui défait plus de changements de parent que les retours d'avant peut agrandir la liste de
ce qu'il dit aux observateurs. Le cas demande des entités changées de parent à beaucoup de pas de la fenêtre.

**Sans essai** : `settings_came_late`, qui compte un réglage arrivé trop tard dans une paire ; sa route n'est pas publique.
**Réglages et éditeur** : l'éditeur laisse de côté les réglages de ce lot, car il ne prend pas encore les options
`rollback` et `paired-tracks`. Il les dit dans sa liste, avec leur raison. Le jour où il prend une option, son garde
devient rouge et demande de montrer ses réglages.
**Hors du contrôle d'un lot** : `bench/resimulation` se compile seulement au contrôle complet.

**Essais des étapes 1 et 2, verts** : `local_pair_role_starts_a_pair`, `solo_matches_paired`,
`settings_change_at_one_step_in_a_pair`, `a_pair_is_refused_for_a_resource_of_the_session`, `pairing_commands_reachable`,
`a_pair_has_one_value_of_each_setting`, `a_paused_track_full_of_later_values_starts_no_lot`,
`pair_queue_holds_a_catchup_lot`, `only_the_resources_of_the_simulation_are_compared`,
`a_graph_of_the_simulation_alone_refuses_the_session`.

**Essais des étapes 3 à 6, verts** (passage 53216672344, `afdbe40`, Linux, 5466 essais sur 5466 avec toutes les
options) : `a_branch_takes_the_places_reserved`, `a_burst_from_a_step_not_kept_is_refused`,
`a_burst_gives_the_same_world_on_any_count_of_workers`, `a_step_gone_back_to_for_good_sends_its_effects_anew`,
`a_step_leaves_the_window_with_its_keys`, `a_step_not_kept_is_refused`, `a_track_that_predicts_allocates_nothing`,
`an_action_of_the_boundary_of_a_burst_comes_after_it`, `an_action_of_the_boundary_of_the_going_back_goes_with_it`,
`an_effect_goes_out_once_however_often_its_step_is_played`, `an_effect_is_played_once_and_a_correction_is_told`,
`dated_cell_entry_replays_under_rewind`, `debug_tools_change_nothing`, `effect_ledger_allocates_nothing`,
`effects_over_step_bound_dropped`, `resim_check_reruns_on_recompile`, `resim_commands_carry_their_mark`,
`resim_enable_changes_nothing`, `resim_enable_refused_in_group`, `resim_enable_refused_without_predicted_types`,
`resim_has_no_outside_effects`, `resim_on_unmarked_track_is_identity`, `resim_reads_world_position_like_first_pass`,
`resim_rejects_predicted_writer_of_local_type`, `resim_rejects_unpredicted_structural_writer`,
`resim_spawn_by_predicted_system_not_duplicated`, `resim_spreads_over_lots`, `resim_without_change_is_identity`,
`rewind_all_scope_restores_births_and_deaths`, `rewind_before_load_refused`, `rewind_from_start_needs_one_command`,
`rewind_keeps_world_position_coherent`, `rewind_publishes_a_teleport`, `rollback_branch_expires_beyond_the_window`,
`rollback_replay_twice_swaps_branches`, `rollback_restore_and_replay_allocate_nothing`,
`rollback_restore_rewinds_clock_and_log`, `rollback_restore_then_replay_gives_the_same_world`,
`rollback_share_split_between_predicting_tracks`, `rollback_without_keep_says_no_way_back`,
`the_digest_of_a_key_reads_each_part`, `world_batch_same_cuts_solo_pair_burst`.

Le passage 53216672344 était vert par chance pour `a_track_that_predicts_allocates_nothing` : un worker du service
jouait les pas à la place du fil mesuré. L'essai n'a plus aucun worker, et sa faute le rend rouge.

**Fautes vues rouges** (travail Linux du passage 53096955568, branche jetable supprimée ; les dernières lignes disent leur passage) :

| Faute | Essai rouge |
|-------|-------------|
| la copie d'une action écrite un pas trop tard | `the_authority_plays_the_actions_of_its_mirror`, `pair_pause_step_resume_stays_matched`, `pairing_destroy_equal_loses_nothing` |
| le crochet nomme l'autre piste | `the_group_hook_passes_its_own_track`, `pair_player_changes_apply_same_step` |
| la reprise ne compare plus les mondes | `pair_resumes_only_when_worlds_match` |
| l'avance du miroir sans borne | `one_of_the_two_tracks_always_plays` |
| une allocation dans la marche | `paired_forward_allocates_nothing` |
| l'autorité suit sa propre horloge : vrai défaut du lot, trouvé par l'essai à double vitesse, puis corrigé (passage 53099416467) | `pair_follows_mirror_clock` |
| l'avance du miroir sans borne (passage 53105810962, comme les lignes suivantes) | `the_mirror_waits_at_its_lead`, `a_pair_resumes_after_a_step_of_one_side_failed` |
| les appels d'une piste qui attend non joués : vrai défaut, trouvé par l'essai, puis corrigé (passage 53108573547) | `a_pair_resumes_after_a_step_of_one_side_failed` |
| une allocation dans le crochet du miroir | `the_hooks_of_a_pair_allocate_nothing` |
| le rôle du miroir gardé au retrait de l'autorité | `a_pair_ends_with_one_of_its_tracks` |
| les mondes d'une paire sans marque | `the_pair_mark_follows_resume_and_pause`, `a_pair_that_plays_lends_neither_world` |
| la boîte d'un miroir qui attend une autorité en pause non vidée (passage 53117349755, seul échec de 2804 essais ; vert sans la faute, passage 53117321013) | `a_mirror_that_waits_empties_its_mailbox` |
| chaque piste date ses réglages à son propre pas (passage 53134519862, comme les six lignes suivantes) | `settings_change_at_one_step_in_a_pair` |
| la valeur imposée n'est plus comparée | `a_pair_has_one_value_of_each_setting` |
| une file datée pleine relance un lot | `a_paused_track_full_of_later_values_starts_no_lot` |
| la file d'une paire à moitié de sa règle | `pair_queue_holds_a_catchup_lot` |
| une ressource de session laissée à un système qui simule | `a_graph_of_the_simulation_alone_refuses_the_session`, `a_pair_is_refused_for_a_resource_of_the_session` |
| une ressource hors simulation comparée | `only_the_resources_of_the_simulation_are_compared` |
| `frame.pairing.create` rend un autre code | `pairing_commands_reachable` |
| l'autorité née d'une autre graine (passage 53134519883) | `local_pair_role_starts_a_pair`, `solo_matches_paired` |
| une cadence neuve prise par une paire en marche (passage 53149519656) | `a_new_rate_waits_for_the_pause_of_its_pair` |
| les actions d'un script non copiées à l'autorité (passage 53153597715) | `script_and_ui_same_player_in_pair` |
| la reprise ne compare plus les ressources (passage 53204365506, comme les sept lignes suivantes) | `a_pair_whose_resources_differ_does_not_resume` |
| la clé d'un effet change quand son pas est rejoué | `an_effect_is_played_once_and_a_correction_is_told` |
| l'entrée d'une cellule prise pour un chargement | `dated_cell_entry_replays_under_rewind`, `rollback_refused_when_cell_unavailable` |
| le retour non marqué comme un saut | `rewind_publishes_a_teleport` |
| le crochet d'une paire défaite laissé en place | `a_pair_ended_on_the_march_leaves_no_hook` |
| le monde du jeu seul né d'une autre graine | `solo_matches_paired` |
| l'horloge des pas quittés non gardée | `rollback_restore_then_replay_gives_the_same_world`, `rollback_replay_twice_swaps_branches` |
| la règle du graphe non vérifiée à sa recompilation | `resim_check_reruns_on_recompile`, `the_scope_all_refuses_a_graph_that_breaks_its_rule` |
| l'horloge d'une piste non remise au pas du retour (passage 53210928181, comme les lignes suivantes) | `rollback_restore_rewinds_clock_and_log`, `an_action_of_the_boundary_of_the_going_back_goes_with_it` |
| la branche gardée hors de la fenêtre | `rollback_branch_expires_beyond_the_window` |
| la branche copiée dans un tampon neuf | `a_branch_takes_the_places_reserved` |
| un pas à venir accepté | `a_step_not_kept_is_refused`, `a_burst_from_a_step_not_kept_is_refused` |
| la place des listes gardée à la fermeture | `resim_enable_changes_nothing` |
| la rafale jouée en un seul lot | `resim_spreads_over_lots` |
| les actions d'un pas rejoué appliquées deux fois | `resim_without_change_is_identity`, `rollback_restore_then_replay_gives_the_same_world` |
| un pas de moins rejoué sur un seul cœur | `a_burst_gives_the_same_world_on_any_count_of_workers` |
| un effet connu envoyé de nouveau au rejeu | `an_effect_goes_out_once_however_often_its_step_is_played` |
| un retour sans branche nomme une commande de retour | `rollback_without_keep_says_no_way_back` |
| deux marques de retour retirées | `resim_commands_carry_their_mark`, `activity_reset_carries_its_mark` |
| une naissance que le retour laisse en vie (passage 53215481316, comme les lignes suivantes) | `resim_spawn_by_predicted_system_not_duplicated`, `rewind_all_scope_restores_births_and_deaths` |
| chaque piste prend toute la part de mémoire | `rollback_share_split_between_predicting_tracks` |
| un monde sans type prédit accepté | `resim_enable_refused_without_predicted_types` |
| une piste d'une paire acceptée | `resim_enable_refused_in_group` |
| un chargement qui n'arrête plus le retour | `rewind_before_load_refused`, `rollback_never_crosses_a_service_batch` |
| le lot du monde coupé selon l'horloge | `world_batch_same_cuts_solo_pair_burst` |
| la règle du graphe non lue à l'ouverture | `resim_rejects_predicted_writer_of_local_type`, `resim_rejects_unpredicted_structural_writer` |
| les systèmes non marqués rejoués sans leur filtre, un système du monde absent | `resim_on_unmarked_track_is_identity` |
| les commandes envoyées perdues au rejeu | `resim_has_no_outside_effects` |
| les effets d'un pas hors de la fenêtre retenus | `a_step_leaves_the_window_with_its_keys` |
| une allocation par effet | `effect_ledger_allocates_nothing` |
| le rang d'un effet absent de sa clé | `the_digest_of_a_key_reads_each_part` |
| une ressource de tout module refaite | `each_world_makes_the_resources_of_its_simulation` |
| le dernier pas d'un seul côté comparé | `the_last_step_both_opened_is_compared` |
| l'action de la frontière quittée perdue avec sa branche | `an_action_of_the_boundary_of_the_going_back_goes_with_it` |
| un effet de trop admis dans un pas (passage 53220258228, comme les lignes suivantes) | `effects_over_step_bound_dropped` |
| les effets des pas quittés gardés comme envoyés | `a_step_gone_back_to_for_good_sends_its_effects_anew` |
| la branche du journal oublie qu'un pas a perdu des actions | `play_log_swaps_its_one_branch` |
| l'action de la frontière d'une rafale perdue | `an_action_of_the_boundary_of_a_burst_comes_after_it` |
| `frame.rewind.from_start` ignoré, l'essai étant vert sans la faute | `rewind_from_start_needs_one_command` |
| une allocation dans un pas rejoué (passage 53226644844, comme les deux lignes suivantes) | `a_track_that_predicts_allocates_nothing` |
| la propagation du placement absente des pas rejoués | `resim_reads_world_position_like_first_pass` |
| la place dans le monde absente de la photo d'un pas | `rewind_keeps_world_position_coherent` |
