# 264 — `metal-pont-surface`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : P2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Ordre** : 2
- **Lot** : `metal-pont-surface` (neuf, 2026-12-03 : `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation` (archive) ligne 16 (a), (c), (d) et la forme de (b), validé par DEC-233 ; la couche à son nombre d'images (`LayerDesc::images`, que `presentation-L1` pose par `present.layer_images`) et à son mode (`LayerDesc::display_sync`, `Immediate` sous macOS), les réserves de présentation, la sortie de `NativeBatch::present` en `Option` ; court, avant `metal-L1`, sans `unsafe` neuf)
- **Chantier** : P2
- **Ce qu'il attend** : `metal-pont-L1`, `metal-pont-transaction`, `metal-pont-opacite` fusionnés
- **État** : pas lancé ; part en même temps que `gpu-L4`, sur une place de frontière (DEC-242) ; `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `018-les-reserves-de-presentation-sous-metal-la-file-le-refus` (archive) (validé par DEC-233 le 2026-12-04 après deux lectures de sa conformité ; le lot reprend) : `create_surface` reçoit `PresentReserves { queue, count }` ; refus `BridgeError::PoolExhausted` (`gpu.pool_exhausted`) ; places des réserves P = `max_per_queue` − (`spare` + `background`) × `max_growth_factor`, ajoutées à l'ouverture au réservoir de fond et à la voie de retour, comptées à part de la croissance ; retrait au point de service par un compte partagé avec la surface, une surface neuve reprenant d'abord les réserves en attente ; `src/lib.rs` par exception ; critère de fin : `present_reserves_come_and_go_with_the_surface` ; (a), (c) et la forme de (b) écrits à `eb1cf244e`, (d) arrêté sur cet amendement ; **fusionné le 2026-12-04 (`f2aa33212`)** : (d) écrit avec les anciens textes `018-les-reserves-de-presentation-sous-metal-la-file-le-refus` et `019-le-retrait-ne-prend-que-le-surplus` (archive) ; relecture complète en deux tours, le second relu par le conducteur (DEC-243) ; conformité finale prête, ses quatre phrases de doc corrigées à `0ee79849e`, le mineur 4 (un essai de l'ordre `setMaximumDrawableCount`) confié à `metal-pont-images` ; une place de réserve prend 32 octets au réservoir de fond et 40 octets sur la voie de retour ; contrôle complet passé

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
