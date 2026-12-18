# Les corrections du septième passage de conformité

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 17 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que les corrections du septième passage de conformité de `commandes-L1` ont trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | la reprise d'une écriture coupée **sans copie gardée** (un point de reprise, amendement [`016-le-septieme-passage-de-conformite-de-commandes-l1`](016-le-septieme-passage-de-conformite-de-commandes-l1.md) point 3), quel que soit `persist.sync` : si chaque fichier porte l'empreinte nouvelle, l'écriture est **terminée** (fiche retirée, `outcome: "completed"`) ; si aucun n'est encore renommé, elle **revient** (temporaires et fiche retirés) ; un fichier pas encore renommé dont le temporaire porte l'empreinte nouvelle se termine par son renommage. Elle n'est `persist.write_torn` que si un fichier n'a ni l'une ni l'autre empreinte. La ligne « déjà renommé sans copie » du tableau du §3.6 ne vaut que pour une écriture qui garde des copies | §3.6 |
| 2 | le rendu d'un dossier adopté qui attend le stockage appartient à l'appel qui le rend (`giving_back`) : un autre appel ne reprend pas le verrou de ce dossier pendant ce temps ; une annulation pendant l'attente rend le dossier à la fin du travail | §3.4 |
