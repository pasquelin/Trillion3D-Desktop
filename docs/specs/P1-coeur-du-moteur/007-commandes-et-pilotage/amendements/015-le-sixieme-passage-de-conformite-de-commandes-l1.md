# Le sixième passage de conformité de `commandes-L1`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 15 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que le sixième passage de conformité de `commandes-L1` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | une reprise vérifie l'adoption du dossier et pose la marque du point dans une seule prise du verrou en mémoire ; un dossier adopté n'est rendu que si aucun point n'y est marqué **ni en cours de marque** | §3.4 |
| 2 | à sa fin, un registre dont le dossier n'a aucun `.ckpt` efface son `<jeton>.lock` pendant qu'il le tient ; au gel, et dans le ménage hors frame, un registre récolte les `.lock` et `.new` libres des dossiers sans `.ckpt` (prendre le verrou, vérifier, effacer pendant qu'il est tenu, rendre) ; les sous-dossiers vides `<jeton>/<commande>/` partent avec leur dossier | §3.4 |
| 3 | `job.list {resumable: true}` saute un point introuvable à la lecture | §3.4 |
| 4 | une attente du stockage pendant le rendu d'un dossier adopté garde le dossier adopté ; une erreur de rendu après un lancement réussi ou un refus est un avertissement, pas l'erreur de l'appel | §3.4 |
| 5 | `StorageOp::RemoveFolder` (efface un dossier vide) ; le ménage décide une fois par point de reprise et garde sa décision dans le travail jusqu'à ce qu'elle soit faite (un pas rejoué pose les mêmes opérations au stockage) ; ses échecs ne font pas échouer le travail, la récolte suivante réessaie ; une commande à points ne change son résultat qu'une fois le point écrit | §3.4, §3.6 |
