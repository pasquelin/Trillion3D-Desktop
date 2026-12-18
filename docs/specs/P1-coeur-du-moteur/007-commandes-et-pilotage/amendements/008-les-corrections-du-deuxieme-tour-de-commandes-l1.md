# Les corrections du deuxième tour de `commandes-L1`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 8 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que les corrections du tour 2 de `commandes-L1` ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `StorageBackend::write_locked` (méthode obligatoire : créer, verrouiller et écrire le temporaire par le même handle) ; `StorageCalls::write_holding_lock` remplace `hold_lock` | §3.6, §4 |
| 2 | entrent au §4 : `WrittenFiles.copies_left` (copies anciennes restées, avertissement `io_failed`), `ResumeOutcome::batch_token` (le numéro du lot et le jeton du processus, en deux mots), `HistoryStore::group_numbered`, `Registry::admit_scopes` (classe et `admin` seulement, vérifiés par ligne avant le départ d'un script) | §3.6, §3.9, §3.17, §4 |
| 3 | une perte dans un anneau d'événements est une marque numérotée à sa place ; chaque lecteur la rencontre une fois | §3.10 |
| 4 | nom d'un point de reprise : `{naissance:016x}-{jeton:032x}-{travail}.ckpt` (la naissance, tirée une fois par travail, ordonne le ménage par âge) | §3.4 |
| 5 | `ExportResult.lost_calls` est un maximum : l'anneau ne garde rien d'un appel perdu, donc pas sa source ; 0 quand `from` est au plus ancien appel gardé ou après | §3.17 |
| 6 | la table des gestes publiée a des places pour la borne maximale de `gesture.max_open` ; un changement du réglage ne retaille jamais ce que lisent les lecteurs | §3.8 |
