# commandes — amendement 3
Index : [commandes.md](001-commandes-sommaire-et-validation.md) · [amendements](../../P1/007-pilotage-et-automatisation/README.md)

**Amendement 3 (2026-11-20, validé par DEC-233)** : `t3dd_command` réexporte les macros de `t3dd_command_macros`. Une crate qui déclare des commandes ne dépend que de `t3dd_command` (`ordonnanceur.md`, amendement 2). Les manifestes des crates de ce design grandissent avec le code qui s'en sert (DEC-234).

