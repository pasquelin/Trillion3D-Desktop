# Les corrections du second tour de L3

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 17 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que les corrections du tour 2 de L3 ont trouvé et précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (défaut de L2 trouvé sous forte charge) le démarrage de l'ordonnanceur n'attend que les workers de frame, jamais ceux de service, qu'une machine chargée peut laisser sans cœur (remplacé par le amendement [`053-un-ouvrier-fait-ce-qu-il-garde-avant-de-poser-sa-classe`](053-un-ouvrier-fait-ce-qu-il-garde-avant-de-poser-sa-classe.md), point 3) ; l'étalonnage de l'attente active se fait entre deux workers de frame (avec moins de deux, il n'a pas lieu et le défaut du réglage s'applique) ; le thread de démarrage lit lui-même la mesure des niveaux de cœurs et la clôt à l'échéance, au plus tard une fenêtre de mesure plus tard : aucun worker ne la clôt pendant cette lecture | §3.4, §3.5 |
| 2 | précise le amendement [`016-la-relecture-de-l3-second-tour`](016-la-relecture-de-l3-second-tour.md) point 3 : la liste d'attente des files pleines, réservée à la création du participant et agrandie au repos, grandit encore si elle est pleine pendant une image (aucun worker ne viderait les files sinon) ; cette allocation est comptée et se voit dans les compteurs | §3.7 |
| 3 | complète le amendement [`012-le-debut-de-l3-le-graphe`](012-le-debut-de-l3-le-graphe.md) : pour les points 10 et 14, L3 touche aussi `participant/error.rs` (`TaskError::BoundThreadGone`, `task.bound_thread_gone` pour `spawn_fixed_to`), `throttle.rs`, `scheduler.rs`, `worker.rs`, `participant/mod.rs` et `tests/l2_probe.rs` ; les modèles loom du compteur des exécutions closes et de l'issue vivent dans `src/graph/model_close.rs` | §14 |
