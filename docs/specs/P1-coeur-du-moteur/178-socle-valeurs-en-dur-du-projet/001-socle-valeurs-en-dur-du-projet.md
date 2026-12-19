# 178 — `levee-project`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_project : project. dérivé (dépendance t3dd_settings) ; les trois lignes du §9 ; read_

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-project`
- **Contenu** : `t3dd_project` : `project.*` dérivé (dépendance `t3dd_settings`) ; les trois lignes du §9 ; `read_block_bytes`, `lock_reopen_tries` en réglages ; le `clamp` retiré ; **la marque lit `descriptions` et `t3dd-test` l'allume** (le défaut de `core-L8`) ; `GAME_EDITION` lu du manifeste ; 17 constantes (`core.md` amendement [`023-l-audit-tout-est-reglable-du-socle-et-du-projet`](../001-socle-du-moteur-et-reglages/amendements/023-l-audit-tout-est-reglable-du-socle-et-du-projet.md) points 13 à 17). Taille estimée : 550 lignes. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main
- **Fichiers possédés** : `crates/t3dd_project/**`
- **Dépend de** : reprise de `core-LT5`
- **Critère de fin** : idem
- **Tests et bancs portés** : `test_output_without_descriptions_reads_absent`, `game_edition_read_from_engine_manifest`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
