# 068 — `ecs-L8c`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : la démonstration de l'exemple (demo.move, types et systèmes prédits, écrivains structurels

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-L8c` (créé par le conducteur le 2026-12-09, demandes de `004-monde-entites-et-composants` 44.1 d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `004-monde-entites-et-composants` 52.11)
- **Contenu** : la démonstration de l'exemple (`demo.move`, types et systèmes prédits, écrivains structurels qui disent ce qu'ils touchent ; `004-monde-entites-et-composants` 44.9), écrite comme le module du jeu de l'exemple (`core.md` amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](../001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) point 4) ; `system.*` part avec `frame-systemes`, l'enregistrement des commandes et les déclarations publiées avec `facade-pour-le-monde`, le regel en marche avec `frame-regel`
- **Fichiers possédés** : `examples/p1-simulation/src/world_demo/mod.rs` ; par exception, `examples/p1-simulation/Cargo.toml` (la table du module), `examples/p1-simulation/src/engine_modules.rs` (régénéré) et `examples/p1-simulation/src/main.rs` (l'appel de `world_demo::enter`, retiré avec elle)
- **Dépend de** : `projet-module-du-jeu`, `ecs-L8b` (le premier temps seul, `004-monde-entites-et-composants` 76.1, validé)
- **Critère de fin** : —
- **Tests et bancs portés** : — ; **pas lancé** ; la liste de `p1-simulation` (`examples/p1-simulation/src/engine_modules.rs`) a déjà été régénérée une fois par `projet-module-du-jeu` (ses commentaires, et son retard sur `develop` : quatre modules de l'annuaire, les empreintes des graphes) ; ce lot la régénère de nouveau avec le module de l'exemple

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
