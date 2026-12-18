# Ce que la conformité de L1 a trouvé

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 4 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : ce que la conformité de L1 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4, dans `t3dd_topology` : `TopologyReader` (`new`, `read` qui rend `Reread { topology, changed }`, `topology`) ; `CpuTopology::levels_in_use` ; `CoreLevel::units_permitted` ; `UnitDescription::memory_node` (le nœud mémoire d'une unité, 0 si le système ne le donne pas) ; `EnergyState::absent` ; les champs `WorkerPlan::units` et `fast_units` ; la lecture du rapport entre niveaux (`read_level_ratio`, `LevelRatioReading`, `LevelRatioAbsence` et ses raisons `participants_not_covering`, `groups_not_parted`, `measure_cut`, `probe_off`, `LevelRatioRule`, `LevelRatioParticipants`, `level_ratio_participants`, `HARDWARE_THREADS_NOT_TOLD`) ; la référence de la sonde (`ProbeReference`, `ProbeVerdict`, `ProbeLength`, `ProbeLengthRule`, `ProbeBlocked`, `probe_threshold`) ; `ClassRefusal`, `main_thread_says_throttled`, `Share`. Les raisons sont celles que `task.topology.get` montrera (L5) | §4 |
| 2 | entrent au §4, dans `t3dd_base::noise` : `NOISE_IQRS`, `ONE_STEP_FACTOR`, `noise_threshold`, `Gap`, `noise_gap`, `noise_gap_of_means` (écrite pour `bench-runner`, qui la prend au lot LT suivant), `real` (un entier en réel, la seule conversion de ce genre), et la médiane et l'écart entre quartiles par interpolation (`median_and_range`), à un seul endroit pour le moteur et les bancs | §3.25, §4 |
| 3 | la règle 2 du §3.3 et le point 3 du §3.25 se lisent sur les **niveaux en usage** (au moins un cœur permis), non sur le niveau 0 : les capacités sont rapportées au plus rapide en usage, les niveaux rapides et le rapport entre niveaux aussi, et la coupure se fait en autant de groupes que de niveaux en usage. Un processus tenu hors du niveau 0 par un masque n'a ainsi ni F = 0 ni rapport faux | §3.3, §3.25 |
| 4 | `t3dd_topology` dépend aussi de `t3dd_math` (couche 0), seul chemin des fonctions transcendantes (`core.md` §3.12) : le logarithme du rapport entre niveaux | §3.1, §10 |
| 5 | une relecture qui échoue garde la dernière topologie lue (`topology()` la rend toujours, et la lecture réussie suivante ne dit « changé » que si elle diffère) | §3.3 |
| 6 | sous Linux, sans cache partagé annoncé mais avec plusieurs nœuds mémoire, un domaine par nœud, comme sous Windows | §3.23 |
