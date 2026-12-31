# Les cibles de téléphone : la liste des crates ne se recopie plus

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · texte n° 35 de cette spec.

1. **La liste ne se recopie plus.** L'amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](030-les-cibles-de-telephone-dev-target-check-apple-mobile.md) point 1 dit « sept crates aujourd'hui » et
   les nomme : cette liste est périmée (la crate-frontière `t3dd_apple_pressure_signal`, de
   `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `045-la-pression-des-systemes-d-apple-sans-allocation-le-signal` (archive), y entre, et d'autres l'avaient précédée). Son énumération des
   options, « aujourd'hui `t3dd_profiling` avec `instrumentation` », reste exacte (point 2). Les crates et leurs options sont celles de la constante `APPLE_MOBILE_CRATES`
   de `xtask/src/features.rs`, que l'essai de la garde tient exactes (amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](030-les-cibles-de-telephone-dev-target-check-apple-mobile.md) point 3).
   Le manuel (`docs/help/en/tools/workspace-tools.md`, la sélection `apple_mobile`) renvoie de même à
   la liste.
2. **L'option `test-support` sous `any(test, …)` ne garde rien.** L'amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](030-les-cibles-de-telephone-dev-target-check-apple-mobile.md) point 3 (c) refuse un
   fichier marqué dont le module est déclaré derrière une option que la liste n'allume pas ;
   une option dans un `not(…)` en est déjà exemptée. Est exemptée de même l'option `test-support`, et elle
   seule, écrite, à toute profondeur, dans un `any(…)` dont l'un des opérandes propres est `test`
   (`any(test, all(feature = "test-support", debug_assertions))`, la condition des aides des
   essais d'une crate, règle de `docs/regles/07-conventions-rust.md`) : la première passe
   compile toutes les cibles (`--all-targets`), essais compris, donc ce code est déjà compilé
   pour la cible, et aucune bibliothèque livrée ne le contient. Toute autre option au même
   endroit garde son module et se demande : dans une bibliothèque, sans les essais, aucune autre
   passe ne compile le code qu'elle ouvre. Une option seule, ou sous `all(test, …)`, ou dans
   un `any(…)` dont aucun opérande propre n'est exactement `test`, garde toujours son module
   et se demande. Limite : un code sous `test-support` n'est compilé pour iOS que sous sa
   forme où `test` est vrai, avec les essais, jamais dans une bibliothèque où l'option est
   allumée. La liste n'a donc pas à allumer une option pour la seule garde (une entrée
   `test-support` de `t3dd_alloc`, essayée dans ce lot, a été retirée) : elle ajouterait à
   chaque `mobile-targets` une vérification et une analyse qui ne compilent rien de neuf, et
   `failed_options` la nommerait à tort quand la seconde passe échoue. Le compte des faux refus
   du amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](030-les-cibles-de-telephone-dev-target-check-apple-mobile.md) (points 3 et 9) passe ainsi à un seul,
   `any(target_os = "ios", feature = "x")`, écrit au manuel, avec la limite ci-dessus en plus.
3. **Essais** : `the_apple_mobile_guard_reads_the_options_of_a_module` (`xtask/src/features.rs`)
   gagne trois crates : une option sous `any(test, all(feature = …))` devant un `mod`, et sous
   `any(feature = …, test)` en tête d'un fichier, ne sont pas dites quand c'est `test-support`, et
   le sont sinon ; une option sous
   `all(test, any(feature = …, tested))` l'est toujours ; une option seule l'était déjà
   (`headed`). Vu rouge sous le mutant qui retire l'exemption.
