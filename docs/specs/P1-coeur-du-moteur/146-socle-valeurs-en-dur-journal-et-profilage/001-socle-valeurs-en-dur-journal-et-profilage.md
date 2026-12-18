# 146 — `levee-journal-collections-profiling`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_journal, t3dd_collections, t3dd_profiling : 22 réglages en Setting default et Setting

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-journal-collections-profiling`
- **Contenu** : `t3dd_journal`, `t3dd_collections`, `t3dd_profiling` : 22 réglages en `Setting default` et `Setting bound`, les facteurs de la règle des anneaux (3 neufs) ; les `clamp` retirés (É5, É11) ; `profiling.zone_text_max_bytes` en réglage de build (É8) et les options de `t3dd_profiling` lisibles comme réglages de build (`core.md` amendement [`023-l-audit-tout-est-reglable-du-socle-et-du-projet`](../001-socle-du-moteur-et-reglages/amendements/023-l-audit-tout-est-reglable-du-socle-et-du-projet.md) point 7) ; 21 constantes. Taille estimée : 300 lignes. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main
- **Fichiers possédés** : `crates/t3dd_journal/**`, `crates/t3dd_collections/**`, `crates/t3dd_profiling/src/**` (fichiers de `core-LT`, que la reprise de `core-LT5` ne touche pas)
- **Dépend de** : `levee-base`
- **Critère de fin** : idem
- **Tests et bancs portés** : tests des trois crates ; `zero_cost` de `t3dd_profiling`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
