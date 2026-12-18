# ecs — amendement 11
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 11 (2026-11-23, validé par DEC-233)** : ce que la relecture d'`ecs-L3` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `EcsRules::chunk_target_bytes` est un `Option<u32>` : `None` (le défaut) la dérive de `chunk_l1_fraction` × le cache L1 lu, dans `bounded()` ; `bounded()` borne chaque champ par ses constantes MIN et MAX, fractions comprises | §3.3, §9 |
| 2 | empreinte d'identité : une référence vers une entité détruite s'écrit avec une étiquette à elle, distincte de celle d'une entité vivante sans identité ; les cibles d'un lien non ordonné s'écrivent dans l'ordre de leur identité (un ensemble, le même quel que soit l'ordre de pose) ; un lien ordonné (L5) garde son ordre | §3.20 |
| 3 | `fingerprint_components` rend aussi le nombre total de types couverts, pour qu'un appelant sache que sa place était trop courte | §4 |
| 4 | au gel, une table nom ou alias → clé refuse deux types de même nom, de même alias, ou un alias égal au nom d'un autre ; `type_by_name` la lit, sans parcours | §3.13 |
| 5 | `StoreRead::block_mut` refuse un type tenu par un index (`StableIdentity`) : une identité ne change que par le monde, qui tient l'index | §3.19 |
| 6 | option `cell-key-128` : le repli sur 64 bits mélange les 128 bits par un vrai hachage (un tour de `draw::block`), au lieu d'un XOR qui fait se croiser les champs ; les valeurs publiées du test changent | §3.22 |
| 7 | des variantes d'`EcsError` justes pour un numéro d'archétype inconnu, l'échec d'ouverture d'un compte mémoire et le débordement d'une colonne, au lieu de `UnknownType` et `Full` | §4 |

