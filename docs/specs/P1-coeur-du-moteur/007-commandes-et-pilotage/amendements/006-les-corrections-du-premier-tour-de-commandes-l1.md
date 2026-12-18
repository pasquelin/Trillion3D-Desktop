# Les corrections du premier tour de `commandes-L1`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 6 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que les corrections du tour 1 de `commandes-L1` ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `BackgroundRunner::spawn` rend `Result<(), Box<SpawnRefused>>` (le travail refusé revient avec son erreur, pour rendre la place et répondre à l'appelant) | §3.4.2, §4 |
| 2 | `replay_logged_inputs(registry, log: &mut PlayLog, tick, world)` : le journal tient une place de résultat par voie, réservée d'avance (aucune allocation par action rejouée) | §3.16, §4 |
| 3 | `Registry::apply_settings` rend les chemins refusés (`CommandSettingsChanged`) ; `settings::PathRefusal::{of, check}` ; code `command.path_not_text` ; la façade appelle `check` à l'écriture du réglage | §3.18.7, §9 |
| 4 | entrent au §4 : `Registry::announce_replacement` (émet `command.catalog_changed`), `Registry::hold_history_share` (part de `history.max_total_bytes` par historique, au nœud S5), `PlayerTable::revision`, `CommandDecl::destructive` (seulement pour une commande `external`), `codes::GENERAL`, `CallsPage`, `SourceId::parse`, `Author::FIRST_PERSON`, `ExportResult.lost_calls` | §4 |
| 5 | la règle « envoyable par un système » vit une seule fois : `SystemSendable::TRACK_ONLY`, assertion constante de `run_sent` | §3.16 |
| 6 | la recherche replie `-ses` en `-se` après `us`, `is`, `as` (`statuses` et `status` → `statuse`), pour ne pas casser `releases`, `phases`, `cases` : pluriel et singulier se rejoignent | §3.12.2 |
| 7 | un script lu depuis un chemin refuse une ligne qui attend une confirmation (personne pour la donner) | §3.17 |
