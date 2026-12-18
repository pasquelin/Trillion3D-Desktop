# ecs — amendement 18
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 18 (2026-11-23, validé par DEC-233)** : ce que l'écriture d'`ecs-L2b` a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent dans les fichiers d'`ecs-L2b` : `crates/t3dd_reflect/src/desc.rs` (la table `FieldFlags::WORDS`), une ligne de `lib.rs` (l'export de `ReaderStacks`), `crates/t3dd_reflect/tests/derive/catalog.rs` (les huit mots attendus) et `docs/help/en/engine-core/reflection.md` (les clés `untrusted`, `trusted`, `path` et la lecture des infinis) | §14 |
| 2 | `ReaderStacks` et `ReflectReader::reusing(cible, inconnus, noms, &mut piles)` entrent au §4 ; `ReflectReader::new` reste | §4 |
| 3 | `untrusted`, `trusted` et `path` ne contrôlent pas le genre du champ (la marque passe à l'élément d'une liste, d'une option, d'une enveloppe) ; seuls `untrusted` avec `trusted`, une marque donnée deux fois et une marque à côté de `skip` sont refusés | §3.14 |
| 4 | une plage posée sur un champ flottant refuse un infini qu'elle ne contient pas ; une position dans le monde reste finie ; l'écriture par chemin et la sortie JSON refusent un infini (amendement 3) | §3.7 |
| 5 | une valeur venue d'une scène garde ses infinis jusque dans le monde : `insert_reflected` vérifie les bornes en mode « infini gardé » (la plage s'applique, un infini hors plage est refusé) ; l'écriture par chemin et la sortie JSON gardent leur refus. La règle d'un infini face à une plage vit à un seul endroit, `Ranges::check_infinity` de `bounds.rs`, que le lecteur appelle ; `bounds.rs` et `crates/t3dd_ecs/src/registry/frozen.rs` (l'appel de l'insertion) entrent dans les fichiers d'`ecs-L2b` | §3.7, §14 |
| 6 | `#[derive(Reflect)]` accepte `#[reflect(crate = "chemin")]` : le code produit nomme ce chemin au lieu de `::t3dd_reflect` ; les macros des commandes le passent (`t3dd_command::__macro_support`), et une crate qui déclare ses types d'arguments ne dépend que de `t3dd_command` (`commandes.md` amendement 20 point 2). Écrit par `ecs-L2b` | §3.14, §14 |
| 7 | entrent au §4 `check_bounds_keeping_infinities(field, value)` (la vérification des bornes de l'insertion venue d'une scène) et son export dans `lib.rs` ; entrent dans les fichiers d'`ecs-L2b` `crates/t3dd_reflect/src/reader.rs`, `tests/reflection/allocation.rs`, `tests/reflection/refusals.rs` et `TypeDesc::same_type` de `desc.rs` (l'adresse et la forme comparées avant le nom) | §4, §14 |


