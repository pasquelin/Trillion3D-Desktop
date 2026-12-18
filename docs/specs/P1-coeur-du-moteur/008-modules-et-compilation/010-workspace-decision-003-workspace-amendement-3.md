# workspace — amendement 3
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

### Amendement 3 (2026-11-20, validé par DEC-229)

Trouvé par la relecture complète de `core-LT1` : (1) l'étape `profiling-full` prend `--features p0-profilage/instrumentation`, sans quoi le test de l'échange avec le profileur en mode complet ne tournait plus nulle part (§15.9, table des étapes) ; (2) la liste de l'analyse web (`tools/clippy-web`) ajoute `std::thread::scope`, `Instant::elapsed`, `SystemTime::elapsed`, `std::env::temp_dir`, `std::env::current_dir`, `std::process::Command` et `std::net::*`, qui paniquent ou échouent dans le navigateur (§15.18).

