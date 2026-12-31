# 219 — `core-LT1`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : contrôles de §3.6 (dont le programme serveur, DEC-136, server_graph_refuses_client_module)

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- `core-LT1`
- contrôles de §3.6 (dont le programme serveur, DEC-136, `server_graph_refuses_client_module`), features propres à une plateforme (DEC-117), `instrumentation-on-demand` ; seconde passe (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.17) : puits de la plateforme réservé, compteurs à domaine, `cargo check` du socle pour iOS et Android, contrôle `needs` ; **troisième passe** : crates de mécanique avec manifeste de module, crates d'effets jamais sur un serveur, crates de l'éditeur jamais dans un jeu, étape `web-target` (compilation pour `wasm32-unknown-unknown` et analyse statique par clippy, `disallowed_methods`), contrôle `toolchain-isolation` (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18) ; **`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](../008-modules-et-compilation/amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md)** : `tools/clippy-web/clippy.toml` dans ses fichiers ; la forme de passage `cargo xtask target-check socle\
- web`, que `core-LT3` remplace par la commande enregistrée `dev.target.check` ; sa fusion attend le retrait de `joltc-sys` et `kira` par `core-L0b`
- `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` validés ; `core-L0` ; `core-L0b` (retrait de `joltc-sys` et `kira`, `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](../008-modules-et-compilation/amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md))

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
