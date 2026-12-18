# Archive de l'état du projet — partie 1/19
Index : [ETAT-archive.md](001-etat-archive.md)

## Entrées closes de « Où on en est »

### 2026-12-06

- 2026-12-06 : **`core.md` amendement 35, `frame.md` amendement 32 et `commandes.md` amendement 49 validés par DEC-233** après trois lectures de conformité (la troisième : `.claude/worktrees/comptes-rendus/conformite/core-amendement-35-conformite-3-2026-12-05.md`, ses cinq moyens et cinq mineurs versés). Quatre défauts du socle corrigés par `core-L7b` (un réveil pour rien pendant que l'hôte des modules est prêté ; trois réveils perdus) ; une compilation finit toujours par une issue ; `engine.service_only.drain_retry_us` devient `engine.post_retry_us`, l'ancien nom lu par `renamed_from` ; une seule horloge par hôte ; le banc du réveil à drapeau (`B1F`, `B1F-store`) écrit par `core-L7b`, Q-W3 « à refaire » jusqu'à lui. `gpu.md` amendement 32 (transcription des amendements 25 à 31 dans le corps) écrit, brouillon. **Suite** : `core-L7b` reprend sur cette base dès que `tasks-fin-sans-blocage` est fusionné (il attend encore son banc de tir au calme).

- 2026-12-06 nuit : **`P1-audit-reglages` FUSIONNÉ** (`1abd1999d`, tête `fd75b2e5b`) : `SettingSetDecl::address`, la règle écrite une fois, huit appelants ; relecture complète propre au premier tour, conformité sans écart grave ni moyen (`.claude/worktrees/comptes-rendus/conformite/audit-reglages-conformite-finale-2026-12-06.md` : m1, une ligne de doc de `publish.rs` déjà trop longue avant le lot, laissée ; m2, l'essai privé retiré noté au message de fusion) ; contrôle complet passé sur `develop`. Aucun réglage neuf.

- 2026-12-06 : **`metal-pont-table-plate` prêt pour la relecture complète** (tête `ce8e4c5c9`, contrôle complet passé ; l'essai de minutage du journal `a_drain_refused_at_rest_is_posted_again` est tombé une fois, 3 réveils contre 2, puis a passé au second passage : hors du lot, suivi avec `core-L7b`, qui tient ce code). Critère d'ouverture relâché pour la seule table de la frontière, avec une marge mesurée sur la machine (`gpu.md` amendement 33 ligne 6, brouillon, à valider par DEC-233). Le garde de la frontière attrape une faute ajoutée exprès ; celui de la couche ne garde que sur une machine calme (écrit dans l'amendement). `gpu.objects.table_chunk_slots` reste (la réalisation le lit) : DEC-305 attend. À la fusion : regénérer la carte des crates (`t3dd_metal_bridge` dépend de `t3dd_alloc` et `t3dd_collections`). Relecture : tour 1, `simplify` en cours.

- 2026-12-06 : **DEC-305 : `gpu.objects.table_chunk_slots` retiré** (questionnaire du mainteneur, « Le retirer (Recommandé) ») : `metal-pont-table-plate` peut fusionner, la question au mainteneur est close.

