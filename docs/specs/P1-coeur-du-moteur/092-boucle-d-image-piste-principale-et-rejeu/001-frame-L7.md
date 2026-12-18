# 092 — `frame-L7`

- **Famille** : P1
- **État** : EN COURS
- **Ce que c'est** : piste principale, sortie d'essai, rejeu, C-2 des transitions ; seconde passe : script imag

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/040-lots-lignes-de-tableau-frame-l6b-frame-md.md`

- **Id** : `frame-L7`
- **Contenu** : piste principale, sortie d'essai, rejeu, C-2 des transitions ; seconde passe : script image par image, mode « repos puis reprise » ; **à trancher à son départ** (notés au troisième tour de `commandes-reveil`, 2026-11-28) : (1) les scripts endormis gardent une liste commune à toutes les pistes : quand deux pistes ont leur frontière en même temps, un script qui rejoue peut être vu un pas plus tard (une liste par piste, comme pour les fins de travaux, le fermerait) ; (2) un lot sans pas réveille les scripts dus au pas encore à ouvrir (il le faut : sans cela un `frame.resume` rejoué ne partirait jamais), si bien qu'un rejeu mis en pause à la main joue les lignes du pas k avant les commandes des systèmes du pas d'avant : le rejeu doit-il rester exact sous une pause posée à la main ? ; **`frame.md` amendement 14 point 129** : le rejeu des valeurs de pas relevées (quota de chaque famille, durée d'un pas variable) par le genre d'entrée datée `DatedItem::StepValues`, que le nœud 1 applique au lieu de calculer ; `frame.fingerprint.every_ticks` (une empreinte tous les n pas, rangée dans l'historique, pour voir une divergence au rejeu)
- **Fichiers possédés** : `examples/p1-simulation/src/output_stage.rs` (coquille de `core-L7b`) ; fichiers neufs : `scripts/frame-replay.jsonl`, `tests/replay.rs`, `tests/frame_transitions.rs` ; exception : `src/track/dated.rs` (le genre d'entrée neuf) et la ligne du nœud 1 qui l'applique
- **Dépend de** : `frame-L6b` ; `core-L7b`
- **Critère de fin** : `replay_is_exact_across_rates` ; `frame_transitions_allocate_nothing` ; `lockstep_output_is_a_function_of_image_number` (`debug_tools_change_nothing` va à `frame-L9`, qui écrit `frame.pairing.compare`)
- **Tests et bancs portés** : `tests/replay.rs`, `tests/frame_transitions.rs` ; `family_quota_is_recorded_and_replayed`, `variable_step_is_recorded_and_replayed`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
