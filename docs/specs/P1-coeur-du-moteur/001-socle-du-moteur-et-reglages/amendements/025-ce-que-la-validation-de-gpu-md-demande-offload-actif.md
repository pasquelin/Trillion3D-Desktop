# Ce que la validation de `gpu.md` demande : `offload` actif par défaut

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 25 de cette spec.

**Précision (2026-11-27, validé par DEC-241)** : ce que la validation de `gpu.md` demande à ce design (sa question 6 ; réponse du mainteneur : `offload` actif par défaut). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (`gpu.md` §13.6, amendement 1 ligne 6) la table « Pris par défaut dans un nouveau projet (hôte « jeu ») » gagne la ligne « répartiteur entre processeur et carte graphique (`offload`) », design `gpu.md`, chantier P2, après celle de la carte graphique : un nouveau projet a ce module actif. Le module `gpu_work_graphs` n'y entre pas : il n'est pas pris par défaut (éteint, DEC-158). Aucun lot de P1 n'en dépend : la ligne est lue par `offload-L1` | §3.2 |
