# ecs — amendement 74
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 74, « Les commandes du monde nommées par leur déclaration »** — **validé par le mainteneur le 2026-12-16 (questionnaire).** (2026-12-15 ; écrit par l'implémenteur de `lot/doublons-53-noms-de-commandes`, parti de `develop` à `969a2056a`, pour la chasse aux doublons ; le mainteneur est absent (DEC-090) ; numéro vérifié libre le 2026-12-15 sur `develop`, sur toutes les branches locales et dans tous les arbres de travail ; note jumelle de `commandes.md` amendement 107, qui porte le détail et l'état de l'art (DEC-313) ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur ni commande neufs, aucun `unsafe`, aucune dépendance neuve ; **aucun texte écrit ne change**). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`t3dd_ecs::commands::*Command`** (neufs, publics, tous les marqueurs du monde : l'ensemble marqué `#[command_set(markers)]`, `commandes.md` amendement 107 point 9, ses fonctions privées, ré-exporté une fois) : les marqueurs que prennent les conseils des refus du monde (`reach.rs`, `observe.rs`, dont le texte qui nomme `entity.set_parent`, par `joined_text!`, mêmes octets) et les essais (`tests/l8_commands/*.rs`) ; `frame.track.list` et `module.list`, déclarés au-dessus, viennent de `t3dd_command::grammar::cited_below`, `task.graph.list` de `t3dd_tasks::GraphListCommand` | `crates/t3dd_ecs/src/commands/{mod,declared,reach,observe,write}.rs` |
| 2 | **Coût** : aucun | — |
