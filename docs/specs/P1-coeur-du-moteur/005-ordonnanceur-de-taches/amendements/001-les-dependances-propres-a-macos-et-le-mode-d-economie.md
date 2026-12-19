# Les dépendances propres à macOS et le mode d'économie d'énergie

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 1 de cette spec.

**Précision (2026-11-19, validé par DEC-227)** (DEC-148). Le §3.1 et le §10
réservaient `objc2`, `objc2-foundation` et `sysctl` à macOS, alors que le §3 lit `NSProcessInfo`
(mode d'économie d'énergie, état thermique) sous macOS, iOS et iPadOS dès P1 (§3.23 point 5, tableau des
niveaux thermiques ; point 10, lignes « énergie et chaleur » et « niveaux de cœurs ») et les
clés `hw.perflevel*` sous iOS et iPadOS. Ce qui change :

- `objc2` et `objc2-foundation` passent sous `cfg(target_vendor = "apple")` : les deux crates
  sont construites pour toutes les cibles d'Apple (cibles de documentation d'`objc2-foundation`
  0.3.2 : macOS, iOS, tvOS, watchOS, Mac Catalyst, visionOS), et `NSProcessInfo.thermalState`,
  `isLowPowerModeEnabled` et `NSThread.qualityOfService` n'y portent aucune condition de
  plateforme (source de `objc2-foundation` 0.3.2, `src/generated/NSProcessInfo.rs`, lue le
  2026-11-19) ;
- `sysctl` passe sous `cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos",
  target_os = "visionos"))`, les systèmes d'Apple que la crate porte (README et `src/lib.rs` de
  `sysctl` 0.7.1) ; pas sous `target_vendor = "apple"`, qui prendrait watchOS, où la crate ne
  construit pas son interface ; même forme que `core.md` §10 (amendement 2) ;
- le §3.1 et la ligne « topologie » du §10 disent « systèmes d'Apple ».

Lecture sous iOS et iPadOS : conçue, non mesurée ; la CI la compile (étape `mobile-targets` de
`workspace.md`). Lots touchés : `ordonnanceur-L0` (les `[target.'cfg(…)'.dependencies]` des deux
manifestes) et `ordonnanceur-L1` (les `cfg` du code de lecture). La clé du `Cargo.toml` racine ne
change pas : elle n'a pas de cible, chaque crate choisit la sienne ; seul son commentaire
(« Apple only ») suit.
