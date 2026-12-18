# La conformité de `commandes-L2`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 22 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que la conformité de `commandes-L2` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | complète le amendement [`019-l-ecriture-de-commandes-l2-les-macros`](019-l-ecriture-de-commandes-l2-les-macros.md) point 1 : pour les amendement [`019-l-ecriture-de-commandes-l2-les-macros`](019-l-ecriture-de-commandes-l2-les-macros.md) et amendement [`020-la-relecture-de-commandes-l2-premier-tour`](020-la-relecture-de-commandes-l2-premier-tour.md), `commandes-L2` touche aussi, dans `t3dd_command`, `src/grammar.rs`, `src/registry.rs`, `src/batch.rs`, `src/scripts.rs`, `src/tests/lot.rs`, et dans `src/lib.rs` le module `__macro_support` et l'en-tête ; pour la conformité (types du socle passés à la macro, phase d'un geste, messages), aussi `src/decl.rs`, `src/schema.rs`, `src/tests/mod.rs`, `src/gate.rs`, `src/codes.rs` et `src/boundary.rs` ; `src/reflected.rs` disparaît | §14 |
| 2 | l'argument `phase` d'une commande « geste » est un choix dont les variantes sont exactement `begin`, `update`, `end`, dans cet ordre : vérifié par une `const fn` de `grammar` que la macro appelle et que `check_decl` refait à l'inscription ; le nom du champ est écrit une fois, dans `grammar` | §3.18.6 |
| 3 | formes que la macro accepte ou refuse, consignées : une commande `observe` peut prendre `&mut ObserveCtx<'_>` ; `untrusted` et `trusted` sont refusés sur des arguments ; une commande `control` qui tourne en fond n'est pas `SystemSendable` ; le static d'un sujet porte le nom de son alias en majuscules ; `#[command_set]` sans `module` est réservé au socle et à l'outil ; `__macro_support` ré-exporte toute la réflexion (`pub use t3dd_reflect::*`) | §3.2 |
