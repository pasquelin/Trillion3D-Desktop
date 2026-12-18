# presentation — amendement 21
Index : [presentation.md](011-presentation-sommaire-et-validation.md) · [amendements](README.md)

**Amendement 21 (2026-12-08 ; écrit par l'implémenteur de `lot/E2-reglages-suivis`, d'après la conformité du lot, G1 point 6 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après trois tours de relecture complète (les dernières retouches lues par lui, DEC-243) et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/e2-reglages-suivis-conformite-2026-12-08.md`, tout versé à `5855f1c0a`) ; DEC-308)** : **précision, le nom du module.** `t3dd_input` exporte `pub const MODULE_NAME: ModuleName = ModuleName("input")`, le nom que donne son manifeste (`[package.metadata.t3dd.module]`), que l'éditeur lit pour inscrire les déclarations du module (essai `the_name_of_each_module_is_the_one_its_manifest_gives` de `t3dd_editor`). Aucune promesse retirée (DEC-264) ; se valide avec `core.md` amendement 43 et `editeur.md` amendement 9.

