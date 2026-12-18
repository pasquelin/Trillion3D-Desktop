# Ce que la fin de `commandes-L4` a laissé ouvert

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 26 de cette spec.

**Précision (2026-11-24, validé par DEC-233)** : ce que la fin de `commandes-L4` a laissé ouvert. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | toute commande qui attend sur demande (`job.wait`, `event.read` avec `wait_ms`, et toute commande à venir qui porte une attente) est servie hors de la boucle de lecture, dans la borne `mcp.followed_jobs` ; au-delà, elle est servie tout de suite avec une attente nulle : une attente ne bloque jamais les autres requêtes ; écrit par `commandes-L4` | §3.3 |
| 2 | `McpHost` prend `&self` et est `Send + Sync` (le serveur appelle l'hôte de plusieurs fils) ; `commandes-L6` sert les échanges HTTP de `answer_http` sans tenir de verrou pendant une attente | §4, §14 |
| 3 | plan B : si la sortie casse, le serveur s'arrête quand l'entrée se ferme (le fil de lecture ne s'interrompt pas sans `unsafe` ; un client parti ferme les deux) | §3.3 |
| 4 | le schéma de l'enveloppe de réponse marque `error.message` et `error.hint` non fiables quand ils citent des données, comme le bloc texte MCP ; écrit par `commandes-L4` dans `t3dd_command` (exception à la propriété des lots déjà fusionnés) | §3.3, §14 |
| 5 | `t3dd_profiling` gagne `CpuZone::attach_text(&self, &str)` et `ZONE_TEXT_MAX_BYTES` (1 024 octets, coupé au dernier bord de caractère) ; profileur éteint, fonction vide prouvée par `zero_cost` | §3.3, point 6 du amendement [`025-l-ecriture-de-commandes-l4-la-surface-mcp`](025-l-ecriture-de-commandes-l4-la-surface-mcp.md) |
