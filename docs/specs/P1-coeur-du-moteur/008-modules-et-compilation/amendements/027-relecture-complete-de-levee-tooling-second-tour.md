# Relecture complète de `levee-tooling`, second tour

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 27 de cette spec.

Ce que le second tour de la relecture complète de `levee-tooling` fait dire à ce design (aucun défaut grave, un moyen, trois faibles). Lot : `levee-tooling`.

1. **Le nombre de lectures de l'horloge propre à un banc a les deux bornes du réglage commun** (complète le point 1 du amendement [`026-relecture-complete-de-levee-tooling-premier-tour`](026-relecture-complete-de-levee-tooling-premier-tour.md)) : `prep-frame-attente` et `prep-reglages-lecture` lisent leur propre nombre par une seule fonction publique de `bench/shared`, qui prend le réglage commun pour défaut et ses deux bornes ; une valeur hors bornes de leur variable est refusée au départ (statut 2), par son nom. Les deux blocs identiques d'aujourd'hui partent.
2. **Les textes disent le défaut d'aujourd'hui** : le README de chacun des deux bancs donne pour défaut la valeur du réglage commun, pas une constante.
3. **La raison d'une borne dit vrai** : celle de la borne haute du facteur du bruit ne promet pas ce que la règle ne fait pas (quand les deux écarts interquartiles sont nuls, la règle lit tout écart, quel que soit le facteur) ; celle de la borne haute des lectures de l'horloge dit sa mémoire dans la bonne unité.
