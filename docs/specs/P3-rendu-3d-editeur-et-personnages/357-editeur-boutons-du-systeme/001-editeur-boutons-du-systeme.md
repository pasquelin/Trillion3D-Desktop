# 357 — `editeur-boutons-systeme`

- **Famille** : P3b
- **État** : PAS FAIT
- **Ce que c'est** : pas 8a


## Ce que la spec 403 laisse à celle-ci

La spec 403 a écrit le module `t3dd_system_ui` (macOS). L'éditeur ne l'emploie pas encore. Cette spec doit :

1. Ajouter le module `t3dd_system_ui` à l'éditeur, actif, et lui passer la ligne des boutons et les zones de l'en-tête.
2. Porter les jeux de réglages `system_ui.buttons_settings` et `system_ui.header_settings` dans l'éditeur.
3. Retirer leurs deux lignes de `engine_settings::LEFT_OUT`, la raison `SYSTEM_UI_LEFT_OUT`, et mettre `left-out` à `carried` dans `crates/t3dd_editor/tests/fixtures/engine-sets.txt`.
4. Retirer de l'éditeur sa propre déclaration de `system_ui.full_screen.*` et de `editor.system_buttons.*` : le module les déclare.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
