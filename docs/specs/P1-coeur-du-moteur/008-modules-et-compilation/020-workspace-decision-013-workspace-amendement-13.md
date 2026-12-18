# workspace — amendement 13
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

### Amendement 13 (2026-11-23, validé par DEC-233)

Ce que le lot `web-target` des crates centrales a trouvé : le code propre au navigateur se met sous `cfg(all(target_arch = "wasm32", target_os = "unknown"))`, la condition que `core.md` donne déjà pour `MonotonicClock`, et non sous `cfg(target_family = "wasm")`, qui couvrirait aussi WASI, où l'horloge et les fichiers du système existent (`core.md` amendement 21). Le §15.18 et le commentaire de `tools/clippy-web/clippy.toml` le disent ainsi ; le commentaire est corrigé par le lot `web-target`.


