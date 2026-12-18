# 368 — `statut-amende-retire`

- **Famille** : P1
- **État** : PRÊT À RELIRE
- **Ce que c'est** : retirer de l'outil de contrôle (`tools/conformity/src/sections/gate.rs` et ses essais) le statut `AMENDÉ`, que DEC-322 supprime ; DEC-087 n'a plus d'objet. Petit lot d'outillage : relecture complète, conformité, `tools/check.sh`.


## Rapport

- `tools/conformity/src/sections/gate.rs` : la porte ne lit plus la tête d'un design ; la constante `AMENDED`, la cellule `STATUS_CELL`, la fonction `is_amended_head`, le champ `amended` de `Status` et l'erreur `design-amended` sont retirés, avec la mention de DEC-087.
- La porte garde sa règle : du code dans une crate exige `- Statut : VALIDÉ` dans le bloc « Validation » de son design. Un design marqué `AMENDÉ` reçoit l'erreur `design-not-validated` : « <crate>: contains code, but <design> is not "Statut : VALIDÉ" ».
- `tools/conformity/tests/corpus/mod.rs` et `5-gate.case` : le statut d'essai `amended` écrit `AMENDÉ` dans la tête et dans le bloc ; le cas `a-crate-with-code-and-a-design-marked-amended-is-not-validated` est refusé par la section 5.
- `tools/conformity/tests/cases.rs` : essai neuf `a_design_marked_amended_is_not_validated`, qui attend une seule erreur `design-not-validated`, sur le manifeste de la crate.
- `xtask/src/commands/tests.rs` : un commentaire dit « design not validated » au lieu de « design amended ».
- `docs/help/en/tools/workspace-tools.md` : la section 5 et la liste des erreurs ne citent plus `AMENDÉ` ni `design-amended`.
- Contrôles : `cargo test -p conformity-check`, `cargo clippy -p conformity-check --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `tools/check.sh conformity`. Restent à la fusion : relecture complète, conformité, `tools/check.sh` complet.
