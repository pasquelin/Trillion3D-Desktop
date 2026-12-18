# frame — amendement 28
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 28 (2026-12-04, écrit par l'architecte ; validé par : DEC-233, avec `core.md` amendement 28, le 2026-12-04)** : ce que `core.md` amendement 28 point 5 demande à ce design ; validé avec lui. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | Au point 11 de l'amendement 7, « Elle sait que tout dort par les crochets de service de la façade que le conducteur appelle déjà en entrant au repos et en en sortant (`arm_idle_wake`, `disarm_idle_wake`, `frame-L5`) : la façade y pose son drapeau « au repos » » devient « Elle sait que tout dort par `t3dd_frame::idle::rest_turns()` (`core.md` amendement 28 point 5) » ; au point 92 (h) de l'amendement 13, `ServiceSource::rest_changed` ne s'écrit pas, et le §4 gagne `pub fn rest_turns() -> u64` (sous `t3dd_frame::idle` : impair quand la boucle est au repos) ; le reste, règle, coût, essais et fichiers, est celui de `core.md` amendement 28 point 5 | §3.10, §4, amendement 7 point 11, amendement 13 point 92 (h) |

