# Les commandes `task.*` nommées par leur déclaration

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 79 de cette spec.

**Précision, « Les commandes `task.*` nommées par leur déclaration »** — **validé par le mainteneur le 2026-12-16 (questionnaire).** (2026-12-15 ; le mainteneur est absent (DEC-090) ; note jumelle de `commandes.md` amendement [`101-le-nom-d-une-commande-ecrit-une-fois-dans-sa-declaration`](../../007-commandes-et-pilotage/amendements/101-le-nom-d-une-commande-ecrit-une-fois-dans-sa-declaration.md), qui porte le détail et l'état de l'art (DEC-313) ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur ni commande neufs, aucun `unsafe`, aucune dépendance neuve ; **aucun texte écrit ne change**). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`t3dd_tasks::*Command`** (neufs, publics, tous les marqueurs de `task.*` : l'ensemble marqué `#[command_set(markers)]`, `commandes.md` amendement [`101-le-nom-d-une-commande-ecrit-une-fois-dans-sa-declaration`](../../007-commandes-et-pilotage/amendements/101-le-nom-d-une-commande-ecrit-une-fois-dans-sa-declaration.md) point 9, ses fonctions privées, ré-exporté une fois, `pub use commands::markers::*;`) : leur nom (`NAME`) et leur référence (`REF`), que prennent les conseils de `t3dd_ecs` et de `t3dd_frame` (`task.graph.list`, `task.thread.list`), le conseil et le texte d'un graphe inconnu (`diagnostics.rs`), la ligne du journal d'une classe refusée (`participant/mod.rs`, par `joined_text!`, mêmes octets) et les essais | `crates/t3dd_tasks/src/{lib.rs,commands.rs,commands/declared.rs,diagnostics.rs,participant/mod.rs}` |
| 2 | **Coût** : aucun | — |
