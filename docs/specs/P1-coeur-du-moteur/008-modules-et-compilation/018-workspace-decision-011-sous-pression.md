# workspace — amendement 11
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

### Amendement 11 (2026-11-20, validé par DEC-233)

Ce que les deux premiers tours de relecture de LT2b ont trouvé dans la lecture Linux de l'amendement 9.

1. **Quel point compte.** Un point `passive` ne compte que si un appareil de refroidissement y est rattaché : un fichier `cdev<m>_trip_point` de la zone contient son numéro (le fichier est en lecture seule, et vaut -1 quand rien n'est rattaché). Les seuils d'alerte que règle l'espace utilisateur (`x86_pkg_temp`, `int340x`, `iwlwifi`) n'ont pas de rattachement. Sous certains noyaux, ils valent 0 : ils mettaient sinon toute machine Intel « sous pression ». Les droits du fichier ne servent pas à trier : le Linux actuel rend inscriptible chaque point venu de l'arbre matériel (ARM, Android), et ce sont pourtant ceux qui ralentissent la machine.
2. **Lecture ratée.** Des zones ont un point rattaché, mais aucune température ne se lit : c'est un échec de lecture, qui compte comme « pas au repos », comme sous macOS. Si au moins une zone se lit, le niveau vient des zones lues.

