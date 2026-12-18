# commandes — amendement 78
Index : [commandes.md](001-commandes-sommaire-et-validation.md) · [amendements](../../P1/007-pilotage-et-automatisation/README.md)

**Amendement 78, « Le réglage de l'intervalle du rangeur, et la garantie d'une lecture qui attend dans l'hôte à conducteur » — validé par le mainteneur, questionnaire du 2026-12-12 (DEC-315) (2026-12-11 ; écrit par l'implémenteur de `lot/conducteur-rangeur`, partie de `develop` à `e37d86900`, à la demande de la conformité finale du lot (M1, M3) ; jumeau de `core.md` amendement 66, qui porte le détail, les essais et les lots, et de `reglages.md` amendement 44 ; numéro vérifié libre sur toutes les branches le 2026-12-11 (le plus haut tenu : 76), puis sur `develop` le 2026-12-12 (75 tenu par `lot/commandes-reprise-une-place`, 76 par `lot/doublons-23-aides-essai`) ; **restreint l'amendement 74 (g) en jeu, restriction acceptée par le mainteneur (DEC-264, DEC-315)** ; aucun `unsafe`)** : ce que l'hôte à conducteur change à la garantie de l'amendement 74 (g), et le réglage dont elle parle, renommé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Renvoi** : le réglage de l'amendement 74 (g) et de `core.md` amendement 65 point 13, `engine.service_only.event_sort_interval_us`, est renommé `event.sort_interval_us`, rangé avec `event.ring_capacity` et `event.max_subscriptions`, et tenu à jour par ce registre (`reglages.md` amendement 44, `core.md` amendement 66 point 4) ; ces deux amendements, validés, gardent l'ancien nom, de leur date. | §9 |
| 2 | **La garantie (g) dans l'hôte à conducteur** : une `event.read` qui attend un événement venu d'un autre fil reçoit sa réponse au plus un intervalle au repos ; en jeu, au plus jusqu'au retour du lot en cours, ou l'échéance la plus proche (`core.md` amendement 66 point 6). **Restriction** de l'amendement 74 (g) quand un lot est dehors : acceptée par le mainteneur (DEC-264), questionnaire du 2026-12-12 (DEC-315) ; la tenir coûterait environ 820 cycles de plus par seconde à 60 images par seconde (`core.md` amendement 66 point 6). Dans l'hôte sans piste, (g) est inchangée. | §3.7.3 |
| 3 | **La ligne du réglage dans la table du §9**, après `event.read_wait_max_ms` : | §9 |

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `event.sort_interval_us` | entier (32 bits) | 1 000, `machine = none` ; `reasoning` : la granularité d'une milliseconde des minuteries de tokio (`tokio::time::sleep`) | 100 à 100 000 (`EVENT_SORT_INTERVAL_US_LEAST`, `_MOST`) | µs | `global` ; projet, session ; `author` | au lot qui l'écrit | — |

