# 410 — `gpu-besoins-du-rendu`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : l'anneau d'envoi lu par un shader, une cible entière de 32 bits, l'export d'une couleur en demi-flottants

## Où est la spec

Le texte complet est dans [`016-gpu-api-publique.md`](../010-carte-graphique/016-gpu-api-publique.md), règles G-R3.1 à G-R3.18 : surface, erreurs, coût, défauts, fichiers, essais et critère de fin. Il est validé le 2026-12-21.

- **Dépend de** : `metal-dessin` (fusionné) ; jamais ouvert en même temps que la spec 345 (`crates/t3dd_render_graph/src/nodes.rs`)
- **Débloque** : la spec 336 (première image 3D)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
