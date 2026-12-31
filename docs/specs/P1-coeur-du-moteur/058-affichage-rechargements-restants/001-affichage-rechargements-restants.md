# 058 — `present-rechargements-restants`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : present dit rechargées ses deux autres cibles : present.thread_class (cible present_thread

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `present-rechargements-restants` (créé par le conducteur le 2026-12-10, relecture de `modules-ressources-rechargees` ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `050-un-module-dit-qu-une-de-ses-ressources-est-rechargee` (archive) point 9)
- **Contenu** : **`present` dit rechargées ses deux autres cibles** : `present.thread_class` (cible `present_thread`) et `present.fallback_refresh_hz` (cible `module`) attendent aujourd'hui pour toujours ; les prendre, c'est relancer les fils de présentation ou réajouter les étages, au coût d'images à mesurer et à borner ; amendement de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` à son départ
- **Fichiers possédés** : à fixer à son départ (`crates/t3dd_present/**`, ses essais)
- **Dépend de** : `modules-ressources-rechargees` fusionné
- **Critère de fin** : ses tests ; `tools/check.sh`
- **Tests et bancs portés** : une valeur neuve de chacun des deux réglages est dite en vigueur une fois les fils ou les étages refaits ; **FUSIONNÉ** le 2026-12-11 (`01924d57f`) : trois tours de relecture complète, conformité versée, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 28 et `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` 61 validés (DEC-233) ; fichiers touchés hors de la ligne, justifiés à l'ancien texte `028-present-thread-class-et-present-fallback-refresh-hz-pris` (archive) point 9 et à l'ancien texte `061-un-fil-dedie-repose-sa-classe-depuis-son-corps` (archive) : `t3dd_tasks/src/threads.rs`, `t3dd_platform/src/conformance.rs` et `display.rs` (aides d'essai), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/help/en/scheduler/scheduler.md` ; contrôle complet vert sauf les trois essais de `l7b_host` déjà rouges sur `develop` sous charge (famille de l'ouvrier de l'attente, lot `moteur-essais-sous-charge`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
