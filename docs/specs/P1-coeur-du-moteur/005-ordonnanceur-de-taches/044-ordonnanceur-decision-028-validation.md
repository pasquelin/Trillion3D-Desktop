# ordonnanceur — amendement 28
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md) · [amendements](../../P1/005-core-taches-threads/README.md)

**Amendement 28 (2026-11-29, validé par DEC-233)** : ce que les arrêts de l'auteur de `core-L6` (la crate des modules) demandent à ce design (`core.md` amendement 25 point 38) : une poignée qui ouvre hors de la frame ce qu'un travail de fond garde. Le statut et le bloc « Validation » ne changent pas. **Conformité du 2026-11-29 : non conforme** (avec `core.md` amendement 25 points 37 à 53 : quatre bloquants, treize majeurs) ; un architecte reprend ces lignes : seul ce que la reprise confirme se code. **Repris le 2026-11-29 : `core.md` amendement 25 points 56 à 84.**

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (A3 de `core-L6`, 2026-11-29) **`TaskOpener`** : une poignée clonable sur l'état partagé de l'ordonnanceur, comme `JobSpawner` (amendement 21 point 6), donnée par `Scheduler::task_opener(&self) -> TaskOpener`, qui ouvre **hors de la frame** ce qu'un travail de fond garde : `open_lane`, `spawn_dedicated`, `spawn_fixed`, `arm_timer`, `disarm_timer`, chacune déléguant à la fonction que `Scheduler` appelle déjà (mêmes erreurs). Pourquoi pas `TaskContext` : tout nœud d'un pas en reçoit un, et une voie ouverte dans un pas allouerait ; la poignée n'est donnée qu'à qui la reçoit de la façade. Coût : un clone d'`Arc` par préparation, rien d'autre. Essai : `task_opener_opens_like_the_scheduler`. Lot : `core-L6`, exception sur un fichier neuf `crates/t3dd_tasks/src/opener.rs`, sa ligne dans `lib.rs` et la méthode de `participant/scheduler.rs` | §4 |

