# presentation — amendement 19
Index : [presentation.md](011-presentation-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

**Amendement 19 (2026-12-04, écrit par l'architecte ; validé par : DEC-233, avec `core.md` amendement 28, le 2026-12-04)** : ce que `core.md` amendement 28 point 3 (b) change aux renvois de ce design ; validé avec lui. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | Partout où ce design renvoie à `HostLaunch.host_offers` (amendements où la table des fabricants d'entrée passe par le point 177 de `core.md`), lire `EngineBuilder::host_offer(name, value)` (`core.md` amendement 28 point 3 (b)) : l'offre se donne toujours au lancement par le programme de l'hôte, par le constructeur de la façade ; rien d'autre ne change | §15 |

