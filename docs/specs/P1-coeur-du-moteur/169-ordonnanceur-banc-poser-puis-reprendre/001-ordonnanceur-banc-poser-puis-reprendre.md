# 169 — `ordonnanceur-banc-reprise`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : la mesure « poser puis reprendre, avec l'exécution » : la partie du point 10 (2) ajoutée à

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ordonnanceur-banc-reprise` (neuf, 2026-12-02 ; **validé par DEC-233 le 2026-12-02, avec l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive)** : `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 34, sa validation à l'agent qui conduit, DEC-233 ; la décision du mainteneur du 2026-12-02, « Fusionner, mesurer plus tard (Recommandé) » — « Ce point est mesuré dans la série de mesures de nuit, au calme, avant la porte de P1 ; s'il coûte, on le corrige » (point 10 (4) (a)), citée au point 34 ; avance une partie d'`ordonnanceur-L6`, exception à DEC-235 et à DEC-239, qui la redit, par la décision du mainteneur du 2026-12-02)
- **Contenu** : **la mesure « poser puis reprendre, avec l'exécution »** : la partie du point 10 (2) ajoutée à `bench/ordonnanceur` : une chaîne de N tâches à charge fixe vides (`spawn_fixed`), chacune posant la suivante dans la file locale d'un participant seul, jouée par un seul appel de `pump`, chronométrée d'un bloc, les tâches comptées par elles-mêmes ; p50, p99 et leurs écarts interquartiles ; la règle du bruit (DEC-103), le pas de l'horloge divisé par N ; au p99, la lecture du point 30 (e), retouché le 2026-12-03, après un contrôle « A contre A » passé dans la même séance ; le bâti du lot prend `t3dd_tasks` au commit de fusion de `tasks-fin-sans-blocage` dans `develop`, la référence au premier parent de ce commit
- **Fichiers possédés** : `bench/ordonnanceur/**` (la partie « poser puis reprendre » et sa section de la fiche ; le cadre commun repris tel quel) ; `bench/resultats/P1/ordonnanceur-reprise.json`
- **Dépend de** : la fusion de `tasks-fin-sans-blocage` et celle d'`ordonnanceur-banc-tir` ; `ordonnanceur-L6` part après sa fusion
- **Critère de fin** : `tools/check.sh bench` ; sa relecture complète et sa conformité ; joué « dans la série de mesures de nuit, au calme, avant la porte de P1 » (les mots du mainteneur ; avec `ecs-L9` et `frame-L8`, les deux de DEC-235), avant la porte de P1, `uptime` lu d'abord, un seul banc à la fois ; l'issue du point 34 (c) : dans le bruit, l'écart suivi de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` se ferme ; une perte au-delà du bruit rouvre `run_pooled` avant la porte (DEC-080), et la porte ne se franchit pas sur une perte non tranchée
- **Tests et bancs portés** : un lot refusé quand une tâche manque ; agent de mesures (`opus` pour l'écrire, `sonnet` pour le jouer, DEC-084) ; avant la porte de P1 ; hors du chemin de la première fenêtre ; **fusionné le 2026-12-10** : la partie `task-end` du banc (point 34), deux tours de relecture complète, conformité et ses retouches ; fichiers hors de la ligne acceptés par le conducteur : `bench/timed-tasks/Cargo.lock` et `bench/timed-gpu/Cargo.lock` (le signal de pression de `t3dd_alloc`, chacun construit `--locked`) ; `tools/check.sh` passé en entier ; la mesure au calme reste à faire (commande dans la fiche du banc), avec la série de nuit de la porte

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
