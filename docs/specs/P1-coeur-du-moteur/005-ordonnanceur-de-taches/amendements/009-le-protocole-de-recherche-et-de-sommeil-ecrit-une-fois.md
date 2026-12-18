# Le protocole de recherche et de sommeil, écrit une fois

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 9 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : le protocole de recherche et de sommeil, écrit une fois (quatre passages de conformité de L2 ont trouvé des réveils perdus à chaque correction locale). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | une seule règle, `stop_searching(family, place, Found | Sleeping | Leaving)`, est le seul moyen de cesser de compter comme chercheur, pour un worker comme pour un attaché ; un participant qui renonce à dormir parce qu'il voit du travail recompte comme chercheur ; seul le dernier chercheur d'une famille réveille, et seulement pour du travail qu'un dormeur de cette famille prend | §3.14 |
| 2 | « le travail que prend un dormeur de cette famille » est **un seul prédicat**, lu à la fois par `has_work` et par `stop_searching` (étagère de fond de l'image sans worker d'image, étagère orpheline à `never`, bandes) : jamais deux copies de la règle | §3.13, §3.14 |
| 3 | barrière `SeqCst` après `end_search` pour tout arrêt sauf `Found`, et avant toute lecture du masque des dormeurs qui décide d'un réveil (`wake_worker` comme `wake_one`) | §3.14 |
| 4 | le rôle de gardien du temps passe au moment où le gardien prend du travail alors qu'une échéance reste posée, et seulement s'il n'était pas compté comme chercheur (sinon la chaîne de réveils y pourvoit déjà) ; précise le amendement [`008-les-corrections-du-second-tour-de-l2`](008-les-corrections-du-second-tour-de-l2.md) point 6 | §3.9 |
| 5 | le protocole a un modèle loom (§10, §12) qui garde les ordres mémoire réels et couvre : un poseur indépendant en course avec un départ, deux tâches (chaîne), deux poseurs (reprise de `wake_one`), l'étagère réservée aux workers avec un attaché qui s'endort (`wake_worker`), une famille sans worker avec deux attachés | §10, §12 |
