# 166 — `tasks-destructeurs-panique`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : un destructeur de l'application qui panique ne laisse rien tenu : (3) la libération des co

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `tasks-destructeurs-panique` (neuf, 2026-12-01 ; `ordonnanceur.md` amendement [`034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot`](../005-ordonnanceur-de-taches/amendements/034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot.md) point 22 (3), le site (4) confondu avec le (3) par l'accord du 2026-12-01 ; **le site (5) passé à `tasks-fin-sans-blocage` par le point 32, en brouillon, 2026-12-02** ; un amendement de ce design, validé, avant le code)
- **Contenu** : **un destructeur de l'application qui panique ne laisse rien tenu** : (3) la libération des corps de graphe retirés (`graph::run_retirement`, la tâche de retrait, où tombe la dernière référence de tout corps remplacé, vidé ou rendu ; `graphs.at_rest` n'en joue aucun, point 5, accord du 2026-12-01) : ce que deviennent la liste des retirés, son drapeau et la place réservée quand un destructeur panique ; le site rendu par un garde, le worker repris (la marque de l'application sur la seule branche du déroulement, point 21 (a)) ; rien de plus sans panique
- **Fichiers possédés** : `ordonnanceur.md` amendement [`048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent`](../005-ordonnanceur-de-taches/amendements/048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent.md) points 17 et 18 (validé le 2026-12-08) : `crates/t3dd_tasks/src/graph/table.rs`, `crates/t3dd_tasks/tests/l3_graph.rs` ; exceptions `participant/scheduler.rs` (`SchedulerStatus::graph_retire_panics`), `src/diagnostics.rs` et une phrase de `docs/help/en/scheduler/scheduler.md` ; essais R1 à R6 ; part après la fusion de `tasks-voies-panique`
- **Dépend de** : la fusion de `tasks-fin-sans-blocage` (même `graph/table.rs` ; la frontière, la marque) ; son amendement de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, validé, avant le code ; avec `tasks-voies-panique`, même `docs/help/en/scheduler/scheduler.md` : le second à partir attend la fusion du premier
- **Critère de fin** : `tools/check.sh` ; chaque essai vu rouge sur sa faute posée ; le code machine de `retire_now` lu avant et après : rien de plus sans panique (D16) ; ferme à sa fusion l'écart ouvert de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` du site (3) (celui du site (5) se ferme à la fusion de `tasks-fin-sans-blocage`, point 32)
- **Tests et bancs portés** : essais nommés par son amendement, dont au moins : un corps retiré dont le destructeur panique dans la tâche de retrait, puis un retrait suivant libéré et les places réservées de la liste des retirés de nouveau libres ; avant la porte de P1 (aucun lot de P1 n'est reporté, DEC-239, DEC-258) ; son rang, après ce qui est en cours, est un choix du plan (DEC-266) ; un report après la porte irait au mainteneur ; hors du chemin de la première fenêtre ; **`core.md` amendement [`029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4`](../001-socle-du-moteur-et-reglages/amendements/029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4.md) point 8 (25), `ordonnanceur.md` amendement [`036-l-arret-de-l-ordonnanceur-et-le-registre-des-commandes`](../005-ordonnanceur-de-taches/amendements/036-l-arret-de-l-ordonnanceur-et-le-registre-des-commandes.md) point 1 (f) et (g)** (2026-12-05) : `core-L7b` touche aussi `graph/table.rs` (le vidage des corps retirés par `stop_here`, par la même fonction que la tâche de retrait) ; le second des deux qui fusionne reprend `develop` et porte l'accord ; la garde de ce lot couvre aussi ce vidage (un destructeur qui panique est attrapé, compté, dit, le vidage continue)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
