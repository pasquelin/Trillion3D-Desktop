# reglages — amendement 4
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Amendement 4 (2026-11-23, validé par DEC-233)** : ce que la relecture de `reglages-L1` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | une sortie et un profil de joueur ne reçoivent une copie que des ensembles qui ont des champs de leur portée ; ils n'ont rien à lire ailleurs, et chaque publication leur parvient | §3.9, §6 |
| 2 | un réglage se marque toujours dans le contexte de sa portée, quelle que soit la couche qui l'a changé ; un fichier de profil de joueur ou de scène qui pose un réglage d'une autre portée est refusé à la lecture | §3.4, §3.9 |
| 3 | ordre du gel : fichiers, résolution des seuls réglages de `setting.*` (`own_set()`), ligne de commande, résolution, `reshape`, résolution ; les sélecteurs de profils sont résolus avant les réglages de leurs profils | §3.6 |
| 4 | un essai à blanc ne prend pas de numéro de version | §4 |
| 5 | les machines synthétiques de la table (§3.6) couvrent aussi x86-64, des lignes de cache de 64 octets et des pages de 4 Kio (Windows, Linux, console, navigateur), pour prouver qu'aucun défaut ne suppose les valeurs d'une machine (DEC-148) | §3.6, §12 |

