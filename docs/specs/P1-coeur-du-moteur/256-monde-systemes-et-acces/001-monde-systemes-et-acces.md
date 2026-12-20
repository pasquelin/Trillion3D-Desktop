# 256 — `ecs-L6`

- **Famille** : P1
- **État** : FUSIONNÉ, par `ecs-L6a`, `ecs-L6b` et `ecs-L6c`
- **Ce que c'est** : §1.4, §1.5, §2.2, §2.3, §3.1, §5.4

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **68** : 90
- **toujours vingt vagues et un chemin critique de vingt lots ; 73 lancements (74 depuis DEC-223, point 86)** : **`004-monde-entites-et-composants` 24.1 (2026-11-26)** : `ecs-L6` coupé en trois lots qui se suivent, `ecs-L6a` (la base), `ecs-L6b` (les attributs, la porte, les sous-passes, les refus), `ecs-L6c` (le regel) ; dépendances : `frame-L3` et `ecs-L7` attendent `ecs-L6b`, `core-L6` attend `ecs-L6a`, `ecs-L8` attend aussi `ecs-L6c` ; l'emprunt du magasin par nœud et le réglage `ecs.borrow.per_task` disparaissent (`ecs-L8`) ; `frame-L3` prend le point 36 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A10) ; deux lancements de plus, comptes et vagues du §2.3 à recalculer par le script
- **§2.2, §2.3** : §1.4, §1.5, §2.2, §2.3, §3.1, §5.4

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
