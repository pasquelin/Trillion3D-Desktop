# reglages — décision 2
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Décision 2 (2026-11-19, validé par DEC-227)**, relevé par le lot `core-L0b`
en écrivant `[workspace.dependencies]` : le §3.11 disait `winnow` « épinglée dans
`[workspace.dependencies]` ». Aucune crate du moteur ne nomme `winnow` ; une clé qu'aucune crate
ne prend serait refusée par le contrôle des entrées citées (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.2). `winnow` est
donc **tenue par `Cargo.lock`** : une seule version dans l'arbre, celle que tire `toml_parser`
1.1.5, elle-même épinglée (`=1.1.5`) avec `toml_writer` (`=1.2.0`) sur les versions que tire
`toml_edit`. Le contrat commun avec `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ne change pas de sens : même analyseur de base, mêmes
versions, montées ensemble (§3.11, point 4 des accords). La clé `syn` du workspace garde le jeu
d'options d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `visit`, que demande `dev.hardcoded.check` (§10), s'ajoute à la reprise de
la clé par la crate qui parcourt un arbre de syntaxe (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](../008-modules-et-compilation/amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md)).

