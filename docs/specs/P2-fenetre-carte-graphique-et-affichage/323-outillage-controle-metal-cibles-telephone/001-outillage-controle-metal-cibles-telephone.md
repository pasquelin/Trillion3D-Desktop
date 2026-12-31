# 323 — `controle-metal-cibles-telephone`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : xtask/src/features.rs, xtask/src/commands/features.rs, tools/check.sh, .github/workflows/c

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `controle-metal-cibles-telephone` (neuf, 2026-11-30 ; contrôle des specs, rapport 02 ; DEC-142)
- **Design** : `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/030-les-cibles-de-telephone-dev-target-check-apple-mobile.md), `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `011-ce-que-le-lot-controle-metal-cibles-telephone-a-code` (archive) (validés par DEC-233 après leurs conformités, `d52ebf65` et `1b1f378b`)
- **Fichiers accordés en plus de la ligne du design** : `xtask/src/features.rs`, `xtask/src/commands/features.rs`, `tools/check.sh`, `.github/workflows/ci.yml`, `docs/help/en/tools/workspace-tools.md`
- **État** : **fusionné le 2026-11-30 (`da664567`), poussé** : la sélection `apple_mobile` de `dev.target.check` compile et analyse pour `aarch64-apple-ios`, essais compris, les sept crates qui portent du code d'iPhone et d'iPad, socle compris, et une seconde passe allume les options derrière lesquelles du code d'iOS se cache ; l'étape `mobile-targets` a quatre parties indépendantes (`socle`, `socle-test`, `apple_mobile`, `apple_mobile-test`), chacune lancée quoi que donnent les autres, celles qui échouent nommées ; quatre tours de relecture complète (le dernier propre), conformité finale, contrôle complet sur `6267051e` : les 17 étapes passées. **Écart daté, resté ouvert** : sur une machine sans le kit Android et tant que `mimalloc` ne compile pas pour iOS (R-33), l'étape `mobile-targets` est rouge pour `socle`, `socle-test` et `apple_mobile`, verte pour `apple_mobile-test` (constaté le 2026-11-30 sur `6267051e`) ; le rouge de `mimalloc` sera levé par `alloc-option-par-cible` (`005-table-des-lots.md`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
