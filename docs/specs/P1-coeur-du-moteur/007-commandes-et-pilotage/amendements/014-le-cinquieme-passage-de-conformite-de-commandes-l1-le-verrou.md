# Le cinquième passage de conformité de `commandes-L1` : le verrou de dossier

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 14 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que le cinquième passage de conformité de `commandes-L1` a trouvé sur le verrou de dossier. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le verrou du dossier propre est pris **au gel du registre**, une fois, avant tout travail (remplace « au premier point » du amendement [`013-les-points-de-reprise-appartiennent-a-un-processus`](013-les-points-de-reprise-appartiennent-a-un-processus.md) point 9) ; il est créé déjà pris : un fichier temporaire verrouillé, puis renommé en `<jeton>.lock` (aucun instant où il existe sans être tenu) | §3.4 |
| 2 | adopter un dossier mort est une action d'une reprise seulement : prendre son verrou, marquer les points repris, puis rendre le verrou dès qu'il ne reste rien de reprenable pour ce registre (jamais gardé pour des points d'un autre projet ou d'un autre catalogue) ; un dossier est « vide » quand il n'a plus aucun `.ckpt`, quelle que soit la commande ; son `.lock` s'efface **pendant** que le verrou est tenu | §3.4 |
| 3 | `job.list {resumable: true}` reste une lecture : il liste les points des dossiers dont le verrou est libre sans les adopter ni rien effacer | §3.4, §9.1 |
| 4 | un point repris qu'on ne peut pas effacer garde une marque « effacement raté » que la fin du travail ne retire pas ; l'avertissement `io_failed` part sur l'enveloppe de l'appel | §3.4 |
| 5 | le ménage choisit les points à effacer et les marque sous le même verrou que la reprise | §3.4 |
| 6 | le chemin d'un point demandé à `job.resume` doit être `<32 chiffres hexadécimaux>/<commande>/<nom>.ckpt`, refusé avant tout fichier sinon | §3.4 |
| 7 | un travail refusé par l'exécuteur après un réveil passe par sa fin journalisée (`close_job`), comme les autres | §3.4 |
| 8 | le stockage a `StorageBackend::create_locked(path)` (fichier créé déjà verrouillé : temporaire `create_new` verrouillé puis renommé sur disque) et `StorageOp::ListFolders` ; sous Windows, si le renommage d'un fichier tenu ne garde pas son verrou, la forme de repli est d'ouvrir `<jeton>.lock` en accès exclusif, à vérifier sur la première machine Windows ; `job.list` prend un verrou libre puis le rend aussitôt, sans rien changer | §3.4, §3.6 |
