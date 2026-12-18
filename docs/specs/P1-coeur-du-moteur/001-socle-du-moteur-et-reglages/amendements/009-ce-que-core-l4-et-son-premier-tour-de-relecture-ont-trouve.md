# Ce que `core-L4` et son premier tour de relecture ont trouvé

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 9 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : ce que le lot `core-L4` et son premier tour
de relecture ont trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `reader(&self) -> RingReader<'_, R>` empêchait d'écrire tant qu'un lecteur vivait : Rust refuse `push(&mut self)` pendant cet emprunt | `RingReader<R>` sans durée de vie : il partage la mémoire de l'anneau par un `Arc` créé une fois, se clone et part sur tout fil ; aucun coût de plus par lecture ; c'est de l'infrastructure, pas une donnée de jeu | §3.4, §4 |
| 2 | « le lecteur recommence » quand un enregistrement change pendant sa lecture | il passe au suivant : avec un seul écrivain, un enregistrement écrasé ne revient jamais, et recommencer rendrait le même refus | §3.4 |
| 3 | la file un-à-un n'avait qu'un type | `SpscRing::new(capacité)` rend le bout qui pousse et `SpscConsumer`, le bout qui reçoit, pour les envoyer sur deux fils sans `unsafe` (la forme que `frame.md` emploie) | §4 |
| 4 | `t3dd_collections` ne dépendait pas de `t3dd_alloc`, et ses données partagées n'étaient pas alignées | la dépendance du §3.1 (`base ← alloc ← collections`) ; les fragments de la table des noms et le mot `newest` de l'anneau prennent `CacheAligned`, seuls sur leur ligne | §3.1, §3.4 |
| 5 | `install_hash_seed` ne disait pas si elle avait pris | le premier appel gagne ; `hash_seed_installed()` le dit ; la façade le vérifie après l'étape 1 et signale une table de noms créée avant (L7) | §3.4, §3.7, §4 |
| 6 | des éléments publics utiles aux commandes `name.*` et au journal n'étaient pas au §4 | entrent au §4 : `NameId::raw`, `from_raw`, `text` ; `InternedNames`, `NameError`, `NameStatus`, `name_status`, `NameSettingsValues`, `apply_name_settings`, `DEFAULT_NAME_MAX_BYTES`, `rules::intern_shards_rule`, `INTERN_SHARDS_MAX` ; les codes `name.too_long`, `name.table_full` ; `SeededHasher`, `FastSet`, `SeededSet` ; `RingRead`, `ReadAfter`, `MAX_RECORD_WORDS` ; `ContentHash::of`, `write_text`, `parse`, `CONTENT_HASH_BYTES`, `CONTENT_HASH_TEXT_BYTES` ; `Ones` | §4 |
| 7 | l'écart entre emplacements de l'anneau (un mot de plus que l'enregistrement) et la mise à zéro d'un tampon de 32 mots à chaque écriture et lecture n'étaient pas chiffrés | `bench/journal` (L9) les mesure ; un emplacement aligné sur la ligne de cache doublerait la mémoire du journal, il ne s'adopte que si la mesure le justifie | §12, §13 |
