# Les macros de `t3dd_command_macros` réexportées par `t3dd_command`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 2 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : `t3dd_command` réexporte les macros de `t3dd_command_macros`. Une crate qui déclare des commandes ne dépend que de `t3dd_command` (`ordonnanceur.md`, amendement [`002-ce-que-le-lot-l0-a-trouve`](../../005-ordonnanceur-de-taches/amendements/002-ce-que-le-lot-l0-a-trouve.md)). Les manifestes des crates de ce design grandissent avec le code qui s'en sert (DEC-234).
