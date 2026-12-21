# 379 — `frame-rejeu-attend-son-action`

- **Famille** : P1
- **État** : FAIT (fusionné le 2026-12-21)
- **Ce que c'est** : Boucle d'image : le rejeu attend l'action du pas

## Contenu

`frame-rejeu-attend-son-action` (créé le 2026-12-19, choix du mainteneur) — pendant un rejeu, la piste principale ne joue pas un pas tant que la ligne datée de ce pas n'est pas arrivée : rejeu exact même au plus vite, même machine en retard ; reste vu par `commandes-script-exact-au-pas`. Spec : précision à écrire dans la spec de la boucle d'image (`002-boucle-d-image`) et dans celle des commandes (`007-commandes-et-pilotage`), avant le code

## Rapport

Lot `lot/frame-rejeu-attend-son-action`, parti de `lot/commandes-rejeu-date-par-piste` (`b6c79931b`, spec 378, relue, pas encore fusionnée), le 2026-12-21. La relecture complète est faite. La conformité et le contrôle complet restent à faire par l'agent qui conduit.

**Résultat.** Pendant un rejeu de `script.run` au rythme `recorded`, la piste principale n'ouvre plus le pas d'une ligne avant que la ligne soit donnée. La règle est écrite dans la spec des commandes (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`, « La piste principale attend la ligne de son pas »), et côté boucle dans la spec de la boucle d'image (`002-boucle-d-image/005-scene-immobile-et-latence.md`, §3.11, point 379). Aucune promesse n'est retirée.

**Ce qui change dans le code :**

| Point | Où | Ce qu'il fait |
|-------|----|---------------|
| La tenue | `crates/t3dd_command/src/scripts.rs`, `record.rs` | le travail tient la piste principale au pas de sa prochaine ligne datée (`ScriptRun::main_hold`), publié après les lignes dues ; plusieurs rejeux : le plus petit pas ; la fin du rejeu retire sa tenue |
| Le départ du premier tour | `record.rs`, `registry.rs` | tenue au pas 0, puis départ au plus grand du pas suivant et du premier pas non planifié (`Registry::planned_next`) |
| La coupe d'un lot | `crates/t3dd_frame/src/conductor/cycle.rs`, `step/state.rs` | à chaque lot, une écriture et une lecture atomiques (`Registry::plan_steps`) ; le lot s'arrête avant le pas tenu |
| L'attente et sa borne | `cycle.rs` | la piste tenue dort jusqu'à `script.hold_max_ms` (5 000 ms) ou un réveil ; passé ce temps, elle continue |
| Le retour d'un lot coupé court | `cycle.rs` | les pas non joués ne comptent plus comme planifiés (`Registry::planned_up_to`) |
| Le réglage | `crates/t3dd_command/src/settings.rs`, `crates/t3dd_engine/src/settings/command.rs` | `script.hold_max_ms`, 0 à 3 600 000 ms ; 0 : la piste n'attend jamais |
| Ce qui se voit | `scripts.rs`, `crates/t3dd_frame/src/commands/board.rs` | `lines_late` au rapport de `script.run` ; `holds.replay_waits` dans `frame.status` |
| La page d'aide | `docs/help/en/commands-and-automation/session-scripts.md` | la règle, le réglage et les deux comptes |

**Choix faits** (mainteneur absent, écrits dans les deux specs) :

1. Seule la piste principale est tenue, comme la spec 379 le dit. Les lignes d'une autre piste gardent la règle de la spec 378 ; le rapport compte celles qui arrivent en retard.
2. Rien n'est tenu au rythme `asap`, ni pendant l'attente d'une personne ou d'une fin de travail : le pas des lignes suivantes n'est connu qu'avec la réponse.
3. Le départ du premier tour de `script.run` est le premier pas qu'aucun lot n'a planifié : un lot déjà parti ne lit pas la tenue. Un hôte qui mène un rejeu sans tenir la piste (l'essai `replay` de `examples/p1-simulation`) garde le départ au pas suivant : sinon ses lignes bougeraient avec la taille des lots, donc avec la cadence. Vu en échec quand la règle valait pour tout hôte : `replay_is_exact_across_rates` (pas 1 001 contre 1 008) et `a_game_action_during_steps_played_at_once_lets_the_replay_go_on` (3 018 contre 3 011).
4. L'attente a une borne réglable, 5 000 ms par défaut, comme `frame.command.hold_stall_ms` : un travail qui ne tourne plus n'arrête pas la piste sans fin.
5. Comportement de l'app de référence, lu dans son source : son lecteur de rejeu met en pause les acteurs rejoués quand les données du temps courant manquent, et les relâche à leur arrivée. Elle compte en secondes, sans borne. Ici, la piste s'arrête au pas exact et l'attente a une borne.

**Essais**, chacun vu en échec sans le code :

| Essai | Échec vu sans le code |
|-------|-----------------------|
| `a_late_job_holds_the_main_track_at_the_step_of_its_line` | sans tenue : lignes appliquées aux pas 16 et 16 au lieu de 10 et 12 |
| `the_first_turn_starts_past_the_steps_a_lot_out_planned` | départ au pas suivant : pas 3 et 8 au lieu de 8 et 10 |
| `the_main_track_holds_at_the_nearest_line_of_its_replays` | chaque rejeu publie sa propre tenue : pas 12 au lieu de 10 |
| `a_replay_stopped_lets_the_main_track_go` | tenue gardée après l'arrêt : pas 12 au lieu d'aucune |
| `the_report_counts_the_lines_given_late` | rien compté : 0 au lieu de 2 |
| `a_replay_as_soon_as_possible_holds_nothing` | pas des lignes lu au rythme `asap` : pas 12 tenu |
| `a_track_plans_no_step_past_the_hold_of_a_replay` | sans coupe : 20 pas joués au lieu de 5 |
| `a_track_waits_no_longer_than_script_hold_max_ms` | sans borne : la piste reste tenue ; échéance lue au pas dû : le conducteur tourne à vide |
| `a_track_held_for_a_replay_allocates_nothing` | sans coupe : la piste n'est pas tenue |
| `a_lot_cut_short_plans_its_steps_left_no_more` | pas non joués gardés : 5 au lieu de 4 |

**Relecture complète.** Elle a trouvé et corrigé sept défauts :

| Défaut | Correction | Essai et échec vu sans la correction |
|--------|------------|--------------------------------------|
| 1. La fin d'une pause ne tenait pas la piste : un lot parti ouvrait le pas de la ligne suivante. | Le tour de la fin de pause tient la piste au pas 0, puis compte la pause jusqu'au premier pas non planifié.  `the_end_of_a_pause_starts_past_the_steps_a_lot_out_planned` : la pause compte jusqu'au pas que la piste joue ensuite, donc la ligne est tenue à un pas que le lot parti ouvre sans lire la tenue. |
| 2. Une piste tenue n'envoyait pas les appels de sa table. | Elle les envoie dans un lot sans pas, comme une piste en pause.  `a_call_reaches_a_track_held_for_a_replay` : une piste tenue ne planifie aucun lot, donc l'appel attend `script.hold_max_ms`. |
| 3. Un lot joué en entier gardait l'attente notée : une tenue plus tard au même pas n'attendait pas sa borne. | Le lot entier oublie l'attente notée.  `a_hold_at_the_same_step_later_waits_again` : l'attente de la tenue d'avant est gardée, donc sa borne, passée depuis longtemps, laisse partir les lots entiers. |
| 4. Une tenue survivait à la fermeture et à la réouverture d'une table. | La réouverture retire la tenue ; une table fermée la relâche.  `a_table_born_again_keeps_no_hold_of_the_table_before` : la tenue gardée à la réouverture retient la table neuve à un pas de la table d'avant. |
| 5. Après une pause, la ligne principale suivante tombait dans les pas d'un lot parti quand la ligne d'après la pause était d'une autre piste ; une attente tenue ne finissait pas à une coupe faite à un autre pas. | La pause compte jusqu'à la prochaine ligne principale, quelle que soit la piste de la ligne suivante ; une coupe à un autre pas finit l'attente.  `the_main_line_after_a_pause_falls_past_the_steps_a_lot_out_planned` : la pause compte sur la seule ligne suivante, d'une autre piste, donc le départ principal est gardé et sa ligne tombe sur un pas que le lot parti ouvre sans lire la tenue. La coupe à un autre pas n'a pas d'essai propre : un essai qui passait sans sa règle a été retiré (`5a63085c3`). |
| 6. Une pause finie dans la boucle du tour de `script.run` n'avait ni sa tenue au pas 0 ni son `submit_due` : la ligne suivante attendait un tour de plus. | La tenue au pas 0 précède chaque `submit_due` ; la boucle continue tant qu'une pause finie attend.  `an_end_inside_the_turn_gives_the_line_after_it_in_that_turn` : boucle du tour arrêtée aux mêmes pas, valeur 0 au lieu de 1 après le pas qui suit le tour. |
| 7. Après une pause, la recherche de la prochaine ligne principale relisait toutes les lignes. | Elle part de `hold_from`, où `main_hold` cherche : chaque ligne est relue une fois au plus.  Aucun essai ne le prouve : c'est un coût de recherche, sans effet sur un résultat. |

Les corrections 6 et 7 ont eu leur propre relecture complète : aucun défaut trouvé. Elle a seulement précisé la doc de `ScriptRun::starts_now`.

L'essai du défaut 6 passe par `script.run`. Un exécuteur de travaux d'essai finit `gi.check` dès qu'il le reçoit : la fin du travail arrive ainsi pendant le tour du rejeu.

Les essais des commandes sont dans `crates/t3dd_command/src/tests/replay_hold.rs`, ceux de la boucle dans `crates/t3dd_frame/tests/l6b_cases/replay_hold.rs`. Aucun essai neuf ne lit l'horloge réelle.

**Contrôles passés** : `tools/check.sh fmt clippy conformity hardcoded` ; `cargo test` de `t3dd_command`, `t3dd_frame` et `t3dd_engine` ; l'essai `declared_names` de `t3dd_editor` ; l'essai `replay` de `examples/p1-simulation` (8 sur 8). Le contrôle complet reste à faire.

**État de l'art.** Deux sources vérifiées le 2026-12-21 sont citées dans `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`, ligne 577.

### À la fusion (2026-12-21)

Relecture complète et conformité faites. Contrôle complet des lots réunis du 2026-12-21 (nuit) : toutes les étapes passent ; quatre essais ou listes corrigés à la réunion, puis relancés.
