# ecs — amendement 1
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 1 (2026-11-19, validé par DEC-227)**, en accord avec l'amendement 2 de
`core.md` :

- **`FieldPath` descend dans `t3dd_base`** (le lot `core-L1` ne pouvait pas le nommer depuis
  l'erreur du moteur) ; `t3dd_reflect` le réexporte et en garde le sens : rang de champ, indice
  d'élément, rang de variante puis de champ pour une énumération à données, aucun pas pour
  `Option` ; forme en noms par `write_path_names` ; capacité fixe (31 octets de rangs), vérifiée
  sur chaque type déclaré par `declared_types_fit_field_paths`, et `ReflectError::PathTooLong` pour
  un chemin trop long dans un type récursif (§3.14, §4, §14 L1) ;
- **la clé `hecs`** (`version = "0.11.2"`, `default-features = false`, `features = ["std"]`) ne
  s'écrit dans `[workspace.dependencies]` que si TM-E1 bascule vers `hecs`, avec l'amendement de
  bascule ; `core-L0b` ne l'a pas écrite (§14).

