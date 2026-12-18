# frame — amendement 6
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 6 (2026-11-23, validé par DEC-233)** : ce que la conformité de L1 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `TrackClock` garde l'instant dû du pas suivant, rafraîchi au retour d'un lot, à une nouvelle ancre, aux changements d'échelle et de cadence ; `next_due()` le lit sans division | §3.3 |
| 2 | critère de fin de `frame-L6` : un test prouve qu'une valeur de `frame.sim.max_ticks_per_job` ou `max_backlog_ticks` relevée en marche attend le rechargement de l'anneau (la part de l'horloge est prouvée par `segment_index_never_grows` en L1) | §14 |
| 3 | « environ 133 ms de retard toléré » vaut à 60, 120 et 240 pas par seconde ; ailleurs, au plus environ 133 ms (83 ms à 24000/1001), par l'arrondi vers le bas des pas par lot | §9 |

