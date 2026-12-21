# 156 — `tasks-ecarts-controle`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : trois écarts de code dans l'ordonnanceur fusionné : une attente depuis une tâche ou depuis

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `tasks-ecarts-controle` (neuf, 2026-11-30 ; contrôle des specs, rapport 08, écarts É1, É4, É7)
- **Contenu** : **trois écarts de code dans l'ordonnanceur fusionné** : une attente depuis une tâche ou depuis un fil de travail est refusée tout de suite par `task.wait_inside_task` et `task.wait_on_worker` (EX-9 ; `ordonnanceur.md` ligne 95 et §3.10) ; l'essai « le plus urgent d'abord » (TSK-F3, TSK-F8) ; l'essai « le nombre de fils reste constant sous charge » (TSK-F5)
- **Fichiers possédés** : `crates/t3dd_tasks/**` (code et essais), la page du manuel si une erreur devient visible
- **Dépend de** : aucun (code fusionné)
- **Critère de fin** : idem
- **Tests et bancs portés** : les trois essais nommés par `ordonnanceur.md` (lignes 2597, 2599, 3106-3107), chacun vu rouge sur sa faute posée ; **lancé le 2026-11-30** ; les écarts de design du même rapport (É2 compteurs allumés par défaut, É3 priorité jamais relue sous Linux et Windows, É5, É6, É8) attendent un amendement de l'architecte ; **le 2026-11-30 à 15 h 18** : écrit (`a6730edc`) ; conformité courte : 0 bloquant, 2 majeurs, 5 mineurs (`.claude/worktrees/comptes-rendus/conformite/tasks-ecarts-controle-conformite-2026-11-30.md`) ; corrigé dans le code (`df9256ad` : une attente depuis un rappel de minuteur ou une tâche d'amorçage sur un fil attaché est refusée ; le repère d'une tâche en cours est retiré même sur une panique ; trois essais durcis ; 200 passages sous charge sans échec) ; l'amendement d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` qui dit l'attache refusée depuis une tâche et le cas réel de `task.wait_on_worker` est chez l'architecte ; **relecture complète à lancer** (consigne prête), puis conformité finale, contrôle complet, fusion ; hors du lot, à suivre : un `Arc<Scheduler>` lâché sur un fil de travail s'attendrait lui-même (aucun appelant trouvé) ; **fusionné le 2026-11-30 (`1c4526a1`), poussé** : relecture complète (un tour propre, corrections relues), conformité finale (0 bloquant, 0 majeur ; ses deux mineurs fermés : un seul garde d'essai `Released`, l'attache refusée essayée dans les trois rôles), 200 passages de chaque essai sans échec, contrôle complet sur `4b646905` : les 17 étapes passées ; **restent ouverts, hors de ce lot** : CR1 et CR2 (§1.10), et, dans du code d'avant le lot, deux attaches d'un même fil sur deux ordonnanceurs dont l'un change son réglage de rotation (`refresh_spins`) ; le garde `RunningMark` de `run_inline` n'a pas d'essai de panique

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
