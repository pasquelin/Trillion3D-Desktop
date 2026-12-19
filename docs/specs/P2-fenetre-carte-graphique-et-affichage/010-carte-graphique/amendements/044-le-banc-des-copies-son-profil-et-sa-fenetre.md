# Le banc des copies : son profil et sa fenêtre

Spec : [`001-gpu-sommaire-et-validation.md`](../001-gpu-sommaire-et-validation.md) · amendement 44 de cette spec.

**Précision, « Le banc des copies : son profil et sa fenêtre » (2026-12-08 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-08 ; amendement de précision : aucune promesse retirée (DEC-264), aucun réglage, aucun code du moteur, aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.**

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (**précise** le amendement [`034-l-audit-du-code-encodage-historique-des-heures`](034-l-audit-du-code-encodage-historique-des-heures.md) ligne 1 (f)) **Le profil du banc des copies est `game-release`, pas `bridge-alloc`.** `bridge-alloc` est un profil de développement sans assertions de débogage, fait pour les essais d'allocation ; la règle de mesure 3 (`docs/regles/05-criteres-chiffres.md`) veut le profil release. `game-release` (le profil du jeu livré, qui déroule la pile, DEC-204) n'a pas non plus d'assertions de débogage ; c'est celui des bancs `bench/ordonnanceur` et `bench/gpu-plan` (`PINNED_GAME_RELEASE` de `bench_runner`). | `bench/gpu-encodage-copies` |
| 2 | (**précise** le amendement [`034-l-audit-du-code-encodage-historique-des-heures`](034-l-audit-du-code-encodage-historique-des-heures.md) ligne 2 (c) et le amendement [`043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34`](043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34.md) point (5)) **Le cas de la ligne 2 (c) passe par une fenêtre, pas par une surface hors écran.** La réalisation de Metal ne fait pas de surface hors écran ; le tour passe donc par `GpuSurface` seul, sur une fenêtre de 256 × 256 pixels avec un lien d'affichage, chaque appel de `link_update`, `acquire` et `present` chronométrés, le sommeil jamais compté. Sans écran (endormi, verrouillé, fenêtre cachée), cette forme est écrite « non mesuré » et les deux autres se mesurent seules. | `bench/gpu-encodage-copies` |
