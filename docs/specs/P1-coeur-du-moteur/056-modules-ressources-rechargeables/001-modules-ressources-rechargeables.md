# 056 — `modules-ressources-rechargees`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un module dit au registre des réglages qu'une de ses ressources est rechargée : aujourd'hu

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `modules-ressources-rechargees` (créé par le conducteur le 2026-12-10, conformité de `presentation-L1` ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)
- **Contenu** : **un module dit au registre des réglages qu'une de ses ressources est rechargée** : aujourd'hui seul le conducteur pousse `Reloaded` ; un réglage déclaré `reload(resource("…"))` ou `reload(module)` (ex. `present.layer_images`, `present.thread_class`) attend un rechargement que personne ne dit ; une voie dans le contrat des modules (`ModuleOpener` ou `ServiceContext`) pour dire `Reloaded { target }` une fois la ressource refaite ; amendements de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` à son départ
- **Fichiers possédés** : à fixer à son départ par amendement (`crates/t3dd_module/**`, `crates/t3dd_settings/**`, ses essais ; puis `t3dd_present` qui la prend)
- **Dépend de** : `presentation-L1` fusionné ; après les branches des doublons qui touchent `t3dd_module`
- **Critère de fin** : ses tests ; `tools/check.sh`
- **Tests et bancs portés** : une valeur neuve de `present.layer_images` est dite en vigueur une fois les surfaces refaites ; un module qui ne dit rien laisse la valeur en attente, lisible par `setting.pending.list` ; **fusionné le 2026-12-10 (`c30c4d817`)**

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
