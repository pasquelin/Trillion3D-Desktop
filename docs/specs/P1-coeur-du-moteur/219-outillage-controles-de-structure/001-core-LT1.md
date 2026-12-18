# 219 — `core-LT1`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : contrôles de §3.6 (dont le programme serveur, DEC-136, server_graph_refuses_client_module)

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/027-lots-suite-passes-de-lt-core-md-14-worksp.md`

- `core-LT1`
- contrôles de §3.6 (dont le programme serveur, DEC-136, `server_graph_refuses_client_module`), features propres à une plateforme (DEC-117), `instrumentation-on-demand` ; seconde passe (`workspace.md` §15.17) : puits de la plateforme réservé, compteurs à domaine, `cargo check` du socle pour iOS et Android, contrôle `needs` ; **troisième passe** : crates de mécanique avec manifeste de module, crates d'effets jamais sur un serveur, crates de l'éditeur jamais dans un jeu, étape `web-target` (compilation pour `wasm32-unknown-unknown` et analyse statique par clippy, `disallowed_methods`), contrôle `toolchain-isolation` (`workspace.md` §15.18) ; **amendement 2 de `workspace.md`** : `tools/clippy-web/clippy.toml` dans ses fichiers ; la forme de passage `cargo xtask target-check socle\
- web`, que `core-LT3` remplace par la commande enregistrée `dev.target.check` ; sa fusion attend le retrait de `joltc-sys` et `kira` par `core-L0b`
- `core.md` et `workspace.md` validés ; `core-L0` ; `core-L0b` (retrait de `joltc-sys` et `kira`, amendement 2 de `workspace.md`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
