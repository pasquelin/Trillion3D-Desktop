# Les renvois de ce design changés par `core.md`

Spec : [`001-mires-sommaire-et-validation.md`](../001-mires-sommaire-et-validation.md) · amendement 19 de cette spec.

**Précision (2026-12-04 ; validé par : DEC-233, avec `core.md` amendement [`027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade`](../../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade.md), le 2026-12-04)** : ce que `core.md` amendement [`027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade`](../../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade.md) point 3 (b) change aux renvois de ce design ; validé avec lui. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | Partout où ce design renvoie à `HostLaunch.host_offers` (amendements où la table des fabricants d'entrée passe par le point 177 de `core.md`), lire `EngineBuilder::host_offer(name, value)` (`core.md` amendement [`027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade`](../../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade.md) point 3 (b)) : l'offre se donne toujours au lancement par le programme de l'hôte, par le constructeur de la façade ; rien d'autre ne change | §15 |
