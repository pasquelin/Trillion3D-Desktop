# 208 — `modules-garde`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : neuf (2026-11-30, core.md amendement 25 points 189 et 192 ; sur le chemin de la première f

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/025-lots-lignes-de-tableau-modules-garde.md`

- **Id** : `modules-garde`
- **Contenu** : **neuf (2026-11-30, `core.md` amendement 25 points 189 et 192 ; sur le chemin de la première fenêtre)** : ce qu'un module confie à l'hôte et retrouve d'une vie à l'autre (la sonnette du lien), et le registre des commandes partagé donné à la préparation (`shared_commands`) ; **point 195** : `PrepareContext::emitter` et `TopicEmitter` (un module en marche émet ses propres sujets), le code `module.topic_not_its_own` ; **points 196 à 198** : la valeur confiée est écrite aussitôt dans une case que l'hôte garde (elle survit à une panique ou à un échec de la préparation), tenue par un pointeur partagé ; les trois signatures `keep_for_host`, `kept_for_host`, `shared_commands` au bloc du point 155 ; ce qu'un émetteur fait à l'arrêt de son module
- **Fichiers possédés** : `crates/t3dd_module/src/prepare.rs`, `src/host/mod.rs` (la table et ses cases), `src/host/prepare_job.rs` (la case donnée au contexte, qui survit à la panique), `src/emitter.rs` (neuf), `src/lib.rs` (`mod emitter;` et la réexportation de `TopicEmitter`), `src/codes.rs` (`module.topic_not_its_own`), `tests/cases/keep.rs` et `tests/cases/emitter.rs` (neufs), et la ligne de chacun dans `tests/cases/mod.rs` ; rien ne recouvre `core-L6`, qui fusionne avant ; exceptions de fichier données le 2026-11-30 après la relecture complète, pour retirer deux doublons : `src/commands.rs` (l'émission d'un événement de module n'est plus écrite qu'une fois, dans `src/emitter.rs`) et `src/opener.rs` (un accès interne à la crate, `life_on_board` ; rien de public ne change)
- **Dépend de** : `core-L6`
- **Critère de fin** : les quatre essais du point 192 ; les quatre essais du point 195 (`a_running_module_emits_its_topic`, `an_emitter_of_a_dead_life_emits_nothing`, `a_topic_of_another_module_is_refused`, `emitting_unheard_allocates_and_records_nothing`, nommé ainsi par `core.md` amendement 25 point 284) ; `a_value_kept_in_the_same_preparation_is_read_back`
- **Tests et bancs portés** : tests de la crate ; **écrit le 2026-11-30** (branche `lot/P1-modules-garde`) ; relecture complète : premier tour propre, ses constats faibles fermés par l'auteur, deux doublons retirés par un relais ; **le 2026-12-01** : conformité finale, « oui après retouches » puis seconde lecture : oui pour le code (`0ae1b702` : une émission entendue n'alloue rien, la phrase du manuel sur `command.not_found`, l'essai `a_value_kept_after_the_end_of_the_host_drops_caught`, l'essai renommé) ; l'accord `core.md` amendement 25 point 284, en brouillon, voit sa lettre (d) réécrite sans retirer de promesse : la valeur confiée d'un module tombe avec son module, à la fin de l'hôte, dans l'ordre inverse du tri (points 241 (a) et 248 (a) tenus) ; **exception de fichier donnée le 2026-12-01** : `crates/t3dd_module/src/host/serve.rs`, la seule fonction `ModuleHost::drop_all`, une ligne ; l'essai d'ordre devient `the_values_kept_for_the_host_drop_with_their_module` ; ce code écrit par un relais (`ec984993`), la conformité « oui » à la troisième lecture, le point 284 validé par DEC-233 (`b0ff116e`) ; **fusionné le 2026-12-01 (`336a0f76`), `develop` poussé** : contrôle complet passé sur `1edf5d09` (17 étapes), conformité du dépôt à 0 erreur (1 929 fichiers)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
