# 277 — `metal-pont-copies`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : P2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Ordre** : 7
- **Lot** : `metal-pont-copies` (neuf, 2026-12-04 : `gpu.md` amendement [`020-le-second-temps-de-metal-l1-reserves-d-image-copies-reveil`](../010-carte-graphique/amendements/020-le-second-temps-de-metal-l1-reserves-d-image-copies-reveil.md), validé par DEC-233, lignes 5 à 9 ; dans `t3dd_metal_bridge` : remplissage d'un tampon, copie entre textures, copie et lecture d'une partie de texture, texture vers un tampon ; la sonnette du veilleur (`WatchBell`, `WakeOutcome::Rung`, sans `unsafe`) ; les limites de l'adaptateur ; l'allocation d'un envoi (close par la mesure, `gpu.md` amendement [`022-ce-que-les-ajouts-du-premier-temps-de-metal-l1-ont-tranche`](../010-carte-graphique/amendements/022-ce-que-les-ajouts-du-premier-temps-de-metal-l1-ont-tranche.md) ligne 1) ; la table des objets par tranches ; trois blocs `unsafe` neufs, P212 et P213, dans la crate déjà inscrite ; court, avant le second temps de `metal-L1`)
- **Chantier** : P2
- **Ce qu'il attend** : la validation de l'amendement 20 (DEC-233, après sa conformité) ; rien d'ouvert dans le code
- **État** : **fusionné** (`9c94c107b`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
