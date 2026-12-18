# 201 — `core-L1`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : handles, StableId, IdSource, temps, UtcClock, TickIndex, TrackId, PlayerId, ModuleName (DE

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/051-lots-ordre-de-lancement.md`

- **Vague** : V2
- **Lots (≤ 5)** : `core-L1`, `core-L0b`, `core-L2`, `core-LT1`
- **Ce qui la débloque** : `core-L0` ; les sept validés pour `L0b`
- **Remarque** : `core-L0b` est le seul de la vague à écrire `[workspace.dependencies]` ; **amendement 2 de `core.md`** : `core-L2` finit après `core-L1` (`TransferCurve`) et `core-L0b` (`libm`), `core-LT1` est fusionné après `core-L0b` (retrait de `joltc-sys` et `kira`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
