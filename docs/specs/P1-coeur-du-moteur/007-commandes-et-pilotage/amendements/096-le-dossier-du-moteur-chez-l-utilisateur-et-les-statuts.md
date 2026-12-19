# Le dossier du moteur chez l'utilisateur et les statuts de sortie du terminal, écrits une fois

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 96 de cette spec.

**Précision, « Le dossier du moteur chez l'utilisateur et les statuts de sortie du terminal, écrits une fois plus bas »** — **Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.** (2026-12-14 ; jumeau de `core.md` `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3 et de `reglages.md` amendement 62 ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur ni commande neufs, aucun `unsafe` ; aucune dépendance externe neuve ; `t3dd_user_folders` devient une dépendance de `t3dd_command`, `t3dd_link` et `t3dd_cli`). Le statut et le bloc « Validation » ne changent pas.

| # | Changement | Section |
|---|------------|---------|
| 2 | **Les statuts de sortie du terminal** (§3.12.1) s'écrivent dans `t3dd_base::exit_status` (`core.md` `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3) ; `t3dd_cli` les écrit `exit_status::DONE`, `exit_status::USAGE`…, ses constantes `STATUS_*` retirées ; valeurs inchangées. **La règle commune d'un échec** s'écrit une fois, `t3dd_command::codes::failure_exit_status(code)` (public) : une commande inconnue ou des arguments refusés donnent `USAGE`, un appel refusé (`permission_denied`, `needs_confirmation`, `unavailable`, `unsupported_in_mode`, `module_off`, `module_absent`) `REFUSED`, le reste `FAILED` ; `t3dd_cli` (`code_status`) y ajoute `LINK` pour les codes du lien, `xtask` la prend telle quelle. Les fonctions qui donnent le statut d'une enveloppe s'appellent `envelope_status` (`t3dd_cli::terminal`, `xtask::commands`), pour ne plus porter le nom du module `exit_status`. **La différence voulue, gardée** : une réponse encore en attente (`pending`) termine le terminal sur `DONE` (un travail accepté), et l'outillage sur `FAILED` (un appel de l'outil va à son terme avant de répondre) | §3.12.1 |
| 3 | **Ce qui change de visible** : rien. **Coût** : aucun | — |

**État de l'art (DEC-313)** : sans algorithme. **Défauts évités** : D14 ; les autres sans objet.
