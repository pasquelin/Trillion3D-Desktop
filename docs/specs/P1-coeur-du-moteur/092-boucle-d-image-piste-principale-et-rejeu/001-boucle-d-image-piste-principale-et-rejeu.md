# 092 — `frame-L7`

- **Famille** : P1
- **État** : FUSIONNÉ le 2026-12-18
- **Ce que c'est** : piste principale, sortie d'essai, rejeu, C-2 des transitions ; seconde passe : script imag

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-L7`
- **Contenu** : piste principale, sortie d'essai, rejeu, C-2 des transitions ; seconde passe : script image par image, mode « repos puis reprise » ; **à trancher à son départ** (notés au troisième tour de `commandes-reveil`, 2026-11-28) : (1) les scripts endormis gardent une liste commune à toutes les pistes : quand deux pistes ont leur frontière en même temps, un script qui rejoue peut être vu un pas plus tard (une liste par piste, comme pour les fins de travaux, le fermerait) ; (2) un lot sans pas réveille les scripts dus au pas encore à ouvrir (il le faut : sans cela un `frame.resume` rejoué ne partirait jamais), si bien qu'un rejeu mis en pause à la main joue les lignes du pas k avant les commandes des systèmes du pas d'avant : le rejeu doit-il rester exact sous une pause posée à la main ? ; **`002-boucle-d-image/005-scene-immobile-et-latence.md` et `002-boucle-d-image/014-decoupage-en-lots.md` A14.129** : le rejeu des valeurs de pas relevées (quota de chaque famille, durée d'un pas variable) par le genre d'entrée datée `DatedItem::StepValues`, que le nœud 1 applique au lieu de calculer ; `frame.fingerprint.every_ticks` (une empreinte tous les n pas, rangée dans l'historique, pour voir une divergence au rejeu)
- **Fichiers possédés** : `examples/p1-simulation/src/output_stage.rs` (coquille de `core-L7b`) ; fichiers neufs : `scripts/frame-replay.jsonl`, `tests/replay.rs`, `tests/frame_transitions.rs` ; exception : `src/track/dated.rs` (le genre d'entrée neuf) et la ligne du nœud 1 qui l'applique
- **Dépend de** : `frame-L6b` ; `core-L7b`
- **Critère de fin** : `replay_is_exact_across_rates` ; `frame_transitions_allocate_nothing` ; `lockstep_output_is_a_function_of_image_number` (`debug_tools_change_nothing` va à `frame-L9`, qui écrit `frame.pairing.compare`)
- **Tests et bancs portés** : `tests/replay.rs`, `tests/frame_transitions.rs` ; `family_quota_is_recorded_and_replayed`, `variable_step_is_recorded_and_replayed`

## Précisions écrites au départ du lot (2026-12-17)

Ces précisions remplacent l'ancien amendement frame 70 (DEC-322). Aucune promesse n'est retirée (DEC-264) : ce que ce lot n'écrit pas passe à `frame-L7-suite` (spec 343).

1. **L'étage d'essai est servi par le module du jeu de l'exemple.** Un étage de sortie entre dans le conducteur avant `run` (par qui tient le conducteur) ou par un module, à son point de service (`OutputBoard::add_stage`). `EngineBuilder` ne peut ajouter aucun module à la liste générée. L'étage vivra donc dans la bibliothèque de l'exemple (`src/lib.rs`) ; le module du jeu (`demo`) le déposera une fois à son service et gardera son bail. Le module et la bibliothèque viennent d'`ecs-L8c`. Ce travail passe à `frame-L7-suite` (spec 343, point 2) : aujourd'hui, `main.rs` inclut encore `output_stage.rs`.
2. **Écartés.** Une méthode neuve de la façade pour ajouter des modules (deux chemins pour une chose) ; `main.rs` qui recopie la liste générée ; `src/output_stage.rs` inclus par `#[path]` dans les essais (compilé deux fois) ; un étage écrit dans les essais seulement (doublon, DEC-265).
3. **Les deux questions « à trancher à son départ », tranchées.** (1) Déjà fermée : les travaux endormis ont une liste par piste (`TrackInbound::sleepers_arrived`, `sleepers_due`), vidée à la seule frontière de cette piste. (2) Une pause relevée se rejoue à son pas, et le rejeu reste exact sous elle. Une pause posée à la main pendant un rejeu ne devrait changer que l'heure, pas le monde : aucun essai ne le vérifie encore (spec 343, point 7).
4. **État de l'art (DEC-313), vérifié le 2026-12-17.** Une divergence se voit par l'empreinte de l'état entier, comparée à intervalle fixe (G. Fiedler, « Deterministic Lockstep », https://gafferongames.com/post/deterministic_lockstep/ ; Factorio, « Friday Facts #302 », https://www.factorio.com/blog/post/fff-302 ; GGRS, `SessionBuilder::with_desync_detection_mode`, https://docs.rs/ggrs/latest/ggrs/struct.SessionBuilder.html). **Mieux** : à la première empreinte qui diffère, l'essai rejoue les deux courses avec une empreinte à chaque pas, et nomme le premier pas fautif. La recherche ne coûte rien tant que rien ne diverge.

## Rapport

**Fait.**

| Fichier | Contenu |
|---------|---------|
| `examples/p1-simulation/scripts/frame-replay.jsonl` | un script `t3dd.script.v1` daté : deux pauses, un pas à pas de 30 pas, deux reprises |
| `examples/p1-simulation/tests/replay.rs` | `replay_is_exact_across_rates` : 10 000 pas du module du jeu (`demo.spawn_per_step` 4, `demo.lifespan_steps` 3 600), en temps réel à 120 pas par seconde puis au plus vite, même graine ; l'empreinte `layout` du monde tous les 100 pas ; chaque appel appliqué au même pas dans les deux courses ; vu échouer sous une faute posée (« les mondes diffèrent dès le pas 1 »). Et `the_script_of_the_example_is_dated` |
| `examples/p1-simulation/tests/frame_transitions.rs` | `frame_transitions_allocate_nothing` : la part de C-2 que la boucle tient aujourd'hui (régime, pause, frontières seules, reprise, accroc du service de 50 ms puis rattrapage), mesurée fenêtre par fenêtre après un tour d'échauffement ; aucune allocation de la boucle, cinq passages sur cinq. L'essai admet seulement le coût de l'appel lui-même : lire ses arguments et écrire sa réponse. Le module du jeu n'y tourne pas encore (spec 343, point 5) |

**Le rejeu mené par l'hôte.** L'essai soumet chaque ligne du script au pas qu'il dit (`ScriptRun::submit_due`, dans un système exclusif des essais). C'est aujourd'hui le seul chemin exact : `script.run` ne l'est pas encore (spec 343, point 6).

**Vérification.** Relecture complète en deux tours (commits `c40d5c170` à `ed2521690`). Retouches de la conformité relues (un tour, propre). Conformité : quatre écarts majeurs et six mineurs, tous corrigés (specs 092 et 343, renvois et constantes des essais). `tools/check.sh` passé le 2026-12-18 après la fusion de `develop`.

**Reste dû**, sans promesse retirée : voir `frame-L7-suite` (spec 343).
