# ecs — amendement 19
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 19 (2026-11-24, validé par DEC-233)** : ce que la conformité de `commandes-L2` demande à la réflexion. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les bornes de `#[reflect(range(…))]` et de `length(…)` acceptent, en plus d'un nombre écrit, le chemin d'une constante (`range(0..=COUNTER_MAX)`) : une borne partagée par plusieurs champs s'écrit une fois ; la vérification qu'une borne est finie et que `min <= max` se fait alors à la compilation par une constante (`const _`) ; écrit par `commandes-L2` dans `t3dd_reflect_macros` et `t3dd_reflect::derive_support` (exception à la propriété d'`ecs-L2b`, déjà fusionné) ; le code produit passe par `derive_support::NamedBound<T>`, réservé au code des macros (implémenté seulement pour les entiers de largeur fixe et les flottants), seule exception à « pas de générique dans une API publique entre crates », comme le reste de `derive_support` | §3, §14 |
| 2 | `DetachedColumn` gagne `clear()` (vider sans un appel dynamique par ligne), écrit par `scene-L2` dans `t3dd_ecs` (exception à la propriété des lots de l'ECS, déjà fusionnés) | §4, §14 |
| 3 | `FrozenTypes` gagne `stamp() -> u64`, un numéro tiré d'un compteur global à chaque `freeze` (une copie le partage, deux gels ne l'ont jamais) : un cache qui dépend des types les reconnaît par lui, jamais par leur adresse ; écrit par `scene-L3` dans `t3dd_ecs` (exception à la propriété des lots de l'ECS, déjà fusionnés ; `scene.md` amendement 16 point 1) | §4, §14 |

