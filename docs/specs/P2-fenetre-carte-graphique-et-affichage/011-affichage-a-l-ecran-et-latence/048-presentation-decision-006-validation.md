# presentation — amendement 6
Index : [presentation.md](011-presentation-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

**Amendement 6 (2026-11-29, validé par DEC-233)** : l'amorçage des fils qui appellent la frontière de la carte graphique (`ordonnanceur.md` amendement 31 point 13 ; `gpu.md` amendement 8 ligne 42). **Amorçage** : le corps de `t3dd-present-<n>` (appels F21 dans une réserve de libération, lecture de la table des objets) et, là où il appelle la frontière Metal (visionOS), celui de `t3dd-xr-frame`, appellent **en premier** la fonction d'amorçage du module de la carte graphique (`ordonnanceur.md` amendement 31 point 13 ; `gpu.md` amendement 8). Ni `gpu-L3` ni `metal-L1` n'en dépendent ; `presentation-L1`, si. (§5, la table des fils ; §14.) Le statut et le bloc « Validation » ne changent pas.

