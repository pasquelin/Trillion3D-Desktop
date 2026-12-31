# 400 — `frame-graphe-remplace`

- **Famille** : P3
- **État** : FAIT (fusionné le 2026-12-22)
- **Ce que c'est** : la demande F1 : `OutputBoard::replace_graph`, remplacement du graphe de sortie par le conducteur

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/009-decoupage-en-lots.md` (table du §14, lot `frame-graphe-remplace`)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md` (ordre 2 : `frame-graphe-remplace`, `graphe-sortie` ; « Sans le mainteneur ? » oui)

- **Lot** : `frame-graphe-remplace`
- **Contenu** : la demande F1 : `OutputBoard::replace_graph`, son application par le conducteur, son retour arrière, `frame.output_graph_replaced`, le champ de `frame.status`
- **Fichiers** : `crates/t3dd_frame/src/conductor/request.rs`, `src/conductor/output.rs` (la seule fonction d'échange), `crates/t3dd_frame/tests/graph_replaced.rs` (neuf), la section de `docs/help/en/frame/frame.md` sur le remplacement ; nommés exactement au départ, après la précision F1 de la spec `001-frame-sommaire-et-validation.md`
- **Dépend de**  : précision F1 de la spec validée ; `frame-etages-en-marche` fusionné
- **Critère de fin** : `a_replaced_graph_takes_over_once_its_image_is_home` (faute : graphe échangé image dehors, `task.graph_busy`) ; `replace_allocates_nothing_on_the_image`
- **Ce qu'il apporte à l'image** : la fenêtre rendue par le graphe (ordre 2, `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`)
- **Débloque** : les specs 236, 237, 238 et 240 du plan

## La précision F1

**État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).** Le texte complet est dans la spec de la
boucle d'image, [partie 008, « Remplacer le graphe d'un étage en marche »](../../P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md) (F1.1 à F1.20). En bref :

- `OutputBoard::replace_graph(&lease, graph)` dépose le graphe ; `StageLease::graph_state` lit la réponse.
- Le conducteur prend la demande au retour du lot de service. Il échange quand l'image de l'étage est rentrée.
- `swap_image_graph` (`src/conductor/output.rs`) est la seule fonction d'échange.
- Un refus laisse l'ancien graphe en place. Après un échange, le conducteur demande une image.
- L'ancien graphe tombe sur un worker de service.

**Les fichiers exacts** sont en F1.18 ; ils remplacent la liste provisoire de la ligne ci-dessus. S'y ajoutent
surtout `activity.rs`, `cycle.rs`, les commandes, les réglages et deux fichiers de `t3dd_tasks`.
Les essais sont en F1.19, le critère de fin en F1.20.

## Attend

- Aucune question au mainteneur : l'ordre 2 du chemin de la première image dit « Sans le mainteneur ? : oui ».
- La précision F1 est écrite. Sa validation revient à l'agent qui conduit, pas au mainteneur (`012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` est VALIDÉ, DEC-314).
- `graphe-L1` et `frame-etages-en-marche` : **fusionnés** dans `develop`, vérifié le 2026-12-21 (`101736b96` du 2026-12-14 et `fb44a9650` du 2026-12-09).

## Rapport

Lot `frame-graphe-remplace`, fusionné le 2026-12-22.

- **Fait** : `OutputBoard::replace_graph` : le conducteur remplace le graphe d'une sortie sans arrêter les images.
- **Relecture complète et conformité** : faites par un relecteur neuf ; ses corrections sont dans le lot.
- **Essais** : essais de `t3dd_frame` par l'auteur et le relecteur. Le scénario du banc décrit par la demande 93 est écrit et mesuré (`bench/frame-pipeline`, 2026-12-31, un seul Mac au repos) : un échange retarde son cycle de 2,5 µs, pour 10 µs permis ; l'attente vide ne coûte rien de mesurable.
- **Contrôle** : les onze lots réunis compilent ensemble (`cargo check --workspace --all-targets`). Le contrôle complet n'a pas encore tourné : il passe après la fusion, et chaque échec reçoit une issue (choix du mainteneur, 2026-12-22).
