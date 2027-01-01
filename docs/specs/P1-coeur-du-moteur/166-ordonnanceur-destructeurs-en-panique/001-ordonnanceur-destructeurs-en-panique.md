# 166 — `tasks-destructeurs-panique`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un destructeur de l'application qui panique ne laisse rien tenu : (3) la libération des co

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `tasks-destructeurs-panique` (neuf, 2026-12-01 ; `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 22 (3), le site (4) confondu avec le (3) par l'accord du 2026-12-01 ; **le site (5) passé à `tasks-fin-sans-blocage` par le point 32, en brouillon, 2026-12-02** ; un amendement de ce design, validé, avant le code)
- **Contenu** : **un destructeur de l'application qui panique ne laisse rien tenu** : (3) la libération des corps de graphe retirés (`graph::run_retirement`, la tâche de retrait, où tombe la dernière référence de tout corps remplacé, vidé ou rendu ; `graphs.at_rest` n'en joue aucun, point 5, accord du 2026-12-01) : ce que deviennent la liste des retirés, son drapeau et la place réservée quand un destructeur panique ; le site rendu par un garde, le worker repris (la marque de l'application sur la seule branche du déroulement, point 21 (a)) ; rien de plus sans panique
- **Fichiers possédés** : `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent` (archive) points 17 et 18 (validé le 2026-12-08) : `crates/t3dd_tasks/src/graph/table.rs`, `crates/t3dd_tasks/tests/l3_graph.rs` ; exceptions `participant/scheduler.rs` (`SchedulerStatus::graph_retire_panics`), `src/diagnostics.rs` et une phrase de `docs/help/en/scheduler/scheduler.md` ; essais R1 à R6 ; part après la fusion de `tasks-voies-panique`
- **Dépend de** : la fusion de `tasks-fin-sans-blocage` (même `graph/table.rs` ; la frontière, la marque) ; son amendement de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, validé, avant le code ; avec `tasks-voies-panique`, même `docs/help/en/scheduler/scheduler.md` : le second à partir attend la fusion du premier
- **Critère de fin** : `tools/check.sh` ; chaque essai vu rouge sur sa faute posée ; le code machine de `retire_now` lu avant et après : rien de plus sans panique (D16) ; ferme à sa fusion l'écart ouvert de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` du site (3) (celui du site (5) se ferme à la fusion de `tasks-fin-sans-blocage`, point 32)
- **Tests et bancs portés** : essais nommés par son amendement, dont au moins : un corps retiré dont le destructeur panique dans la tâche de retrait, puis un retrait suivant libéré et les places réservées de la liste des retirés de nouveau libres ; avant la porte de P1 (aucun lot de P1 n'est reporté, DEC-239, DEC-258) ; son rang, après ce qui est en cours, est un choix du plan (DEC-266) ; un report après la porte irait au mainteneur ; hors du chemin de la première fenêtre ; **`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4` (archive) point 8 (25), `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `036-l-arret-de-l-ordonnanceur-et-le-registre-des-commandes` (archive) point 1 (f) et (g)** (2026-12-05) : `core-L7b` touche aussi `graph/table.rs` (le vidage des corps retirés par `stop_here`, par la même fonction que la tâche de retrait) ; le second des deux qui fusionne reprend `develop` et porte l'accord ; la garde de ce lot couvre aussi ce vidage (un destructeur qui panique est attrapé, compté, dit, le vidage continue)

## Rapport

Le destructeur d'un corps de graphe retiré peut paniquer : rien ne reste tenu. Le code vit dans `crates/t3dd_tasks/src/graph/table.rs`.

- **Le garde.** `RetiredFall` entoure la libération d'un corps (`free_clean`), pour la tâche de retrait et pour l'arrêt. Il agit sur le seul déroulement d'une panique (`retired_unwound`). Il rend la place, compte la panique, puis marque le fil : c'est une panique de l'application.
- **La liste et son drapeau.** La tâche interrompue avait baissé le drapeau. Un second garde, `RetirementTurns`, poste une autre tâche quand des corps restent dans la liste. Elle libère la suite sans nouveau remplacement.
- **Le worker.** Sa frontière attrape la panique, l'écrit au journal et le reprend. Sous `task.panic.on_system = stop`, le worker part, comme pour toute panique. Sur un fil attaché, la panique sort de l'appel qui a joué la tâche.
- **L'arrêt.** `free_retired_at_stop` n'a pas de frontière au-dessus de lui. Il attrape chaque panique, l'écrit au journal et continue. Un fil attaché qui part après l'arrêt emploie la même fonction. La charge de la panique tombe par `let_go_caught` : une seconde panique, venue de cette charge, est attrapée aussi.
- **La sortie en échec.** Sous `task.panic.on_system = stop`, une panique attrapée par l'arrêt compte parmi celles qui arrêtent le moteur (`TaskSignals::stop_caught_panic`). La sortie échoue pour elle, comme pour celle d'un worker. Limite : un fil attaché qui se détache après l'arrêt compte et écrit sa panique, mais la sortie est déjà décidée.
- **Le compte.** `SchedulerStatus::graph_retire_panics`, rendu par la commande `task.status`.
- **Essais** (`crates/t3dd_tasks/tests/l3_graph.rs`, R1 à R6). Le texte d'origine des essais R1 à R6 n'est plus dans le dépôt : ces essais suivent le « Contenu » ci-dessus.

| Essai | Faute posée, vue rouge |
|---|---|
| R1 `a_retired_graph_that_panics_leaves_its_worker_and_the_next_is_freed` | le fil n'est pas marqué |
| R2 `the_graphs_behind_one_that_panics_are_freed_without_another_replacement` | aucune tâche n'est postée |
| R3 `a_retired_graph_that_panics_gives_its_place_back` | la place reste prise |
| R4 `the_stop_frees_the_graphs_past_those_that_panic` | l'arrêt n'attrape rien |
| R5 `the_stop_survives_the_payload_of_a_retired_graph_that_panics` | la charge tombe hors d'une attrape |
| R6 `a_retired_graph_that_panics_at_the_stop_fails_the_exit_under_stop` | l'arrêt écrit seulement au journal |
| `two_threads_that_catch_a_panic_at_the_stop_write_its_place_in_turn` (`src/diagnostics.rs`) | aucun verrou entre les deux fils qui écrivent la place de l'arrêt |

- **Limite.** Deux destructeurs d'un même corps qui paniquent ensemble arrêtent le processus : Rust n'admet pas une seconde panique pendant le déroulement de la première. La page du manuel le dit.
- **Code machine de `retire_now`**, lu avant et après, en version optimisée, sous Linux x86-64 et aarch64. Le compilateur la met en ligne dans `run_found` et garde `free_clean` à part. `free_clean` a les mêmes instructions, aux décalages des champs près (178 et 184). `run_found` a le même nombre de chaque instruction (3112 et 3017). Rien de plus sans panique : les deux gardes ajoutent seulement du code froid.
- **Première écriture écartée.** Un seul garde, qui tenait aussi l'état partagé, ajoutait deux lectures à l'entrée de `free_clean`.
