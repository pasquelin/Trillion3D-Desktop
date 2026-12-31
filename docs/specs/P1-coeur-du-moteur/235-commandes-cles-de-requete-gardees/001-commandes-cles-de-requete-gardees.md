# 235 — `commandes-L4f`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : l'hôte qui sert MCP lui-même garde ses clés de requête : GateHost accepte une clé (command

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-L4f` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`006-commandes-securite.md` §3.9.3](../007-commandes-et-pilotage/006-commandes-securite.md) ; hors du chemin de la première fenêtre)
- **Contenu** : **l'hôte qui sert MCP lui-même garde ses clés de requête** : `GateHost` accepte une clé (`command.call`) mais n'en garde aucune, si bien qu'un agent qui renvoie un appel après une attente expirée le ferait jouer deux fois ; il les garde selon la règle de la source d'appels (la clé en vol, ce qu'une clé garde, la borne en octets : points 28 à 30), avec `mcp.request_keys_kept` et `mcp.request_keys_bytes` déclarés comme leurs pareils `link.*` ; la page du manuel le dit. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main
- **Fichiers possédés** : `crates/t3dd_mcp/src/gate_host.rs` et ses essais ; les réglages `mcp.*` neufs ; `docs/help/en/commands-and-automation/mcp.md`
- **Dépend de** : `commandes-L3` (la table des clés de la source d'appels)
- **Critère de fin** : un appel renvoyé avec sa clé à l'hôte qui sert MCP lui-même n'est joué qu'une fois ; aucune allocation ni verrou sur le chemin d'une image
- **Tests et bancs portés** : `gate_host_call_again_with_its_key_runs_once` ; **pas lancé** : après la fusion de `commandes-L3`, derrière le chemin de la première fenêtre

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
