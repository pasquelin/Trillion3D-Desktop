# 400 — `frame-graphe-remplace`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : la demande F1 : `OutputBoard::replace_graph`, remplacement du graphe de sortie par le conducteur

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/009-decoupage-en-lots.md` (table du §14, lot `frame-graphe-remplace`)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md` (ordre 2 : `frame-graphe-remplace`, `graphe-sortie` ; « Sans le mainteneur ? » oui)

- **Lot** : `frame-graphe-remplace`
- **Contenu** : la demande F1 : `OutputBoard::replace_graph`, son application par le conducteur, son retour arrière, `frame.output_graph_replaced`, le champ de `frame.status`
- **Fichiers** : `crates/t3dd_frame/src/conductor/request.rs`, `src/conductor/output.rs` (la seule fonction d'échange), `crates/t3dd_frame/tests/graph_replaced.rs` (neuf), la section de `docs/help/en/frame/frame.md` sur le remplacement ; nommés exactement au départ, après l'précision de la spec F1 de `frame.md`
- **Dépend de** : l'précision de la spec F1 validé ; `frame-etages-en-marche` fusionné
- **Critère de fin** : `a_replaced_graph_takes_over_once_its_image_is_home` (faute : graphe échangé image dehors, `task.graph_busy`) ; `replace_allocates_nothing_on_the_image`
- **Ce qu'il apporte à l'image** : la fenêtre rendue par le graphe (ordre 2, `render-graph.md`)
- **Débloque** : les specs 236, 237, 238 et 240 du plan

## Attend

- Aucune question au mainteneur : l'ordre 2 du chemin de la première image dit « Sans le mainteneur ? : oui ».
- La demande F1 est « non écrite » dans `frame.md` (ni `replace_graph`) : sa précision doit être écrite et validée avant le départ du lot. C'est le travail de l'agent qui conduit, pas du mainteneur (`render-graph.md` est VALIDÉ, DEC-314).
- `graphe-L1` et `frame-etages-en-marche` fusionnés (ils n'ont ni dossier ni ligne dans ce plan : à vérifier au départ).

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
