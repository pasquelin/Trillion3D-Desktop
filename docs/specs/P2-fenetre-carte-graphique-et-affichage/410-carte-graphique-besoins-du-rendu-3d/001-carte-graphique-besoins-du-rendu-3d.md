# 410 — `gpu-besoins-du-rendu`

- **Famille** : P2
- **État** : FAIT (fusionné le 2026-12-22)
- **Ce que c'est** : l'anneau d'envoi lu par un shader, une cible entière de 32 bits, l'export d'une couleur en demi-flottants

## Où est la spec

Le texte complet est dans [`016-gpu-api-publique.md`](../010-carte-graphique/016-gpu-api-publique.md), règles G-R3.1 à G-R3.18 : surface, erreurs, coût, défauts, fichiers, essais et critère de fin. Il est validé le 2026-12-21.

- **Dépend de** : `metal-dessin` (fusionné) ; jamais ouvert en même temps que la spec 345 (`crates/t3dd_render_graph/src/nodes.rs`)
- **Débloque** : la spec 336 (première image 3D)

## Rapport

Lot `gpu-besoins-du-rendu`, fusionné le 2026-12-22.

- **Fait** : l'anneau d'envoi se lit dans un shader, une cible entière de 32 bits existe, une couleur en demi-flottants s'exporte.
- **Relecture complète et conformité** : faites par un relecteur neuf ; ses corrections sont dans le lot.
- **Essais** : 1431 essais de `t3dd_gpu` et de ses crates liées, avec et sans options. Le contrôle des allocations du pont n'a pas tourné.
- **Contrôle** : les onze lots réunis compilent ensemble (`cargo check --workspace --all-targets`). Le contrôle complet n'a pas encore tourné : il passe après la fusion, et chaque échec reçoit une issue (choix du mainteneur, 2026-12-22).
