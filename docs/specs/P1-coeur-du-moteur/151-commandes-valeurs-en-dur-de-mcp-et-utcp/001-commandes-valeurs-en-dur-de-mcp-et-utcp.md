# 151 — `levee-mcp-utcp`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_mcp, t3dd_utcp : McpSettings dérivé (dépendance t3dd_settings), défauts et bornes dan

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-mcp-utcp`
- **Contenu** : `t3dd_mcp`, `t3dd_utcp` : `McpSettings` dérivé (dépendance `t3dd_settings`), défauts et bornes dans les attributs, `mcp.exposure`, `mcp.text_mirror`, `mcp.domains` compris (M3, `commandes.md` amendement [`031-l-audit-tout-est-reglable-du-groupe-des-commandes`](../007-commandes-et-pilotage/amendements/031-l-audit-tout-est-reglable-du-groupe-des-commandes.md) point 14) ; M2 (point 15) ; `mcp.pipe_bytes`, `mcp.pending_lines` (M9, point 16) ; 30 constantes (point 17). Taille estimée : 400 lignes. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main
- **Fichiers possédés** : `crates/t3dd_mcp/**`, `crates/t3dd_utcp/**`
- **Dépend de** : `levee-base`
- **Critère de fin** : idem
- **Tests et bancs portés** : tests des deux crates ; `parity_mcp_schemas`, `mcp_default_is_read_only`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
