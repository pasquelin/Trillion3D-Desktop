# 404 — `fenetre-menu-natif`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : le temps de la fenêtre pour le service « menus (la barre et le menu du clic droit du système, d'une seule table) » de `system_ui` (contenu non décrit dans le découpage)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 68, pas 8b)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/012-editeur-ecarts-risques-et-questions.md` (ligne 122)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md`

- **Lot** : `fenetre-menu-natif`
- **Contenu** : non dit dans le découpage. Ce que l'éditeur en attend : « chaque service de `system_ui` remplace l'écriture de l'éditeur, dans le même temps » ; le service ici : menus (la barre et le menu du clic droit du système, d'une seule table).
- **Fichiers** : non dit dans le découpage
- **Dépend de** : non dit dans le découpage
- **Critère de fin** : non dit dans le découpage
- **Débloque** : la spec 244 du plan (`editeur-services-systeme`, un temps par service)

## Attend

- Question 13 (ouverte, Windows et Linux seulement) : où va le menu de l'application (Fichier, Édition, Fenêtre…) maintenant que l'en-tête est le nôtre ? Reportée (DEC-276) : posée au mainteneur au départ de ce lot. Rien de la part Windows et Linux ne se code avant sa réponse ; la part macOS n'en dépend pas.
- Ce lot et `apple-pont-L1` et `win32-pont-L1` se partagent `src/shell/**` des deux ponts (`002-boucle-d-image` A14, selon le tableau des fichiers possédés).

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
