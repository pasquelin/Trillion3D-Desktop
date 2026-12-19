# Pression thermique sous Linux : quel point compte

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 10 de cette spec.

Ce que les deux premiers tours de relecture de LT2b ont trouvé dans la lecture Linux du amendement [`008-la-passe-lt2b-le-c-des-telephones-et-la-partie-machine`](008-la-passe-lt2b-le-c-des-telephones-et-la-partie-machine.md).

1. **Quel point compte.** Un point `passive` ne compte que si un appareil de refroidissement y est rattaché : un fichier `cdev<m>_trip_point` de la zone contient son numéro (le fichier est en lecture seule, et vaut -1 quand rien n'est rattaché). Les seuils d'alerte que règle l'espace utilisateur (`x86_pkg_temp`, `int340x`, `iwlwifi`) n'ont pas de rattachement. Sous certains noyaux, ils valent 0 : ils mettaient sinon toute machine Intel « sous pression ». Les droits du fichier ne servent pas à trier : le Linux actuel rend inscriptible chaque point venu de l'arbre matériel (ARM, Android), et ce sont pourtant ceux qui ralentissent la machine.
2. **Lecture ratée.** Des zones ont un point rattaché, mais aucune température ne se lit : c'est un échec de lecture, qui compte comme « pas au repos », comme sous macOS. Si au moins une zone se lit, le niveau vient des zones lues.
