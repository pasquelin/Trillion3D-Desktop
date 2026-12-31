# 411 — `gpu-empreinte`

- **Famille** : P2
- **État** : FAIT (fusionné le 2026-12-22)
- **Ce que c'est** : la place que prend une ressource dans la mémoire de la carte, lue avant de la créer

## Où est la spec

Le texte complet est dans [`016-gpu-api-publique.md`](../010-carte-graphique/016-gpu-api-publique.md), règles G6.1 à G6.12 : surface, erreurs, coût, défauts, fichiers, essais et critère de fin. Il est validé le 2026-12-21.

- **Dépend de** : la fusion de la spec 345 (`graphs.rs`)
- **Débloque** : la spec 336 (première image 3D), dont la profondeur est une ressource du graphe

## Rapport

Lot `gpu-empreinte`, fusionné le 2026-12-22.

- **Fait** : le moteur lit la place d'une ressource dans la mémoire de la carte avant de la créer.
- **Relecture complète et conformité** : faites par un relecteur neuf ; ses corrections sont dans le lot.
- **Essais** : 204 essais de `t3dd_render_graph` après la correction.
- **Contrôle** : les onze lots réunis compilent ensemble (`cargo check --workspace --all-targets`). Le contrôle complet n'a pas encore tourné : il passe après la fusion, et chaque échec reçoit une issue (choix du mainteneur, 2026-12-22).
