# La conformité de `core-L5`

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 15 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : ce que la conformité de `core-L5` a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4 : les codes `journal.observer_already_set`, `journal.thread_without_ring`, `journal.channels_already_frozen`, `journal.channel_declared_twice`, `journal.channel_unknown` ; `settings::level_for_host` ; cachés et réservés à la macro, le trait `SubjectHandle` et la macro `journal_site!` ; les méthodes de `JournalSite` (`new`, `is_enabled`, `level`, `channel`, `format`, `file`, `line`), de `JournalLevel` (`ALL`, `as_str`, `from_text`), `JournalFilter::ALL`, `JournalSettingsValues::with_rules`, les méthodes de `JournalChannel`, `JournalEntry` et `JournalGap`, et les champs de `ReadReport` et `DrainReport`. Les constantes de la règle du budget restent internes ; seule `rules::journal_budget_rule` est publique | §4 |
| 2 | le journal prend trois verrous, aucun sur le chemin d'un écrivain qui a son anneau ni dans une image : la remise au service du bout qui lit l'anneau d'un fil, à son inscription (relâché avant que l'anneau soit visible, jamais attendu) ; l'état du service, pris sans attendre par le vidage ; la demande de fichier | §3.5 |
| 3 | sans réglage appliqué, le premier anneau prend le plancher de la règle du budget au lieu de lire la mémoire permise dans le fil qui écrit ; la façade (L7) applique les réglages du journal avant de créer tout fil du moteur | §3.5, §3.7 |
| 4 | un fil sans anneau est noté par la constante publique `NO_THREAD` (0), qui porte aussi les pertes d'un fil terminé dans un trou | §3.5, §4 |
| 5 | les cases de l'anneau d'un écrivain sont alignées sur la ligne de cache (`RingSlot`, un enregistrement dans `CacheAligned`) : jamais deux enregistrements sur une ligne. Un anneau minimal qui fait dépasser le budget est dit par l'avis `RING_PAST_BUDGET` (warning, canal `journal`), à côté de l'avis « anneau réduit » | §3.5 |
