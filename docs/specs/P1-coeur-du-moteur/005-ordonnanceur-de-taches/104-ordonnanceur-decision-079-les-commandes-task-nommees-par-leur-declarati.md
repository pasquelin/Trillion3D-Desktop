# ordonnanceur — amendement 79
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md) · [amendements](../../P1/005-core-taches-threads/README.md)

**Amendement 79, « Les commandes `task.*` nommées par leur déclaration »** — **validé par le mainteneur le 2026-12-16 (questionnaire).** (2026-12-15 ; écrit par l'implémenteur de `lot/doublons-53-noms-de-commandes`, parti de `develop` à `969a2056a`, pour la chasse aux doublons ; le mainteneur est absent (DEC-090) ; numéro vérifié libre le 2026-12-15 sur `develop`, sur toutes les branches locales et dans tous les arbres de travail ; note jumelle de `commandes.md` amendement 107, qui porte le détail et l'état de l'art (DEC-313) ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur ni commande neufs, aucun `unsafe`, aucune dépendance neuve ; **aucun texte écrit ne change**). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`t3dd_tasks::*Command`** (neufs, publics, tous les marqueurs de `task.*` : l'ensemble marqué `#[command_set(markers)]`, `commandes.md` amendement 107 point 9, ses fonctions privées, ré-exporté une fois, `pub use commands::markers::*;`) : leur nom (`NAME`) et leur référence (`REF`), que prennent les conseils de `t3dd_ecs` et de `t3dd_frame` (`task.graph.list`, `task.thread.list`), le conseil et le texte d'un graphe inconnu (`diagnostics.rs`), la ligne du journal d'une classe refusée (`participant/mod.rs`, par `joined_text!`, mêmes octets) et les essais | `crates/t3dd_tasks/src/{lib.rs,commands.rs,commands/declared.rs,diagnostics.rs,participant/mod.rs}` |
| 2 | **Coût** : aucun | — |
