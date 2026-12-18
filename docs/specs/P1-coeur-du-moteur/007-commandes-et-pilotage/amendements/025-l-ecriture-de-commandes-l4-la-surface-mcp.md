# L'écriture de `commandes-L4` (la surface MCP)

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 25 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que l'écriture de `commandes-L4` (la surface MCP) a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | en mode `search`, les outils épinglés ne portent pas d'`outputSchema` (MCP le permet) : l'appel initial reste sous 8 Kio ; un outil trouvé par la recherche porte le sien ; `mcp_search_mode_under_8k` est actif | §3.3 |
| 2 | la confirmation par saisie (elicitation) montre le plan et le jeton de confirmation, sans confirmer elle-même : une personne confirme par `t3dd confirm` ou par l'interface (MCP n'a jamais la portée `approve`) | §3.3, DEC-210 |
| 3 | l'extension `io.modelcontextprotocol/tasks` est servie par `commandes-L6`, avec le lien de l'hôte ; jusque-là, et pour un client qui ne la connaît pas, le repli est le ticket de travail puis `job.wait` | §3.3 |
| 4 | `notifications/cancelled` d'un appel qui a lancé un travail envoie `job.cancel` : la connexion suit au plus `mcp.followed_jobs` travaux (réglage neuf : entier, défaut 64, bornes 1 à 4 096 ; un de plus oublie le plus ancien suivi, sans l'annuler, et le compte) ; un `job.wait` long ne bloque pas le serveur : il est servi hors de la boucle de lecture, dans la même borne | §3.3, §9.4 |
| 5 | `rmcp` sert l'entrée-sortie standard ; HTTP (`/mcp`) est servi par le serveur à nous (`answer_http`), branché par `commandes-L6` (pas de dépendance `http` ni `http-body-util`) | §3.3, §10 |
| 6 | le contexte de trace (`traceparent`) entre dans la zone du profileur : `t3dd_profiling` gagne une fonction qui attache un court texte à une zone ouverte, sans allocation quand le profileur est éteint (écrite par `commandes-L4`, exception) ; test `trace_context_reaches_profiler_zone` | §3.3 |
| 7 | l'API du §4 : `McpServer::new(Box<dyn McpHost>, McpSettings)`, puis `serve_rmcp`, `serve_lines` et `answer_http` ; le trait `McpHost` (version du catalogue, catalogue, appel) remplace `CommandPort`, et `commandes-L6` l'implémente sur le lien de l'hôte ; les défauts et bornes des réglages `mcp.*` sont des constantes publiques de `t3dd_mcp`, que `commandes-L6` déclare ; un message d'erreur qui cite un texte venu de données (une ligne de fichier) est marqué non fiable comme le reste | §4, §9.4 |
