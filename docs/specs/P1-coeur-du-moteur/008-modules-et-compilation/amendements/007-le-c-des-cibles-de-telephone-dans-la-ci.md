# Le C des cibles de téléphone dans la CI

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 7 de cette spec.

Ce que le second tour de relecture de `core-L4` a trouvé (`core.md` amendement [`010-le-second-tour-de-relecture-de-core-l4`](../001-socle-du-moteur-et-reglages/amendements/010-le-second-tour-de-relecture-de-core-l4.md), point 3).

1. **Le C des cibles de téléphone.** `t3dd_collections`, crate du socle, dépend maintenant de `t3dd_alloc`, donc de mimalloc, dont le script de build compile du C. L'étape `mobile-targets` compile le socle pour iOS et Android sur le runner macOS. Pour iOS, le kit d'Apple suffit ; pour Android, aucun compilateur n'est réglé. Le job `targets` de la CI pose donc `CC_aarch64_linux_android` et `AR_aarch64_linux_android` sur le clang et l'archiveur du kit Android déjà présents sur le runner, en lisant leur chemin au lancement, sans chemin écrit en dur. Sur une machine sans kit Android, `tools/check.sh mobile-targets` le dit et nomme les deux variables, au lieu d'échouer au milieu d'un script de build. Les commentaires qui disaient « aucun script de build ne compile de C » (`ci.yml`, `xtask/src/features.rs`) sont corrigés. La prochaine passe LT le fait, avant la fin de P1 et la CI de sa porte.
