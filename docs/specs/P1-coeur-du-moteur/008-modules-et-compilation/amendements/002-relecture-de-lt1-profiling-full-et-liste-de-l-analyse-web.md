# Relecture de LT1 : `profiling-full` et liste de l'analyse web

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 2 de cette spec.

Trouvé par la relecture complète de `core-LT1` : (1) l'étape `profiling-full` prend `--features p0-profilage/instrumentation`, sans quoi le test de l'échange avec le profileur en mode complet ne tournait plus nulle part (§15.9, table des étapes) ; (2) la liste de l'analyse web (`tools/clippy-web`) ajoute `std::thread::scope`, `Instant::elapsed`, `SystemTime::elapsed`, `std::env::temp_dir`, `std::env::current_dir`, `std::process::Command` et `std::net::*`, qui paniquent ou échouent dans le navigateur (§15.18).
