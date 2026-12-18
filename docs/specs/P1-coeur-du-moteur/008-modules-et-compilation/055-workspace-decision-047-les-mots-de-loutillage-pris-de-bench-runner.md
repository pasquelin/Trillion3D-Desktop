# workspace — amendement 47
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

**Amendement 47, « Les mots de l'outillage pris de `bench_runner` »** — **Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en trois tours, conformité ; à confirmer par le mainteneur à son retour.** (2026-12-13 ; écrit par l'implémenteur de `lot/doublons-34-petits-livres`, partie de `develop` à `5ebe5d84a` (arbre à jour de `f1f431f85`), pour la chasse aux doublons (recompte du 2026-12-13, sujets 3, 12 et 16) ; numéro vérifié libre le 2026-12-13 sur `develop`, sur toutes les branches locales et dans tous les arbres de travail ; aucune promesse retirée (DEC-264), aucun réglage neuf, aucun code d'erreur neuf, aucune commande neuve, aucun `unsafe`, aucune dépendance neuve ; aucun code de sortie ni aucun texte ne change). Le statut et le bloc « Validation » ne changent pas.

1. **`bench_runner::{MMIX_MULTIPLIER, MMIX_INCREMENT, BYTE_ORDER_MARK, BENCH_FOLDER}`** deviennent publics. Le banc `prep-ordonnanceur` prend les deux constantes MMIX pour sa boucle entière ; `t3dd_topology` garde la sienne (une crate du moteur ne lie pas les bancs).
2. **Le contrôle de conformité** (`tools/conformity`) prend `bench_runner::{EXIT_FAILED, EXIT_USAGE, EXIT_REFUSED}` (comme `xtask`), `bench_runner::BYTE_ORDER_MARK` et `bench_runner::BENCH_FOLDER`, sans le réexporter : `conformity_check::layout::BENCH_FOLDER` est retiré (sa copie du texte comprise), et `xtask`, qui dépend de `bench_runner`, le prend de là (`bench_run.rs`, `bench_projects.rs`) ; `xtask` prend `conformity_check::layout::RUST_EXTENSION` dans `bench_projects.rs`.
3. **Ce qui reste** : `LINE_COMMENT` du contrôle (`//` d'un shader) et de `xtask` (`//` du Rust) disent deux langages, gardés ; les noms de fichiers de Cargo et de `t3dd_project` (`Cargo.toml`, `target`…) attendent le lot qui tient `t3dd_project`.
4. **Coût** : aucun.
5. **État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs.


