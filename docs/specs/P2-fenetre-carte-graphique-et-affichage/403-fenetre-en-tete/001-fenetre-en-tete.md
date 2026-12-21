# 403 — `fenetre-en-tete`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : le lot de la fenêtre qui porte les trois boutons du système dans notre en-tête (contenu non décrit dans le découpage)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 66, pas 8a)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/034-presentation-suite-les-choix.md` (question 19)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md` (questions 12 et 19)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `fenetre-en-tete`
- **Contenu** : non dit dans le découpage. Ce que l'éditeur en attend : « l'éditeur passe au service `system_ui` des boutons de fenêtre (`presentation.md` 16.16 (c)) » ; son lot `editeur-boutons-systeme` « part dès que `fenetre-en-tete` est fusionné, quel que soit l'état des autres pas ».
- **Fichiers** : non dit dans le découpage
- **Dépend de** : non dit dans le découpage
- **Critère de fin** : non dit dans le découpage
- **Débloque** : la spec 243 du plan (`editeur-boutons-systeme`), donc la spec 242 (fenêtre principale)

## Attend

- Question 12 (ouverte, Windows et Linux) : qui dessine les trois boutons d'une fenêtre dans notre en-tête ? Reportée (DEC-276) : posée au mainteneur au départ de ce lot, avec la mesure du choix (a) faite sur une machine Windows. Rien de la part Windows et Linux ne se code avant sa réponse.
- Question 19 (ouverte, Linux seulement) : sous Linux, emprunte-t-on la bibliothèque d'interface du bureau pour avoir les vrais menus, alertes, bulles et boutons de fenêtre du système ? Reportée (DEC-276) : posée au départ de ce lot, avec la question 12. Rien de la part Linux ne se code avant sa réponse.
- La part macOS n'attend pas le mainteneur (la question 19 dit : « la part macOS n'en dépend pas »).

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
