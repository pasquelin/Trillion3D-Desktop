# 197 — `xtask-essais-charge`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : les verrous de fichier de l'outillage sont rendus explicitement à leur destruction, et non

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `xtask-essais-charge` (neuf, 2026-12-02, né du contrôle complet rouge de `metal-pont-boutons`)
- **Contenu** : les verrous de fichier de l'outillage sont rendus explicitement à leur destruction, et non plus par la seule fermeture du fichier, qu'un programme lancé au même instant par un autre fil partage encore : le verrou du dossier de build de `dev.build_time` (`BuildDirectoryLock`) et le verrou de la machine de `bench-runner` (`MachineLock`) ; les contournements d'essai devenus inutiles sont retirés (`NO_SHELL_BESIDE`, `beside_no_lock`, un verrou de machine par passage) ; aucune promesse de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.5 ne change
- **Fichiers possédés** : `xtask/src/build_time/layout.rs`, `xtask/src/build_time/series.rs` (essais seuls), `bench/shared/src/lib.rs`, `bench/shared/src/cpu.rs` (essais seuls) : par exception aux fichiers de `core-LT`, déjà fusionné
- **Dépend de** : aucun ; un seul lot d'outillage à la fois sur `xtask/src/build_time/**` (`outils-recompilation-dependants` ne part pas en même temps)
- **Critère de fin** : **fusionné le 2026-12-02 (`e5409901`)** : relecture complète d'un tour, propre ; conformité finale propre ; `tools/check.sh` complet vert sur `573fd703` ; les deux essais ajoutés vus rouges sans le rendu explicite ; dix passages de `cargo test -p xtask` verts sous charge, deux fois
- **Tests et bancs portés** : `build_time::layout::tests::a_lock_dropped_is_released_while_another_process_shares_its_file` ; `bench-runner` `tests::a_lock_dropped_is_released_while_another_process_shares_its_file`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
