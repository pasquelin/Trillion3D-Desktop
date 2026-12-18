# 343 — `frame-L7-suite`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : ce que `frame-L7` (spec 092) laisse, sans promesse retirée (DEC-264)

## Ce que le lot écrit

Ce contenu vient de l'ancien amendement frame 70 (DEC-322), constaté par essai le 2026-12-17.

1. **`frame.output.rate_hz`.** Déclare ce réglage (portée `output`, `Option<Rate>`, vide par défaut, design de la boucle d'image §9). Donne-lui une lecture publique pour tout étage : un étage lit sa cadence dans les copies de sa portée. Aujourd'hui, aucun code ne le déclare.
2. **L'étage d'essai de l'exemple.** Écris `output_stage` dans la bibliothèque de l'exemple, servi par le module du jeu (`demo`) : `request_service` à la préparation, `serve` qui dépose l'étage une fois et garde son bail. Son graphe : nœud racine exclusif (`ImageInput::apply_settings`, `OutputCadence::take_slot`, `choose` quand la cadence change, `instant`, `CpuInterpolation::apply` et `sample`), puis l'empreinte des transformations affichées, dans un anneau réservé à l'ajout. Il attend le point 1.
3. **Lockstep, B6 et la seconde passe.** `lockstep_output_is_a_function_of_image_number`, le mode « repos puis reprise » et le script image par image. Ils attendent l'étage.
4. **Le rejeu des valeurs de pas.** `frame.fingerprint.every_ticks` (une empreinte au contrat du pas, rangée dans l'historique) ; `DatedItem::StepValues` (quota de chaque famille, durée d'un pas variable), que le nœud 1 applique au lieu de calculer. Fichiers : `crates/t3dd_frame/src/track/dated.rs` et la ligne du nœud 1. Essais : `family_quota_is_recorded_and_replayed`, `variable_step_is_recorded_and_replayed`.
5. **Deux allocations de C-2.** La sonde de l'ordonnanceur a vu `frame.step.boundary` allouer 640 octets à la fin des pas d'un `frame.step`. Elle a vu `frame.service.settings_publication` allouer environ 2 000 octets à chaque changement d'un réglage. Remesure-les au départ (`frame-publication-sans-allocation` a pu en fermer une). Corrige ce qui reste (DEC-080). Mets alors ces transitions et le changement de cadence de sortie (60 → 240 → 60 Hz) dans `frame_transitions_allocate_nothing`. Fais-y aussi tourner le module du jeu : ses naissances et ses morts faisaient allouer `frame.step.close` et `frame.step.publish`, ce que `frame-publication-sans-allocation` (spec 341) a dû fermer.
6. **Constats hors de la boucle d'image, à vérifier au départ.** (a) `script.run` n'est pas exact au pas : une ligne relevée au pas 10 a été appliquée au pas 22 en temps réel et au pas 48 au plus vite. Proposé (`commandes`) : dater chaque ligne au pas relevé (`CallRequest::at`) et la donner en avance. (b) `ScriptRun` prend la première réponse `pending` sans travail d'un appel tenu pour son résultat. Proposé : attendre la réponse finale. (c) Les commandes du monde (`world.get_fingerprint`) n'étaient pas inscrites dans l'hôte du jeu. Chacun de ces constats encore vrai devient une case de `A-FAIRE-DANS-L-ORDRE.md` avant tout code.
7. **Le script de l'exemple joue des actions de jeu.** `frame-joueur-zero` (spec 342) a posé le joueur 0 sur la piste principale. Ajoute des lignes `demo.move` à `scripts/frame-replay.jsonl`, pour que `replay_is_exact_across_rates` rejoue aussi des actions de jeu. Ajoute un essai qui pose une pause à la main pendant un rejeu et vérifie que le monde reste le même.


## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
