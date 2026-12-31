# Trillion3D Desktop

Un moteur de jeu natif et son éditeur, écrits en Rust. Les shaders s'écrivent en Slang ou en Rust.

Le moteur vise quatre choses : beaucoup d'images par seconde, des images régulières, une faible
latence et une belle image. Chaque but a un critère chiffré et une mesure rejouable :
[`docs/regles/05-criteres-chiffres.md`](docs/regles/05-criteres-chiffres.md).

Le même moteur vise Windows, Linux, macOS, les mobiles et les consoles. L'export vers le web
passe par Trillion3D, le moteur web du même auteur.

## État

**Le moteur est en construction. Il ne permet pas encore de faire un jeu.**

- Le dépôt contient 88 crates sous `crates/`. 33 d'entre elles sont encore vides : elles attendent
  leur chantier.
- Le cœur existe : mémoire, ordonnanceur de tâches, entités et composants, boucle d'image,
  commandes, réglages.
- La fenêtre, la carte graphique, le graphe de rendu, une première scène en 3D et un premier
  éditeur sont en cours.
- Les mesures sont faites sur un Mac (Metal). Les chemins des autres plateformes sont écrits ou
  prévus, et pas encore mesurés.
- Ce qui reste à faire, dans l'ordre :
  [`docs/specs/A-FAIRE-DANS-L-ORDRE.md`](docs/specs/A-FAIRE-DANS-L-ORDRE.md).

## Quatre règles

1. **Spécifier, concevoir, puis coder.** Une spec, un design validé, le code, les mesures, un rapport.
2. **Éviter les défauts connus.** Chaque design répond à la liste des défauts à éviter (D1 à D16), avec une
   vérification.
3. **Tout est pilotable.** Chaque action se lance depuis un terminal, par MCP et par UTCP.
4. **Tout est réglable.** Une valeur a un défaut, et elle se modifie.

Tout s'écrit en Rust, y compris les jeux. Seuls les shaders peuvent s'écrire en Slang.

## Construire et essayer

Installe Rust avec `rustup`. Le fichier `rust-toolchain.toml` choisit la version du compilateur.

```
cargo build                      # le moteur et l'éditeur
cargo run -p p3-premiere-scene   # la première scène en 3D
tools/check.sh                   # les contrôles du dépôt
tools/check.sh --help            # la liste des contrôles
```

| Exemple | Ce qu'il montre |
|---------|-----------------|
| `p0-profilage` | une boucle d'images suivie dans le profileur Tracy |
| `p1-settings-host` | les réglages servis par MCP, sans fenêtre |
| `p1-simulation` | un jeu sans fenêtre, conduit par des commandes |
| `p2-fenetre` | une fenêtre du moteur, conduite par des commandes |
| `p2-image-d-essai` | la première image, dans une fenêtre ou dans un fichier PNG |
| `p3-premiere-scene` | un sol et des formes simples, vus par une caméra qui tourne |

## Où lire la suite

| Tu veux… | Lis |
|----------|-----|
| utiliser ce qui existe | [`docs/help/en/`](docs/help/en/README.md) (en anglais) |
| comprendre le but | [`docs/regles/00-brief.md`](docs/regles/00-brief.md) |
| voir le plan | [`docs/regles/15-plan-d-action.md`](docs/regles/15-plan-d-action.md) |
| voir le découpage en crates | [`docs/regles/16-decoupage-en-crates.md`](docs/regles/16-decoupage-en-crates.md) |
| contribuer, ou conduire un agent | [`AGENTS.md`](AGENTS.md) |
| trouver un document | [`docs/README.md`](docs/README.md) |

## Dossiers

```
crates/      le moteur et l'éditeur
examples/    un exemple exécutable par étape
bench/       les bancs de mesure et leurs résultats
tools/       les contrôles du dépôt
xtask/       les commandes de l'outillage
docs/        l'aide, les règles, les specs
```

## Licence

Aucune licence n'est encore choisie. Sans licence, tous les droits restent à l'auteur.
