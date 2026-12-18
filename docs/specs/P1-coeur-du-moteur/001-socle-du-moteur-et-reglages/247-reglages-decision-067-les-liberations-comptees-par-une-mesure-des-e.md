# reglages — amendement 67
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 67, « Les libérations comptées par une mesure des essais, écrites une fois »** — **validé par le mainteneur le 2026-12-16 (questionnaire).** (2026-12-15 ; écrit par l'implémenteur de `lot/doublons-54-aides-d-essai-3`, parti de `develop` à `969a2056a`, pour la chasse aux doublons (le recompte du 2026-12-15, § 6, le calcul des libérations seulement) ; numéro vérifié libre le 2026-12-15 sur `develop` (65 le plus haut ; 66 tenu par le lot 57, 68 par le lot 53, d'après la session qui conduit), sur toutes les branches locales et dans les fichiers des arbres de `git worktree list` ; jumeaux : `core.md` amendement 104, `frame.md` amendement 60 ; **aucune promesse retirée** (DEC-264), aucun réglage, aucune commande, aucun code d'erreur, aucune dépendance neuve, aucun `unsafe` ; **rien dans le livré**). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`t3dd_settings::test_support::frees_counted(count_total: u64, count_current: i64) -> i64`** (neuve, `#[must_use]`, sous les deux barrières) : les libérations qu'une mesure des allocations a comptées, les allocations faites moins celles encore tenues ; un compte au-delà de ce que tient un `i64` sature, et la soustraction aussi (`saturating_sub`) : la forme d'avant (`i64::try_from(total).unwrap_or(i64::MAX) - current`) pouvait déborder, et paniquer dans un essai, si une mesure rendait plus qu'elle ne prenait au-delà de `i64::MAX`. Elle prend les deux nombres, pas la mesure : le compteur d'allocations n'est qu'une dépendance d'essai de la crate, que l'option `test-support` ne voit pas. | `crates/t3dd_settings/src/test_support.rs` |
| 2 | **Les sites repris** (5) : `tests/derive_settings.rs`, `tests/registry/{kit,writes}.rs`, et les deux de `tests/registry/allocation.rs` qui l'écrivaient en `i128` (`i128::from(total) - i128::from(current)`, comparé à zéro : le même résultat). | les fichiers nommés |
| 3 | **Gardés** : les deux sites de `src/containers.rs` (lignes 440 et 606), un fichier du lot `doublons-53`, à reprendre par `frees_counted` après lui. | — |
| 4 | **Coût** : aucun ; rien dans le livré. | §6 |

**État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs (une soustraction écrite une fois) ; l'implémenteur n'avait pas d'outil de recherche sur internet, et il n'y avait rien à y chercher.
