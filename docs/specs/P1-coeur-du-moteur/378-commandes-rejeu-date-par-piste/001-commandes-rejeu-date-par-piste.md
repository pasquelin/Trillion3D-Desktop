# 378 — `commandes-rejeu-date-par-piste`

- **Famille** : P1
- **État** : FAIT (fusionné le 2026-12-21)
- **Ce que c'est** : Commandes : rejeu daté sur toutes les pistes

## Contenu

`commandes-rejeu-date-par-piste` (inscrit le 2026-12-19, choix du mainteneur) — tenir sur toutes les pistes la promesse de la spec des commandes (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`, vers la ligne 545 : chaque appel rejoué va dans la file datée de sa piste, à son pas) : l'export compte les pas de chaque piste depuis le premier pas de cette piste (`crates/t3dd_command/src/record.rs`, vers la ligne 983) ; le rejeu règle chaque ligne sur les pas de sa propre piste (date, réveil, pauses). `commandes-script-exact-au-pas` ne le tient que pour la piste principale.

## Rapport

Lot `lot/commandes-rejeu-date-par-piste`, parti de `develop` `733ed7e7d` (2026-12-21). Relecture complète, conformité et contrôle complet : à faire par l'agent qui conduit.

**Résultat.** Le rejeu au rythme `recorded` règle chaque ligne sur les pas de sa propre piste : date, réveil et pauses. La règle est écrite dans la spec des commandes (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`, « Le pas d'une ligne rejouée », « L'export compte les pas de sa piste », « Une pause du rejeu compte sur chaque piste », « Le rejeu après une pause »).

**Ce qui change dans le code** (`crates/t3dd_command/src/record.rs`, `crates/t3dd_command/src/scripts.rs`) :

| Point | Avant | Après |
|-------|-------|-------|
| Départ | un seul, celui de la piste principale | un par piste (`TrackPace`), lu au premier tour du rejeu ; 0 pour une piste pas encore ouverte |
| Date | ligne de la piste principale seulement | chaque ligne, sur la piste qui la règle |
| Piste qui règle | la principale pour toutes | la piste de la ligne ; la principale pour une commande `global`, un point de contrôle ; la piste de l'appel pour une ligne de fin |
| Réveil de `script.run` | sur la piste principale | sur la piste qui règle la ligne suivante (`ScriptRun::next_due` rend la piste et le pas) |
| Pause d'une piste | piste principale seulement | toute piste (`ScriptRun::step_now_on`) ; `script.run` relit aussi le pas de la piste de la ligne suivante (`step_now_of_next_line`) |
| Pause du rejeu (personne, fin de travail) | décale le départ de la principale | décale le départ de chaque piste de ses propres pas |

**L'export.** `session.export_script` exporte une seule piste. Il comptait déjà les pas de cette piste depuis sa première ligne. Le seul cas de pistes mêlées est une commande `global` appelée sur une autre piste : sa ligne garde la piste de l'appel, mais ses pas sont ceux de la piste principale. Le rejeu la règle donc sur la piste principale. Le code de l'export ne change pas ; son commentaire le dit.

**Choix faits** (mainteneur absent, écrits dans la spec des commandes) :

1. Une piste pas encore ouverte au départ part de 0 : une piste qui s'ouvre joue d'abord son pas 0.
2. Une ligne d'une piste fermée part tout de suite, sans date : la porte lui répond, comme avant.
3. Les lignes partent dans l'ordre du script, quelle que soit leur piste.
4. Le pas où arrive la réponse qui finit une pause se lit, pour une autre piste, quand le rejeu ramasse cette réponse.
5. Comportement de l'app de référence, vérifié dans son source à la relecture : chaque monde ouvert porte son propre lecteur de rejeu. Le temps de ce rejeu avance du temps écoulé de ce monde, à chacun de ses pas. Il s'arrête quand ce monde est en pause. Elle compte en secondes, pas en pas. La personne voit donc chaque piste rejouée à son propre rythme ; ce lot le fait sur les pas de chaque piste.

