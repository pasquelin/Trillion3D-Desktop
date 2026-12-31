# 038 — `ordonnanceur-L5`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : task., diagnostics, allocation-probe ; seconde passe : champs nouveaux de task. et réglage

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ordonnanceur-L5`
- **Contenu** : `task.*`, diagnostics, `allocation-probe` ; seconde passe : champs nouveaux de `task.*` et réglages de §9 ; tests `absent_facts_are_reported` et `realtime_audio_refusal_is_visible`, qui demandent les threads attachés de L2 et les commandes de L5 ; **troisième passe** : `task.editor.class_while_playing`, `editor_lowers_its_class_while_child_plays` (besoin de l'éditeur) ; **mesures de `prep-ordonnanceur`** (commit mesuré `51bdf39`, versé en `6312072`, machine de mesure seulement) : rapport de la sonde et âge de la dernière sonde dans `task.topology.get`, sujets `task.throttled` et `task.unthrottled`, réglages `task.throttle.*` (combinaison invalide refusée) et `task.service_class` (`economy` par défaut ; la classe par image reste une candidate, pas écrite ici) ; **DEC-223** : les réglages `task.throttle.level_interrupt_factor` (2), `task.throttle.level_least_durations` (64) et `task.throttle.confined_probes`, déclarés au §9 de `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, et les raisons `no_participant_at_least_durations`, `level_ratio_hardware_threads_not_told` et `confined_to_slow_cores_not_told_apart` dans `task.topology.get` ; `topology_get_reports_probe_age`, `release_not_below_slowdown_refused`, `no_main_thread_service_point_reported`
- **Fichiers possédés** : `src/commands.rs`, `src/diagnostics.rs`, `src/probe.rs`, `tests/l5_*.rs`
- **Dépend de** : `ordonnanceur-L3`, `L4` ; `commandes-L1`, `L2` ; `reglages-L1`, `L2`
- **Critère de fin** : parité ; la sonde nomme une allocation ; troisième passe : `task.system.resume`, `task.panic.on_system`, `suspended_system_listed_and_resumed`
- **Tests et bancs portés** : `tests/l5_*.rs`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
