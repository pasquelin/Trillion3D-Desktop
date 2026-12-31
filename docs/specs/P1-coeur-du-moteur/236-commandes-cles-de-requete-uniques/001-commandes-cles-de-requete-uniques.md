# 236 — `commandes-cles-de-requete-uniques`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : les clés de requête à un seul endroit : la mémoire d'une réponse à clé gardée là où la rép

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-cles-de-requete-uniques` (créé par le conducteur le 2026-12-08, relecture de `commandes-L4f` ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`006-commandes-securite.md` §3.9.3](../007-commandes-et-pilotage/006-commandes-securite.md))
- **Contenu** : **les clés de requête à un seul endroit** : la mémoire d'une réponse à clé gardée là où la réponse naît (`t3dd_command`, `CallSource`), non dans chaque hôte ; une seule fabrique du refus d'un rappel (`busy`), de la réponse sans JSON et de l'enveloppe courte, mesurée avec la taille d'en-tête de l'hôte en paramètre (0 pour MCP), que `t3dd_link` (`src/endpoint.rs`) et `t3dd_mcp` (`src/gate_host.rs`) prennent ; un seul code de réponse trop longue (`link.answer_too_large` rejoint celui de `t3dd_command`) ; une seule paire de réglages `request_keys_*` pour MCP et le lien, réglable à chaud ; aucun nombre en dur ; les deux doublons laissés par `commandes-L4f` réunis : la lecture du délai conseillé (`Registry::retry_after_ms` face à celle de `src/gate.rs`) et la borne d'une attente (`Registry::joined_wait` face à `deadline_within` de `src/jobs.rs`) ; le lien et MCP alignés sur le code d'une réponse trop longue, le délai du refus `busy` d'un rappel et l'attente bornée par `wait_ms` du rappel rattaché à un premier appel en cours (l'ancien texte `056-l-hote-qui-sert-mcp-lui-meme-garde-ses-cles-de-requete` (archive) point 6)
- **Fichiers possédés** : `crates/t3dd_command/src/envelope.rs`, le fichier de `CallSource`, `crates/t3dd_link/src/endpoint.rs`, `crates/t3dd_mcp/src/gate_host.rs`, leurs réglages et leurs essais, `docs/help/en/commands-and-automation/{mcp.md,link.md}` ; à fixer à son départ par amendement ; `crates/t3dd_command/src/gate.rs` et `src/jobs.rs` pour ces seuls doublons
- **Dépend de** : `commandes-L4f` et `commandes-L15` fusionnés
- **Critère de fin** : leurs essais ; aucune allocation de plus sur le chemin d'une réponse sans clé ; `tools/check.sh`
- **Tests et bancs portés** : les essais des clés de requête du lien et de MCP (recalés là où la règle voulue change : le code `command.answer_too_large` et sa borne en octets, le registre aux octets les plus bas, `HOT_CHANGES` 10 → 8 ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`006-commandes-securite.md` §3.9.3](../007-commandes-et-pilotage/006-commandes-securite.md)) ; un essai qui prouve une seule écriture de chaque refus (`each_refusal_of_a_key_is_written_once`) ; **fusionné le 2026-12-09** : trois tours de relecture complète, conformité et ses retouches, `tools/check.sh` passé en entier

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