**Essais** (`crates/t3dd_command/src/tests/replay_steps.rs`), chacun vu en échec sans le code :

| Essai | Échec vu sans le code |
|-------|-----------------------|
| `a_line_of_another_track_is_dated_on_the_steps_of_its_track` | appliqué aux pas 5 et 6 au lieu de 10 et 12 |
| `an_export_of_another_track_replays_on_its_steps` | appliqué aux pas 6 et 8 au lieu de 6 et 9 (export de la piste 1, piste principale plus rapide) |
| `a_pause_on_a_person_counts_on_the_steps_of_the_track_of_the_line` | ligne après l'accord appliquée au pas 7 au lieu de 8 |
| `a_line_after_a_pause_of_another_track_is_given` | le rejeu attend sans fin |
| `a_global_line_naming_another_track_is_paced_by_the_main_track` | vu en échec en retirant seulement la règle des commandes `global` : la ligne ne part jamais |

**Relecture complète** : six défauts trouvés et corrigés, chacun avec un essai vu en échec sans la correction. Elle a aussi retiré un verrou du chemin de l'image (le réveil d'un rejeu au refus des appels d'une piste retirée) et fermé deux courses étroites avec une réouverture de piste. Le verrou retiré et la course du réveil n'ont pas d'essai ; la réouverture entre `submit_due` et le sommeil a le sien (`a_track_opened_again_before_the_sleep_is_seen_after_it`).

| Essai | Échec vu sans la correction |
|-------|-----------------------------|
| `a_replay_asleep_on_a_track_that_closes_ends` | le rejeu dort sans fin sur une piste fermée : rien ne le réveille |
| `a_track_opened_again_starts_its_lines_at_its_first_step` | une piste rouverte garde l'ancien départ : la ligne suivante attend les pas de l'ancienne table |
| `a_replay_asleep_on_a_track_opened_again_counts_from_its_first_step` | une piste rouverte, sa table encore ouverte : le rejeu dort jusqu'au pas de l'ancien départ |
| `a_track_opened_again_during_a_pause_counts_its_steps_in_it` | une piste rouverte pendant une pause : le pas de la réponse, lu sur la table neuve, est jeté ; la ligne suivante part 3 pas trop tôt |
| `a_line_after_an_approval_on_a_paused_track_is_given` | après un accord sur une piste en pause, la pause compte un pas de trop : la ligne suivante attend sans fin |
| `a_line_after_an_approval_on_the_paused_main_track_is_given` | la même chose sur la piste principale, mesurée au pas que l'hôte passe à `submit_due` : la ligne suivante attend sans fin (issue #72) |
| `a_track_opened_again_before_the_sleep_is_seen_after_it` | seule l'ouverture de la piste relue après le sommeil : la table neuve n'est pas vue, le rejeu dort jusqu'au pas de l'ancien départ |

L'essai `a_line_of_another_track_takes_the_next_step_of_its_track` est remplacé par `a_line_of_another_track_is_dated_on_the_steps_of_its_track` : il tenait l'ancien comportement. L'essai `a_replay_without_a_game_action_owes_no_mark` vérifie qu'un rejeu de la seule piste principale n'alloue aucune place de piste (`paces`). Aucun essai ne lit l'horloge réelle.

**Mémoire.** La liste des pistes est allouée une fois, au premier tour, et seulement si une ligne est réglée par une autre piste que la principale. Ensuite, aucun tour du rejeu n'alloue pour elle. `script.run` est un travail, pas un système de l'image.

**Algorithme.** Aucun algorithme neuf : un compteur de pas par piste, comme une horloge par monde. Aucune recherche sur internet n'a été faite : l'agent n'avait pas d'outil web.

**Contrôles** : `tools/check.sh fmt clippy conformity` ; `cargo test -p t3dd_command` et `cargo test -p t3dd_command --all-features`. Pas de contrôle complet ni de banc (consigne).

### À la fusion (2026-12-21)

Relecture complète et conformité faites. Contrôle complet des lots réunis du 2026-12-21 (nuit) : toutes les étapes passent ; quatre essais ou listes corrigés à la réunion, puis relancés.
