# reglages — amendement 19, suite 4
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

*[Note d'un amendement brouillon, le texte validé ci-dessus inchangé : `commandes.md`, amendement [`093-l-outil-t3dd-tel-que-la-premiere-passe-de-commandes-l6`](../007-commandes-et-pilotage/amendements/093-l-outil-t3dd-tel-que-la-premiere-passe-de-commandes-l6.md) (de `commandes-L6`, brouillon, à valider, DEC-233), points 22 (f) et 28 (exception de fichiers nommée) — le point « jeu » est écrit et lit les déclarations du jeu, mais un jeu n'inscrit que les ensembles de ses hôtes : la jointure du point 59 (c) reste non bloquante, ses constantes non jointes dans `unverified_setting_constants`, jusqu'à ce que `core-LT6` donne les déclarations de tous les ensembles (`every_set`, que `constants_point` prend ; le contrôle lui passe `None` d'ici là). Elle échouera alors pour une constante qu'aucune déclaration ne joint.]*

Réglages ajoutés au §9 par les points 19 et 22 :

| Réglage | Type | Défaut et origine | Bornes | Unité | Portée ; sources ; écrivain | Prise d'effet |
|---------|------|-------------------|--------|-------|-----------------------------|---------------|
| `setting.search_page_size` | entier | 100, `machine = none` ; `reasoning:` la page de `setting.list`, qu'il remplace pour la recherche | 1 à `PAGE_SIZE_MAX` (10 000) | entrées | `global` ; projet, utilisateur, session, joueur ; auteur, joueur | `reload(host)` : l'index de recherche est figé au gel |
| `setting.schema_path` | chemin | `.t3dd/schema/settings.schema.json`, `machine = none` ; `reasoning:` un seul schéma pour tous les fichiers de l'auteur, rangé dans le dossier que le moteur tient dans le projet, à part des fichiers de l'auteur | 1 octet à la longueur d'un chemin du moteur ; chemin relatif du projet, sans caractère de contrôle (amendement 19 point 41) | octets | `global` ; projet, session ; auteur | immédiat (prochaine écriture d'un fichier d'auteur, prochain `schema.generate`) |


