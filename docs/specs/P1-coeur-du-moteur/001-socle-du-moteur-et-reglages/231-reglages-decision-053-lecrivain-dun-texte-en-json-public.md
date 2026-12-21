# reglages — amendement 53
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Amendement 53, « L'écrivain d'un texte en JSON, public »** — **validé par l'agent qui conduit le 2026-12-13 (DEC-233), après trois tours de la relecture complète et deux lectures de conformité** (2026-12-13 ; écrit par l'implémenteur du pas 1b d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, branche `lot/editeur-geste-sans-allocation`, partie de `develop` à `b10dba68e` ; numéro vérifié libre sur toutes les branches du dépôt, de nouveau à la conformité du 2026-12-13 : 51 est sur `lot/doublons-31-aides-essai-2`, 52 et 54 sur `develop` (et `lot/core-reglages-projet-lies`), aucune branche ne tient le 53 ; à la reprise de `develop`, le 53 se range avant le 54 ; jumeau d'`009-editeur` ; **aucune promesse retirée** (DEC-264), aucun `unsafe`, aucune dépendance neuve, aucun réglage neuf, aucun code d'erreur neuf). Le statut et le bloc « Validation » ne changent pas.

1. **Une surface ajoutée au §4** : `t3dd_settings::file::json_string`, jusque-là `pub(crate)` (`file/text.rs`), devient public, réexporté par `file` :

```rust
pub fn json_string(text: &str, out: &mut String);   // a text quoted in JSON at the end of `out`, in its room: the one writer, also a basic string of TOML 1.0
```

2. **Pourquoi.** La fenêtre Réglages de l'éditeur écrit la valeur d'une ligne comme la ligne de commande la donne, un choix ou un texte entre guillemets JSON, dans un texte gardé d'un envoi à l'autre, sans allocation (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` pas 1b). Elle emploie l'écrivain des réglages au lieu d'un second (`serde_json` passé par un tampon d'octets), une seule écriture (DEC-072). L'écrivain ne change pas : mêmes échappements qu'aujourd'hui, ceux que JSON et TOML 1.0 partagent.
3. **Essais** : ceux de `t3dd_settings` qui l'emploient, inchangés ; côté éditeur, `a_settings_drag_allocates_nothing_per_value` (`009-editeur`).

