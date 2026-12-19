# Ce que le code de LT2 écrit en plus : tests de la série, format v2, temps limite

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 5 de cette spec.

Ce que le lot `core-LT2` et son premier tour de relecture ont trouvé.

1. **Tests de la série (§15.5).** Ils vivent dans `xtask/src/build_time/series.rs`, sous `cfg(unix)`, et non dans `xtask/tests/series/`. Un test d'intégration ne peut que lancer le binaire : il prendrait le vrai verrou de la machine et gênerait les bancs et les autres arbres de travail. Le faux `cargo` est un petit script écrit par le test.
2. **Format `t3dd.build-time.v2`.** Il gagne `toolchain.linker_program`, sans lequel on ne sait pas quel programme a lié quand sa version ne se lit pas. La source de l'éditeur de liens lit aussi `CARGO_BUILD_RUSTFLAGS`, `CARGO_TARGET_<T>_RUSTFLAGS` et la cible de `--target`. Sous Windows, elle découpe la ligne selon les règles de citation de Windows.
3. **Réglages d'un lancement.** Le contexte d'un banc porte les réglages en vigueur (`Context::settings`), et chaque réglage porte son défaut, écrit une fois. Les bancs `prep-ordonnanceur` et `prep-memoire` les lisent au lieu de valeurs en dur. Les fiches des bancs renvoient à `bench_runner::SETTINGS` et à la règle `auto`.
4. **Fichiers hors de la liste du lot.** `xtask/src/process.rs` reçoit `shell_words` et `repository_root`. `crate_graph/maintainer_rules.rs` reçoit l'exclusion des licences (§15.12). Les fiches des bancs qui citaient des tests retirés ou 400 % en dur sont corrigées. `bench/README.md` et `docs/regles/04-stack-imposee.md` ne citent plus `measure.sh`.
5. **Ordre des clés.** Le `serde_json` du workspace garde l'ordre d'insertion. Les cartes `environment` et `recorded` sont donc triées avant d'être écrites, pour qu'un résultat ne dépende pas du shell.
6. **Niveaux de cœurs.** Sous Linux, ils se lisent d'abord par le type de cœur quand le système le donne (`cpu_core`, `cpu_atom`). Sinon, par paliers de fréquence maximale proches, pour que les cœurs préférés ne coupent pas un niveau en deux (`SAME_LEVEL_PERCENT`, 10 %, une constante de la règle de détection ; `dev.bench.load_limit_percent` remplace toute la règle quand il est posé). Un cœur hors ligne est ignoré. Sous Windows, les niveaux ne sont pas lus : la machine compte pour un seul niveau (100 %).
7. **Refus de la série.** Tout refus d'argument tombe à l'étape 1, avant le verrou et l'attente du calme : sortie 2, sans fichier écrit. C'est aussi le cas d'une variable `T3DD_BENCH_*` posée, en nommant l'option qui la remplace, et d'une graine `clone:` qui contient le dossier de mesure ou qui est dedans.
8. **Temps limite d'un essai.** Le build reste dans le groupe de processus de la série, pour que Ctrl-C l'atteigne. Au temps limite, l'arbre des processus fils est arrêté.
9. **Étape `bench`.** Un membre d'un workspace de banc n'est vérifié qu'une fois, par sa racine.
