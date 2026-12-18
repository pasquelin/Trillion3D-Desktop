# frame — amendement 26
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 26 (2026-11-30 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; ce que `ordonnanceur.md` amendement 34 point 24, validé, demande à ce design)** : `AttachedThread::pump` change de signature et refuse d'être appelé depuis une tâche. Aucune règle neuve pour ce design, aucune promesse retirée (DEC-264). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (demandé par `ordonnanceur.md` amendement 34 point 24, son texte versé mot pour mot ; vérifié le 2026-11-30 : aucun appel de `pump` dans `crates/t3dd_frame/src` hors de l'aide d'essai `src/step/tests.rs`, écrite `let _ =`) **La pompe d'un fil attaché**, au §3.5 après « Où il tourne » : « `AttachedThread::pump` rend `Result<PumpReport, TaskError>` et refuse `task.wait_inside_task` quand il est appelé depuis une tâche (`ordonnanceur.md` amendement 34 point 24). Le conducteur n'appelle pas `pump` (ni ce design ni `crates/t3dd_frame/src`, lus le 2026-11-30) ; s'il l'appelle un jour, c'est hors de toute tâche, et une erreur rendue remonte, jamais avalée. L'aide d'essai de `crates/t3dd_frame/src/step/tests.rs` garde `let _ =` et ne change pas. » Aucune phrase plus ancienne de ce design ne dit le contraire : le §3.5 dit déjà que le conducteur « n'exécute aucune tâche ». La même phrase, pour la façade, est au §3.7 de `core.md` (« La pompe d'un fil attaché », amendement 25 point 279). **Lot** : aucun dans ce design ; la signature change dans `tasks-fin-sans-blocage` (`ordonnanceur.md` amendement 34 point 24), et rien de `t3dd_frame` n'est à récrire | §3.5 |

