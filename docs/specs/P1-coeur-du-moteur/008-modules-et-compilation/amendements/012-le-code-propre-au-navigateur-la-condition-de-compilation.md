# Le code propre au navigateur : la condition de compilation

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · texte n° 12 de cette spec.

Ce que le lot `web-target` des crates centrales a trouvé : le code propre au navigateur se met sous `cfg(all(target_arch = "wasm32", target_os = "unknown"))`, la condition que `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` donne déjà pour `MonotonicClock`, et non sous `cfg(target_family = "wasm")`, qui couvrirait aussi WASI, où l'horloge et les fichiers du système existent (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `020-le-lot-web-target-des-crates-centrales` (archive)). Le §15.18 et le commentaire de `tools/clippy-web/clippy.toml` le disent ainsi ; le commentaire est corrigé par le lot `web-target`.
