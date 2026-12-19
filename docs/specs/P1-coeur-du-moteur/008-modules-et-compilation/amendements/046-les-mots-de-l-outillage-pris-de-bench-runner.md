# Les mots de l'outillage pris de `bench_runner`

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 46 de cette spec.

1. **`bench_runner::{MMIX_MULTIPLIER, MMIX_INCREMENT, BYTE_ORDER_MARK, BENCH_FOLDER}`** deviennent publics. Le banc `prep-ordonnanceur` prend les deux constantes MMIX pour sa boucle entière ; `t3dd_topology` garde la sienne (une crate du moteur ne lie pas les bancs).
2. **Le contrôle de conformité** (`tools/conformity`) prend `bench_runner::{EXIT_FAILED, EXIT_USAGE, EXIT_REFUSED}` (comme `xtask`), `bench_runner::BYTE_ORDER_MARK` et `bench_runner::BENCH_FOLDER`, sans le réexporter : `conformity_check::layout::BENCH_FOLDER` est retiré (sa copie du texte comprise), et `xtask`, qui dépend de `bench_runner`, le prend de là (`bench_run.rs`, `bench_projects.rs`) ; `xtask` prend `conformity_check::layout::RUST_EXTENSION` dans `bench_projects.rs`.
3. **Ce qui reste** : `LINE_COMMENT` du contrôle (`//` d'un shader) et de `xtask` (`//` du Rust) disent deux langages, gardés ; les noms de fichiers de Cargo et de `t3dd_project` (`Cargo.toml`, `target`…) attendent le lot qui tient `t3dd_project`.
4. **Coût** : aucun.
5. **État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs.
