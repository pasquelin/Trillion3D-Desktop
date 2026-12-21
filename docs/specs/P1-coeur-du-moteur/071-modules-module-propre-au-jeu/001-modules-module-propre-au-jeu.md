# 071 — `projet-module-du-jeu`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : point 4 de core.md amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](../001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) : une crate de jeu déclare son propre module dans son man

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `projet-module-du-jeu` (créé par le conducteur le 2026-12-09, demandes de l'amendement 44 d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `core.md` amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](../001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) point 6)
- **Contenu** : point 4 de `core.md` amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](../001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) : une crate de jeu déclare son propre module dans son manifeste, avec la même table qu'un module du moteur (`[package.metadata.t3dd.module]`) ; page du manuel `docs/help/en/engine-core/modules.md` ; il ouvre `ecs-L8c`, qui pose le module de l'exemple et régénère sa liste ; aucun fichier partagé entre ces deux lots
- **Fichiers possédés** : `crates/t3dd_project/src/game_manifest.rs`, `crates/t3dd_project/src/generate.rs`, `crates/t3dd_project/src/build_mark.rs`, `crates/t3dd_project/src/check.rs`, `crates/t3dd_project/src/codes.rs`, `crates/t3dd_project/tests/project/main.rs`, `crates/t3dd_project/tests/project/game_module.rs` (neuf)
- **Dépend de** : `doublons-9`, `doublons-9-en-jeu`, `doublons-9-fiabilite`, `doublons-10a` (`crates/t3dd_project/src/catalog.rs` et `tests/project/support.rs`, même crate)
- **Critère de fin** : —
- **Tests et bancs portés** : `a_game_module_is_listed_after_what_it_requires` ; `the_build_mark_counts_the_game_module` ; `a_game_module_named_as_an_engine_module_is_refused` ; **pas lancé**

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
