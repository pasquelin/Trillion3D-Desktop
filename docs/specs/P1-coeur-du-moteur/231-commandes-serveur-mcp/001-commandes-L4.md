# 231 — `commandes-L4`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_mcp ; seconde passe : rmcp = "=3.11.0", McpHost, serveur minimal en plan B, tracepare

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/029-lots-lignes-de-tableau-id.md`

- **Id** : `commandes-L4`
- **Contenu** : `t3dd_mcp` ; **seconde passe** : `rmcp = "=3.11.0"`, `McpHost`, serveur minimal en plan B, `traceparent`, accord pour un outil nouveau, suite officielle de conformité ; **troisième passe (demandes d'`ecs.md`, `scene.md`, `commandes.md`, `reglages.md`)** : `mcp_default_is_read_only` ; **passe de cohérence** : pages de `tools/list` pré-sérialisées, retenues par `prep-commandes-mcp-liste`, test `mcp_list_pages_prebuilt`
- **Fichiers possédés** : `crates/t3dd_mcp/**`
- **Dépend de** : `commandes-L1`, `L2` ; résultat de `prep-commandes-mcp-liste` (reçu : pages pré-sérialisées)
- **Critère de fin** : `parity_mcp_schemas`, `mcp_search_mode_under_8k`, entrée-sortie standard
- **Tests et bancs portés** : tests de la crate

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
