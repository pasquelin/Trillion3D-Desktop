# 231 — `commandes-L4`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_mcp ; seconde passe : rmcp = "=3.12.0", McpHost, serveur minimal en plan B, tracepare

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-L4`
- **Contenu** : `t3dd_mcp` ; **seconde passe** : `rmcp = "=3.12.0"`, `McpHost`, serveur minimal en plan B, `traceparent`, accord pour un outil nouveau, suite officielle de conformité ; **troisième passe (demandes d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)** : `mcp_default_is_read_only` ; **passe de cohérence** : pages de `tools/list` pré-sérialisées, retenues par `prep-commandes-mcp-liste`, test `mcp_list_pages_prebuilt`
- **Fichiers possédés** : `crates/t3dd_mcp/**`
- **Dépend de** : `commandes-L1`, `L2` ; résultat de `prep-commandes-mcp-liste` (reçu : pages pré-sérialisées)
- **Critère de fin** : `parity_mcp_schemas`, `mcp_search_mode_under_8k`, entrée-sortie standard
- **Tests et bancs portés** : tests de la crate

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
