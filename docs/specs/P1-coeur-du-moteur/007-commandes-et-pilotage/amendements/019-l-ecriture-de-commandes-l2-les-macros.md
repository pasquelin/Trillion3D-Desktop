# L'écriture de `commandes-L2` (les macros)

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 19 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que l'écriture de `commandes-L2` (macros) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | précise le amendement [`003-ce-que-commandes-l1-a-precise`](003-ce-que-commandes-l1-a-precise.md) points 1 et 12 : `commandes-L2` possède aussi, dans `t3dd_command`, la ligne `t3dd_command_macros` du manifeste et de `public-deps`, la ligne de réexportation des macros et `#[cfg(doctest)] mod derive_refusals;` de `lib.rs`, `src/derive_refusals.rs`, `tests/derive_commands.rs` (les tests de la macro vivent là : le graphe refuse un cycle, comme pour `t3dd_settings`), `extern crate self as t3dd_command;` et `src/commands.rs` (les commandes du socle réécrites par les macros) | §14 |
| 2 | précise le amendement [`002-les-macros-de-t3dd-command-macros-reexportees-par-t3dd`](002-les-macros-de-t3dd-command-macros-reexportees-par-t3dd.md) : le code produit ne nomme que `::t3dd_command` ; ce dont il a besoin dans `t3dd_reflect` et `t3dd_base` passe par un module caché de `t3dd_command` (`#[doc(hidden)] pub mod __macro_support`) : une crate qui déclare des commandes ne dépend que de `t3dd_command` | §4 |
| 3 | formes retenues : un gestionnaire prend ses arguments par `&` (par valeur s'ils sont `Copy`) ; il rend son résultat (« fait ») ou l'écrit sur place et rend « rien à faire » ou « en attente » (un travail de fond prend toujours cette forme) ; `errors(...)` prend les chemins des codes `error_code!` ; le résumé est le premier paragraphe du `///` ; le plan d'une commande `x` est `x_plan` ; un sujet s'écrit `#[event_topic(name = "…")] pub type X = Charge;` ; une action de jeu écrit `alloc_free` ; le type d'une commande a la visibilité de sa fonction ; un plan est permis sur une commande `observe` | §3.2, §4 |
| 4 | `SystemSendable` n'est écrit que pour ce que `run_sent` joue : une commande `control` de portée `track` et une action de jeu | §4 |
| 5 | un chemin dans les arguments d'une action de jeu est refusé à la compilation sur les champs et variantes du premier niveau, plus profond par le registre à l'inscription (L1) | §3.2 |
| 6 | le type qui nomme une commande est `<Fonction>Command` (`SessionInfoCommand`) : le nom de la fonction seul tomberait sur ses types de résultat | §4 |
