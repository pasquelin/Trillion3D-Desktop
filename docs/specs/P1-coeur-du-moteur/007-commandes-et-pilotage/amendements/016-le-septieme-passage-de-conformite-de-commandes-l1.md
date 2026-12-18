# Le septième passage de conformité de `commandes-L1`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 16 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que le septième passage de conformité de `commandes-L1` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | « un pas rejoué pose les mêmes opérations » (amendement [`015-le-sixieme-passage-de-conformite-de-commandes-l1`](015-le-sixieme-passage-de-conformite-de-commandes-l1.md) point 5) vaut pour **toutes** ses opérations, lectures comprises : un pas rejoué repose chaque lecture du ménage, que le journal de rejeu lui rend dans l'ordre ; seul le choix est gardé dans le travail, jamais une lecture sautée | §3.4, §3.6 |
| 2 | la récolte (amendement [`015-le-sixieme-passage-de-conformite-de-commandes-l1`](015-le-sixieme-passage-de-conformite-de-commandes-l1.md) point 2) lit d'abord sans verrou, comme `job.list` ; elle ne prend le `.lock` que d'un dossier vu sans `.ckpt` et revérifie sous le verrou ; un registre retient pour sa vie les jetons vus avec des points et ne les revisite pas au ménage (le gel suivant les revoit) ; aucun verrou de récolte n'est tenu pendant une attente du stockage ni pendant la pause d'un travail | §3.4 |
| 3 | un point de reprise s'écrit **sans copie gardée** : c'est l'état d'un travail en cours, pas un fichier du projet, et le renommage atomique suffit à ne jamais le perdre à moitié ; `PersistOptions` dit si une écriture garde des copies ; « jamais zéro copie gardée » (§3.6, `persist.backups_kept`) vaut pour les fichiers du projet et de l'utilisateur | §3.4, §3.6 |
| 4 | une récolte efface sous le verrou les temporaires d'une écriture coupée d'un dossier sans `.ckpt` avant son `.lock` ; un dossier qui garde un autre fichier garde son `.lock` (la récolte suivante le revoit) | §3.4 |
| 5 | après un lancement ou un refus, une reprise dont le rendu du dossier attend ne refait pas sa prise : elle ne la refait que si la reprise est encore à lancer ou réservée | §3.4 |
| 6 | la fin d'un registre fait des entrées-sorties : l'hôte le détruit hors d'une frame ; la documentation de `Registry` le dit | §3.4, §4 |
