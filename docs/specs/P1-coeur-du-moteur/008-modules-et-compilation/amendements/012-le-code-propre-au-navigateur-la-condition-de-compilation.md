# Le code propre au navigateur : la condition de compilation

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 12 de cette spec.

Ce que le lot `web-target` des crates centrales a trouvé : le code propre au navigateur se met sous `cfg(all(target_arch = "wasm32", target_os = "unknown"))`, la condition que `core.md` donne déjà pour `MonotonicClock`, et non sous `cfg(target_family = "wasm")`, qui couvrirait aussi WASI, où l'horloge et les fichiers du système existent (`core.md` amendement [`020-le-lot-web-target-des-crates-centrales`](../001-socle-du-moteur-et-reglages/amendements/020-le-lot-web-target-des-crates-centrales.md)). Le §15.18 et le commentaire de `tools/clippy-web/clippy.toml` le disent ainsi ; le commentaire est corrigé par le lot `web-target`.
