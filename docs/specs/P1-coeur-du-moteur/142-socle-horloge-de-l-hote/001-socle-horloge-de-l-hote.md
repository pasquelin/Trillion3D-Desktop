# 142 — `base-horloge-hote`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : l'étape web-target repasse, sans aucune permission dans le code : l'analyse du web pose un

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `base-horloge-hote` (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`016-l-etape-web-target-une-crate-compilee-deux-fois`](../008-modules-et-compilation/amendements/016-l-etape-web-target-une-crate-compilee-deux-fois.md))
- **Contenu** : **l'étape `web-target` repasse**, sans aucune permission dans le code : l'analyse du web pose une condition de compilation à elle (`t3dd_web_analysis`) ; dans `t3dd_base`, le côté hôte de l'horloge monotone et de la date porte, sous cette condition et celle de l'hôte, une attente écrite avec sa raison (`#[expect]`) là où il appelle ce que les listes du web refusent ; rien ne change pour le navigateur ni hors de cette étape ; l'analyse refuse aussi une attente qui n'est plus remplie ; le manuel de l'étape le dit. Aucun nombre en dur
- **Fichiers possédés** : `crates/t3dd_base/src/time.rs`, `crates/t3dd_base/src/wall.rs` ; `xtask/src/features.rs` (la condition que l'analyse pose, son test) ; le `Cargo.toml` de l'espace de travail (la déclaration de la condition) ; `docs/help/en/tools/workspace-tools.md` (le paragraphe de l'étape)
- **Dépend de** : aucune ; avant la porte
- **Critère de fin** : `tools/check.sh web-target` ; `tools/check.sh`
- **Tests et bancs portés** : l'étape `web-target` elle-même

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
