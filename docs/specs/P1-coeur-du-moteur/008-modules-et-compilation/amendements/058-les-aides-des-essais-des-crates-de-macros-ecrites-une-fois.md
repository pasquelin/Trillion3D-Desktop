# Les aides des essais des crates de macros, écrites une fois dans `t3dd_macro_support`

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 58 de cette spec.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **L'option `test-support` de `t3dd_macro_support`** (neuve, `test-support = []`, n'allume rien) et son module **`test_support`** (neuf, public, sous `cfg(any(test, all(feature = "test-support", debug_assertions)))`, la forme de la règle des aides d'essai partagées entre crates ; la ligne `*/test-support` de `tools/hors-livre.tsv` la couvre déjà) : `compact(text)` (le texte sans ses espaces), `holds(text, part)` (la présence d'une partie, espaces à part, l'échec disant les deux) et `written_by(derive, input)` (le code qu'une dérivation écrit, en texte, l'échec nommant le type). Les crates `t3dd_reflect_macros`, `t3dd_settings_macros` et `t3dd_command_macros` déclarent `t3dd_macro_support` en dépendance d'essai avec cette option. | `crates/t3dd_macro_support/{Cargo.toml,src/lib.rs,src/test_support.rs}`, `crates/t3dd_{reflect,settings,command}_macros/Cargo.toml` |
| 2 | **Les copies retirées** : `compact` et `holds` de `t3dd_command_macros/src/set/tests.rs` et de `t3dd_settings_macros/src/expand/tests.rs` ; `written` de `t3dd_settings_macros/src/expand/tests.rs` (et son sous-module `tests/key_in_name.rs`) et de `t3dd_reflect_macros/src/expand/tests.rs`, dont les appels deviennent `written_by(derive, …)`. **Gardé** : le `holds` de `t3dd_reflect_macros`, qui cherche la partie telle quelle, espaces compris : une autre règle, pas une copie. | les fichiers nommés |
| 3 | **Coût** : aucun ; rien dans le livré, aucune macro ne change ce qu'elle écrit. | — |

**État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs (des aides d'essai écrites une fois) ; l'implémenteur n'avait pas d'outil de recherche sur internet, et il n'y avait rien à y chercher.
