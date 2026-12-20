# 145 — `levee-alloc`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_alloc : 23 réglages en Setting default et Setting bound (É1) ; les facteurs des règle

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-alloc`
- **Contenu** : `t3dd_alloc` : 23 réglages en `Setting default` et `Setting bound` (É1) ; les facteurs des règles en réglages (9 neufs, `core.md` amendement [`023-l-audit-tout-est-reglable-du-socle-et-du-projet`](../001-socle-du-moteur-et-reglages/amendements/023-l-audit-tout-est-reglable-du-socle-et-du-projet.md) point 2) ; `memory.unread_total_bytes` (É7) ; les bornes du plafond de classe (É4) ; plus de `clamp` (É5, É11) ; `memory.pool.layout` dans les valeurs ; 21 constantes ; les copies d'unités retirées. Taille estimée : 450 lignes. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main
- **Fichiers possédés** : `crates/t3dd_alloc/**` ; exception : la ligne d'appel de `arena_initial_rule` et sa ligne `use` dans `crates/t3dd_tasks/src/participant/scheduler.rs`
- **Dépend de** : `levee-base`
- **Critère de fin** : idem
- **Tests et bancs portés** : tests de la crate ; `memory_budget_follows_device_class` sans relèvement silencieux

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
