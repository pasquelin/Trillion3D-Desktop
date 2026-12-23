# 356 — `editeur-fenetre`

- **Famille** : P3b
- **État** : PAS FAIT
- **Ce que c'est** : pas 8

## Ce que la spec 357 laisse à celle-ci

L'éditeur sert lui-même son en-tête par `t3dd_system_ui::SoleHeader`, parce qu'il tient encore sa propre boucle. Ce pas doit :

1. Donner l'en-tête à la boucle du module `window`, et retirer `SoleHeader`.
2. Inscrire dans l'éditeur les commandes `system_ui.status`, `system_ui.buttons.*` et `system_ui.header.get`, promises par la spec 403.


## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
