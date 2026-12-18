# Conformité de LT2 : statuts, fil de surveillance, fichiers, report

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 6 de cette spec.

Ce que la conformité de `core-LT2` a trouvé.

1. **Un seul jeu de statuts (§15.5).** Une mesure seule sort comme la série : 2 pour un argument ou une option refusés (dont `--modified-crate` inconnu, une graine `wrapper` sans programme intermédiaire, un `--build-dir` invalide) ; 3 pour un refus. Un dossier de build tenu par une autre mesure est un verrou : 3, avec la raison nommée `build_directory_in_use`, ajoutée à la liste des raisons du §15.12.
2. **Le fil de surveillance du temps limite.** Il appartient à l'outillage, hors de toute image : `wait_within` lance un fil qui surveille le temps limite d'un essai et arrête l'arbre des processus fils à son échéance (amendement [`005-ce-que-le-code-de-lt2-ecrit-en-plus-tests-de-la-serie-format`](005-ce-que-le-code-de-lt2-ecrit-en-plus-tests-de-la-serie-format.md), point 8). C'est le seul fil de xtask hors de l'ordonnanceur.
3. **Fichiers créés par la passe LT2 (§14)** : en plus de `series.rs` et `bench_projects.rs`, `xtask/src/build_time/linker.rs`, `xtask/src/build_time/fresh.rs`, `bench/shared/src/load_limit.rs` et `bench/shared/src/variables.rs`.
4. **Report, écrit dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.** La partie « machine » de `bench-runner`, reprise telle quelle, reste pensée pour macOS : le verrou est dans `/tmp`, la date passe par le programme `date`, et la pression thermique n'est pas lue hors de macOS. La série ne part donc pas sous Windows, et elle note « pas au repos » sous Linux. Une passe LT suivante la rend portable (DEC-148), en Rust et en un seul endroit pour la date.
