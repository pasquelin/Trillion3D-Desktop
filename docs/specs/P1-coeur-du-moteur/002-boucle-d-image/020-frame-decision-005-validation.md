# frame — amendement 5
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 5 (2026-11-23, validé par DEC-233)** : ce que la relecture de L1 (tour 1) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `frame.sim.step_mode = variable` est refusé en `lockstep` (le `lockstep` est à pas fixe) ; L6 le vérifie au chargement des réglages ; remplace, pour ce mode, la fin de l'amendement 4 point 5 | §3.3, §9 |
| 2 | un groupe est dissous dès qu'un de ses membres est retiré de la table | §3.5 |
| 3 | `TimeDropped.real_ns` est le retard du premier pas non commencé : `now − due_at(next)` en `realtime`, et en `external` dans le temps de la source (instant atteint au dernier battement − début du pas `next`) ; l'ancre réelle garde l'instant simulé de son pas (aucune division recalculée à chaque réveil) ; `LotPlan::clock_after(previous)` donne l'horloge d'un pas depuis celle du précédent (une division par pas) ; en `external`, l'écart entre battements est arrondi vers le haut (un battement donne exactement un pas, où que soit l'origine) et une source dont le numéro d'image recule repose l'origine | §3.3, §3.4 |

