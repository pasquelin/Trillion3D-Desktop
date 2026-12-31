# 034 — `ordonnanceur-L1`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : topologie, classes de threads ; seconde passe (§3.23) : domaines de cache et nœuds mémoire

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ordonnanceur-L1`
- **Contenu** : topologie, classes de threads ; **seconde passe (§3.23)** : domaines de cache et nœuds mémoire, chaîne de capacité, faits absents gardés (`absent_facts_are_recorded`), `RealtimeAudio` et son refus (`realtime_audio_class_refused_with_reason`), Android sans affinité, 30 topologies ; **mesures de `prep-ordonnanceur`** (commit mesuré `51bdf39`, versé en `6312072`, machine de mesure seulement) : la boucle témoin et son rapport à la meilleure durée vue, le facteur dérivé de `cpu.levels`, le second indice par la classe du thread principal, la résolution de l'horloge ; la longueur dérivée de `clock.resolution_ns`, l'arrêt de la boucle au seuil ; `throttle_probe_detects_injected_slowdown`, `throttled_from_start_seen_by_main_thread_class`, `probe_length_follows_clock_resolution`, `probe_loop_stops_at_threshold`
- **Fichiers possédés** : `crates/t3dd_topology/src/**`, `tests/**` ; contre-relecture (2026-11-19) : la coupure en deux groupes et le rapport des médianes (méthode saturée, boucle de la sonde), le fait `cpu.level_ratio` absent faute de séparation au-delà du bruit, la sonde bloquée sans lui (raison `level_ratio_unmeasured`, aucun repli chiffré), un rapport posé par le projet qui la débloque ; **DEC-223** : les boucles interrompues retirées avant la coupure, la coupure en autant de groupes que de niveaux lus, un participant par cœur physique
- **Dépend de** : `ordonnanceur-L0` ; `core-L1` (DEC-223 : les remesures de `prep-ordonnanceur` A et E ne bloquent plus le lot ; défauts TM-1 à TM-4, TM-9 de `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §13)
- **Critère de fin** : règle sur la table de §3.3 et au hasard ; « classe relue » ; `plan_workers_assigns_domains`, `domains_read_from_sample_sysfs`, `capacity_fallback_chain_on_sample_sysfs`, `absent_facts_are_recorded`, `realtime_audio_class_refused_with_reason` ; troisième passe : `audio_core_kept_free_of_frame_workers`
- **Tests et bancs portés** : tests de la crate, `level_ratio_measured_with_probe_loop`, `probe_blocked_when_level_ratio_unmeasured` ; DEC-223 : `level_ratio_drops_interrupted_loops`, `level_ratio_absent_without_participant_at_least_durations`, `level_ratio_cut_in_as_many_groups_as_levels`, `level_ratio_one_participant_per_core`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
