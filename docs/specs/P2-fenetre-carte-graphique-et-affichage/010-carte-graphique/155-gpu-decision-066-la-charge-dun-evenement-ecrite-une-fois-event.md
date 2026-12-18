# gpu — amendement 66
Index : [gpu.md](001-gpu-sommaire-et-validation.md) · [amendements](../../P2/010-gpu/README.md)

**Amendement 66, « La charge d'un événement, écrite une fois : `EventWords` »** — **Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.** (2026-12-14 ; écrit par l'implémenteur de `lot/doublons-43-charge-evenements`, parti de `develop` à `c01245411`, pour la chasse aux doublons (décision du mainteneur : réunir les dix types de la charge d'un événement) ; numéro vérifié libre le 2026-12-14 sur `develop`, sur toutes les branches locales et dans tous les arbres de travail ; jumeau de `commandes.md` amendement 100, qui dit le type commun, la liste des dix copies, l'état de l'art (DEC-313) et ce qui ne change pas de visible, et de `presentation.md` amendement 38 ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur, commande ni dépendance neufs, aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`GpuEventWords` (`gpu.event_words`) est retiré** (`crates/t3dd_gpu/src/commands/memory.rs`) ; `gpu.memory.pressure_changed`, `gpu.memory.trimmed` et `gpu.epoch_stalled` nomment `t3dd_command::EventWords` (`event.words`), la charge commune de tous les sujets (`commandes.md` amendement 100). Ce que l'amendement 10 (ligne 200) et l'amendement 26 (point 2) disaient du type `GpuEventWords` vaut pour `EventWords` : la disposition des six mots de chaque sujet, que disait sa documentation, passe dans un paragraphe `///` de son sujet, une seule fois ; les trois sujets s'écrivent sans type, `EventWords` étant la charge par défaut (`commandes.md` amendement 100, point 2) ; l'alias privé `EventWords` de `crates/t3dd_gpu/src/memory/serve.rs`, qui portait le nom du type commun pour les mots bruts, cède la place à `t3dd_command::EventPayload` (même amendement, point 10) | §9 |
| 2 | **Ce qui change de visible : rien.** MCP et UTCP ne montrent pas le schéma de la charge d'un sujet (`event.list_topics` ne rend que son nom, son résumé et ses abonnés) ; les mots ne changent pas. **Coût** : aucun pendant le jeu ; le binaire porte une description de type de moins | §9 |
| 3 | **Essai** : `the_topics_of_the_module_enter_the_registry` (`crates/t3dd_gpu/src/module/tests.rs`) attend `event.words` | — |

**État de l'art (DEC-313)** : voir `commandes.md` amendement 100.


