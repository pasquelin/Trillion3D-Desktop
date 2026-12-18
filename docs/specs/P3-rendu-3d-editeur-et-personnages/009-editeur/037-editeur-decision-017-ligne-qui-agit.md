# editeur — amendement 17
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

### Amendement 17 — la liste des composants suit L2b d'`editeur-reglages.md` (2026-12-12)

**Validé par l'agent qui conduit le 2026-12-12 (DEC-233), après deux tours de la relecture complète, la conformité finale (retouches relues) et le contrôle complet du lot.** Écrit par l'implémenteur de L2b
(branche `lot/composants-reglages`) ; numéro vérifié libre sur toutes les branches et tous les arbres (le 14
est sur `lot/doublons-28-petits`, le 15 sur `lot/composants-calibreur`, le 16 sur `develop`). Aucune promesse n'est retirée (DEC-264).

1. **§3.5, la liste** : `AlertLine` devient **`ActionLine`** (avec `ActionWords`), la seule « ligne qui agit » :
   ses mots dans leur encre, pliés ou coupés, l'état de son bouton et son événement ; l'alerte d'un raccourci
   déjà pris et la note d'une ligne de réglage passent toutes deux par elle (`editeur-reglages.md` amendement 3,
   point 5). **`Tag`** s'ajoute aux pièces dessinées seulement : une étiquette lue, jamais jouée, qui partage
   avec `Chip` l'écriture de son fond, de sa marge et de son style (même amendement, point 4). `SettingLine` se
   pose une fois (`lay`), se place (`at`) et se dessine (`draw`), avec `SettingWords` (point 3).
2. Le tableau de `widgets.rs`, qui fait foi (§3.5), porte déjà ces lignes depuis L2b.
3. **§14.2, les lignes de L2b et de L3** (rang 5), leurs fichiers comme `editeur-reglages.md` §14 les donne depuis
   son amendement 3 : L2b `composants-reglages` possède, en plus de `crates/t3dd_controls/src/widgets/{number.rs,
   slider.rs, setting.rs, marks.rs}` et de leur ligne de `widgets.rs`, hors de sa ligne : `widgets/{property.rs,
   chip.rs, test_kit.rs, tests.rs, composed_tests.rs, chart_tests.rs, web_tests.rs}` de `t3dd_controls`, `config.rs`
   et `app.rs` de `t3dd_editor` ; il est fusionné avant `lot/doublons-28-petits`. L3 `reglages-provenance` garde
   `settings_origin.rs` (neuf), `config.rs`, `labels.rs` : le cadenas existe déjà (`Icon::Padlock`), aucune icône ne
   lui revient.

