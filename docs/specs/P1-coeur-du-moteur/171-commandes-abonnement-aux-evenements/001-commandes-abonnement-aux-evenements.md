# 171 — `commandes-abonnement-lecture`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un agent qui observe s'abonne aux événements pour sa propre lecture : event.subscribe et e

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-abonnement-lecture` (`commandes.md` amendement [`035-un-agent-qui-observe-s-abonne-aux-evenements`](../007-commandes-et-pilotage/amendements/035-un-agent-qui-observe-s-abonne-aux-evenements.md), DEC-244, 2026-11-27)
- **Contenu** : **un agent qui observe s'abonne aux événements pour sa propre lecture** : `event.subscribe` et `event.unsubscribe` en classe `observe` (un abonnement ne lie que sa connexion ; celui d'une autre connexion refusé comme inconnu) ; le serveur MCP tient un abonnement du moteur par sujet suivi, rendu à la dernière souscription et à sa fin ; la borne `event.max_subscriptions` refusée par son nom ; le manuel dit ce qui devient vrai
- **Fichiers possédés** : `crates/t3dd_command/src/commands.rs` (la seule classe des deux commandes, et ce qui lie un abonnement à sa connexion s'il y manque), ses tests ; `crates/t3dd_mcp/src/subscriptions.rs`, `crates/t3dd_mcp/tests/surface.rs`, `docs/help/en/commands-and-automation/mcp.md`
- **Dépend de** : `commandes-L4c` fusionné
- **Critère de fin** : ses tests ; rien de plus à la publication d'un événement que ce que le §3.7.3 écrit ; aucune allocation par événement ; aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers
- **Tests et bancs portés** : `an_observe_connection_subscribes_for_itself`, `unsubscribe_of_another_connection_is_refused`, `a_subscribed_subject_keeps_its_events`, `the_last_unsubscribe_returns_the_engine_subscription`, `the_engine_bound_refuses_a_subscription`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
