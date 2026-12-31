# 085 — `frame-L5b`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : une piste dort jusqu'à l'échéance de ses systèmes : le nœud de bilan lit World::next_deadl

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-L5b` (`002-boucle-d-image/005-scene-immobile-et-latence.md` A13.92 (c), (d), (g))
- **Contenu** : **une piste dort jusqu'à l'échéance de ses systèmes** : le nœud de bilan lit `World::next_deadline` ; les systèmes à échéance ne gardent plus la piste éveillée ; `frame.idle.verify` nomme les systèmes qui ont écrit (`World::writers_in`) ; le saut dans tous les modes, dit mode par mode ; aucun nombre en dur ; **`002-boucle-d-image/005-scene-immobile-et-latence.md` A13.94** (2026-11-28) : le saut des pas dormis en `lockstep`, `external` et en pas variable, et la règle « ne dort pas dans ces modes » retirée mode par mode ; **point 99 (b)** (2026-11-28) : le drapeau « reprise » posé par `SimTrack::resume` et porté au lot, qui fait tomber la fenêtre de `frame.idle.verify` à une reprise après une pause ; **point 99 (e)** : un changement de cadence ou d'échelle réveille d'abord la piste, si ni `frame-L5` ni `frame-L3b` ne l'a posé à leur fusion ; **point 102 (e)** (2026-11-28) : le repos devient un état par conducteur, un vidage refusé réveille ce que le journal réveille (la poignée à part retirée ; exception : le réveil du journal dans `t3dd_journal`), test `two_conductors_rest_and_wake_apart` ; **`002-boucle-d-image/002-architecture-conducteur-et-lots.md` A13.110 (b)** : une piste qui tient une action datée d'un pas à venir dort jusqu'à ce pas, au lieu de rester éveillée
- **Fichiers possédés** : `crates/t3dd_frame/src/idle/**`, `tests/l5b_*.rs` ; **exception** : `src/step/template.rs` (la table rang, nom remise au nœud de bilan) ; **point 94** : les lignes du tour d'image de `src/conductor/cycle.rs` ; `TrackClock::last_due` rendu public dans le fichier de l'horloge de la piste
- **Dépend de** : `frame-L5`, `frame-L3b` et `ecs-pas-de-piste` fusionnés
- **Critère de fin** : `skipped_ticks_change_nothing` (`verify` sur 10⁴ pas), `wake_at_wakes_on_tick`, `wake_after_duration_is_cadence_independent` (60, 120, 144 pas par seconde, puis un rejeu), `equal_wake_at_order_is_fixed` (deux ordres de pose), avec de vrais systèmes et une piste qui dort entre les deux ; aucune allocation au sommeil ni au réveil
- **Tests et bancs portés** : `tests/l5b_*.rs`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
