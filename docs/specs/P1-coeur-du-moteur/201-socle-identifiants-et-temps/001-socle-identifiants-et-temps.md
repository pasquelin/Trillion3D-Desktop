# 201 — `core-L1`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : handles, StableId, IdSource, temps, UtcClock, TickIndex, TrackId, PlayerId, ModuleName (DE

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Vague** : V2
- **Lots (≤ 5)** : `core-L1`, `core-L0b`, `core-L2`, `core-LT1`
- **Ce qui la débloque** : `core-L0` ; les sept validés pour `L0b`
- **Remarque** : `core-L0b` est le seul de la vague à écrire `[workspace.dependencies]` ; **§15.1 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`** : `core-L2` finit après `core-L1` (`TransferCurve`) et `core-L0b` (`libm`), `core-LT1` est fusionné après `core-L0b` (retrait de `joltc-sys` et `kira`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
