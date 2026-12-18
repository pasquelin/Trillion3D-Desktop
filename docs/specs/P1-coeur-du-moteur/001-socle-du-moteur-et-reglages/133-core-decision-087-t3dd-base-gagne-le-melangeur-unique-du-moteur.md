# core — amendement 87
Index : [core.md](001-core-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 87, « `t3dd_base` gagne le mélangeur unique du moteur, `mix` »** — **validé par l'agent qui conduit le 2026-12-14 (DEC-233), avec l'amendement 1 de `render-graph.md`** (2026-12-14 ; écrit par l'implémenteur de `graphe-L1` sur la branche
`lot/graphe-L1`, à la demande de la conformité du lot ; **note jumelle** de `render-graph.md`
amendement 1 point 50 ; **numéro** : 85 et 86 sont tenus (le 85 par `lot/doublons-40-noms-restants`,
le 86 validé sur `develop`), 87 est le suivant ; l'agent qui conduit le range à la fusion ; aucune
promesse retirée (DEC-264), aucun réglage, aucun code d'erreur, aucune commande, aucun `unsafe`, aucune
dépendance). Le statut et le bloc « Validation » ne changent pas.

1. **`t3dd_base::mix`** (module public neuf, `crates/t3dd_base/src/mix.rs`) : la seule écriture de
   SplitMix64 dans le moteur (Steele, Lea et Flood, *Fast splittable pseudorandom number generators*,
   OOPSLA 2014), ses constantes sa définition : `finalize` (la finalisation seule), `split_mix` (un pas
   depuis une valeur), `mix_into` (une valeur mêlée à un état) et `next` (le pas suivant d'une suite à
   graine fixe). Un mélangeur rapide, jamais un hachage de contenu : ce qui nomme un contenu prend
   celui de `t3dd_collections`.
2. **Qui le prend** : les empreintes de l'image du graphe de rendu ; le brassage d'essai de l'ordre des
   nœuds de `t3dd_tasks` (`task.shuffle`, mêmes bits) ; l'éclat d'une identité du format de scène
   (`finalize`, bits du format inchangés, vérifiés par un essai) ; des tirages d'essai de l'horloge,
   de l'ECS et du graphe. Toute copie de ces constantes dans le moteur se retire à son profit.

