# 407 — `fenetre-surfaces`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : le temps de la fenêtre pour le service « surfaces (les listes, le sélecteur de couleur et les bulles dans des fenêtres de la réserve unique) » de `system_ui` (contenu non décrit dans le découpage)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 68, pas 8b)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/012-editeur-ecarts-risques-et-questions.md` (ligne 122)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md`

- **Lot** : `fenetre-surfaces`
- **Contenu** : non dit dans le découpage. Ce que l'éditeur en attend : « chaque service de `system_ui` remplace l'écriture de l'éditeur, dans le même temps » ; le service ici : surfaces (les listes, le sélecteur de couleur et les bulles dans des fenêtres de la réserve unique).
- **Fichiers** : non dit dans le découpage
- **Dépend de** : non dit dans le découpage
- **Critère de fin** : non dit dans le découpage
- **Débloque** : la spec 244 du plan (`editeur-services-systeme`, un temps par service)

## Attend

- Question 16 (ouverte, Linux seulement) : sous Linux, avec Wayland, comment ouvrir les listes déroulantes et les petites fenêtres par-dessus le contenu ? Reportée (DEC-276) : posée au mainteneur au départ de ce lot. Rien de la part Linux ne se code avant sa réponse ; la part macOS et Windows n'en dépend pas.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
