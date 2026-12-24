# 408 — `fenetre-bulles-systeme`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : le temps de la fenêtre pour le service « bulles (celles du système sous macOS et Windows, les nôtres sous Linux) » de `system_ui` (contenu non décrit dans le découpage)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 68, pas 8b)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/012-editeur-ecarts-risques-et-questions.md` (ligne 122)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md`

- **Lot** : `fenetre-bulles-systeme`
- **Contenu** : non dit dans le découpage. Ce que l'éditeur en attend : « chaque service de `system_ui` remplace l'écriture de l'éditeur, dans le même temps » ; le service ici : bulles (celles du système sous macOS et Windows, les nôtres sous Linux).
- **Fichiers** : non dit dans le découpage
- **Dépend de** : non dit dans le découpage
- **Critère de fin** : non dit dans le découpage
- **Débloque** : la spec 244 du plan (`editeur-services-systeme`, un temps par service)

## Attend

- Aucune question propre : la question des bulles d'aide est posée une seule fois, par la spec de l'interface (sa question 14) ; la réponse du mainteneur du 2026-12-03 est citée par le découpage de l'éditeur (le défaut d'`editor.tooltip.host` passe de `own` à `system` sous macOS et Windows).
- Question 19, répondue le 2026-12-24 : « Les nôtres (Recommandé) ». Sous Linux, nous dessinons les bulles, chacune dans une petite fenêtre à part.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
