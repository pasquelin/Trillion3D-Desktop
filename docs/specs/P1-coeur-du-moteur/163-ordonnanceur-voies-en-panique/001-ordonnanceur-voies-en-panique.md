# 163 — `tasks-voies-panique`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un vidage de voie qui panique rend la voie : aujourd'hui, une panique pendant lane::run_dr

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `tasks-voies-panique` (neuf, 2026-12-01 ; `ordonnanceur.md` amendement [`034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot`](../005-ordonnanceur-de-taches/amendements/034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot.md) point 22 (2) ; un amendement de ce design, validé, avant le code)
- **Contenu** : **un vidage de voie qui panique rend la voie** : aujourd'hui, une panique pendant `lane::run_drain` (l'élément de l'application, ou le code du vidage) laisse le mot de la voie « en vidage » et le drapeau du tirage tenu, et ses dépôts ne sont plus jamais vidés, que le worker parte ou survive ; le vidage rendu par un garde quelle que soit la panique (le drapeau lâché, la place du vidage rendue, l'élément en cours compté perdu, la voie reprise au vidage suivant) ; ce garde ne marque « application » que l'appel de l'élément, comme `Departure` au point 19 : alors le worker est repris (point 21 (a)) ; une panique du code du vidage, le contrôle `debug_assert!` de `EngineLane::hold_head` compris, reste une panique du moteur, jamais reprise (point 21 (c) ; point 14, accord du 2026-12-01) ; rien de plus par élément qui ne panique pas
- **Fichiers possédés** : `ordonnanceur.md` amendement [`048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent`](../005-ordonnanceur-de-taches/amendements/048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent.md) points 16 et 18 (validé le 2026-12-08) : `crates/t3dd_tasks/src/lane.rs`, `crates/t3dd_tasks/tests/l4_lanes.rs` ; exceptions `src/diagnostics.rs` (retrait de `clear_application_mark`, `LaneEntry::lost`) et une phrase de `docs/help/en/scheduler/scheduler.md` ; essais V1 à V8
- **Dépend de** : la fusion de `tasks-fin-sans-blocage` (la frontière du worker, la marque, le point 21 (c)) ; son amendement de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, validé, avant le code ; avec `tasks-destructeurs-panique`, même `docs/help/en/scheduler/scheduler.md` : le second à partir attend la fusion du premier
- **Critère de fin** : `tools/check.sh` ; chaque essai vu rouge sur sa faute posée ; le code machine de la boucle du vidage (par élément) lu avant et après, sur aarch64 et x86-64 : identique au retour (la règle du point 10) ; ferme à sa fusion l'écart ouvert de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` (site (2))
- **Tests et bancs portés** : essais nommés par son amendement, dont au moins : un élément de voie qui panique sur un worker, puis un dépôt suivant vidé, le worker repris ; avant la porte de P1 (aucun lot de P1 n'est reporté, DEC-239, DEC-258) ; son rang, après ce qui est en cours, est un choix du plan (DEC-266) ; un report après la porte irait au mainteneur ; hors du chemin de la première fenêtre ; **fusionné le 2026-12-09** : `ordonnanceur.md` amendement [`048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent`](../005-ordonnanceur-de-taches/amendements/048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent.md) validé par le conducteur, l'écart x86-64 accepté par le mainteneur ; trois tours de relecture complète, conformité et ses retouches ; `tools/check.sh` passé sauf deux essais d'allocation une fois sous une charge de 120 (verts seuls)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
