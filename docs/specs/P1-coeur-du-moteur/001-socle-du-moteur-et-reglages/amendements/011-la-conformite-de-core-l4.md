# La conformité de `core-L4`

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 11 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : ce que la conformité de `core-L4` a
trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | la réponse à Q-4 disait que toutes les collections de `t3dd_collections` acceptent une arène ; `BitSet` garde ses mots dans un `Vec` | la réponse est bornée : les tables (`FastMap`, `SeededMap`) acceptent une arène par `allocator-api2` ; `BitSet` est un conteneur durable de l'allocateur global, et celui qui s'en sert à chaque image le garde et le vide (sa capacité reste) au lieu de le recréer. Un paramètre d'allocateur en ferait un générique d'API publique entre crates (règle 07), sans gain tant qu'aucun usage chaud ne le demande | §2 (Q-4), §4 |
| 2 | des éléments publics n'étaient ni au §4 ni dans un amendement | entrent au §4 : `BitSet` et ses méthodes (`new`, `with_capacity`, `capacity`, `insert`, `remove`, `contains`, `clear`, `len`, `is_empty`, `iter` qui rend `Ones`, `union_with`, `intersect_with`, `difference_with`, `is_subset`, `is_disjoint`) ; `NameSettingsValues::with_rules` ; `codes::ALL` (même convention que `t3dd_base` et `t3dd_alloc`) ; les méthodes des files et anneaux : `SequencedRing::new`, `newest`, `capacity` ; `RingReader::get`, `read_after`, `newest`, `capacity` ; `BoundedQueue::new`, `push`, `pop`, `len`, `is_empty`, `capacity` ; `SpscRing::push`, `free_slots`, `is_abandoned`, `capacity` ; `SpscConsumer::pop`, `peek`, `len`, `is_empty`, `is_abandoned`, `capacity` | §4 |
| 3 | le bloc du §4 montrait encore `reader(&self) -> RingReader<'_, R>` et un `SpscRing` d'un seul type | le bloc suit le amendement [`009-ce-que-core-l4-et-son-premier-tour-de-relecture-ont-trouve`](009-ce-que-core-l4-et-son-premier-tour-de-relecture-ont-trouve.md) : `RingReader<R>` sans durée de vie, `SpscRing` et `SpscConsumer` | §4 |
| 4 | la ligne `blake3` du §10 ne citait pas `cpufeatures`, que sa chaîne tire | ajoutée, MIT OR Apache-2.0, liste blanche | §10 |
