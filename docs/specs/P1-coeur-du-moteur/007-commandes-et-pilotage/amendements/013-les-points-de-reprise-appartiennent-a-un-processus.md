# Les points de reprise appartiennent à un processus

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 13 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : les points de reprise appartiennent à un processus. Quatre passages de conformité ont trouvé des courses entre processus à chaque version d'un verrou par point ; on retire la cause : plus aucun partage fin entre processus. Remplace les points 1, 2 et 4 du amendement [`012-la-vie-d-un-point-de-reprise-ecrite-une-fois`](012-la-vie-d-un-point-de-reprise-ecrite-une-fois.md) et le point 1 du amendement [`011-la-conformite-de-commandes-l1`](011-la-conformite-de-commandes-l1.md) ; le point 7 du amendement [`009-la-relecture-de-commandes-l1-troisieme-tour`](009-la-relecture-de-commandes-l1-troisieme-tour.md). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | chaque processus écrit ses points dans son propre dossier `checkpoints/<jeton>/` et tient, toute sa vie, le verrou de `checkpoints/<jeton>.lock` ; aucun verrou par point, aucun renommage `.taken`, aucun réglage de délai de grâce | §3.4 |
| 2 | dans un processus, la table des travaux est la seule autorité : une reprise marque le point « en reprise » dans la table (exclusion en mémoire), le lit, lance le travail, puis l'efface ; un refus ou une annulation avant le lancement rend la marque, le fichier n'a jamais bougé ; une mort du processus laisse le point en place, reprenable | §3.4 |
| 3 | un processus **adopte** le dossier d'un processus mort en prenant son verrou (libre) et en le gardant jusqu'à ce qu'il ait repris ou effacé tous ses points ; jamais de test du verrou suivi d'une action ; `job.list {resumable: true}` montre les points de ce processus et des dossiers adoptés ; un dossier dont le verrou est tenu n'est ni lu ni touché | §3.4 |
| 4 | le ménage ne touche que le dossier de ce processus et les dossiers adoptés, d'après la table ; un dossier adopté vide est effacé avec son `.lock` | §3.4 |
| 5 | la fin d'un travail à points (succès, échec, annulation) est le dernier pas du travail, par son journal de rejeu : chaque opération de stockage attend sa réponse ; le point est effacé **avant** que la fin soit postée (vrai aussi pour une commande dont la fin s'applique à une frontière) | §3.4, §3.15 |
| 6 | `job.cancel` d'un travail parqué pose le drapeau et rend la tâche au lanceur : aucune opération de stockage sur le fil de l'appelant | §3.4, §5 |
| 7 | une place réservée se consomme (`start` ou `give_back`, `#[must_use]`, champ privé) ; `RESERVED` → `Free` par un échange atomique qui vérifie l'état | §3.4 |
| 8 | §9.4 reçoit la ligne de `job.max_running` (type, bornes, unité, portée, prise d'effet, provenance du défaut), et `core-L7` l'ajoute à `CommandCoreSettings` | §9.4 |
| 9 | le jeton est tiré une fois par **registre** (deux registres d'un même processus ne partagent jamais un dossier) ; le verrou du dossier propre est pris au premier point (un registre sans point ne crée aucun fichier) ; un point repris qu'on ne peut pas effacer reste marqué pour la vie du registre, avec un avertissement ; un dossier adopté vidé perd son `.lock`, le dossier vide peut rester | §3.4 |
