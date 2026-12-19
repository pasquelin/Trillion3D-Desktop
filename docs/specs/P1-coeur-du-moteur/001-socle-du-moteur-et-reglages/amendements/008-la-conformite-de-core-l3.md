# La conformité de `core-L3`

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 8 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : la conformité de `core-L3`. Le statut et le
bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | des éléments publics de `t3dd_alloc`, utiles à la façade, n'étaient pas au §4 | entrent au §4 : `DeviceClass` ; `declare_account`, `accounts`, `tagged_bytes`, `account_events`, `AccountsFull` ; `PressurePoll`, `PressureReading`, `PressureSource`, `PressureThresholds`, `pressure_parts` ; les choix des réglages (`ArenaRetention`, `TrimOnPressure`, `ReleaseOn`, `Prefault`, `HugePages`, `DirectMinBytes`), les constantes `DEFAULT_*`, `arena_policy_in_force`, `direct_buffer_policy_in_force` ; le module `rules` (une règle par réglage dérivé) ; `HugePageAdvice`, `DirectBufferError`, `TrimReport`, `NudgeReport`, `ReleaseUnavailable`, `check_allocator_release`, `memory_returns_to_system` ; `CacheLineLarger`, `FALLBACK_PAGE_BYTES`, `CACHE_ALIGNMENT_BYTES`, `AllocatorInfo` ; `PoolLimits::for_type<T>` (générique, dans la crate du pool qu'il dimensionne) ; `WorkerArena::set_policy` et `stats`, `TaskScratch::vec_with_capacity`, `Pool::len`, `capacity_slots`, `stats`, `slot_bytes`, `DirectBuffer::release`, `is_direct`, `huge_page_advice` | §4 |
| 2 | `TaskScratch::alloc` acceptait un type à destructeur, qui ne tournerait jamais | refusé à la compilation (`needs_drop`), comme `ScratchVec::into_slice` | §4, §6.1 |
| 3 | `MemoryStatus` devait porter le rapport de l'allocateur, les étiquettes, les arènes et les pools | `memory.status` se compose dans la façade (L7) à partir de `memory_status`, `allocator_info`, `accounts()`, `ArenaStats` et `PoolStats` ; `t3dd_alloc`, sous `t3dd_journal`, ne compose pas la réponse | §4, §9, §14 (L7) |
| 4 | la croissance d'un pool devait laisser « un avertissement au journal », que `t3dd_alloc` ne peut pas écrire | le propriétaire du pool relit `stats().growths` à son point de service et journalise la croissance avec le nom du pool ; `PoolFull` et `LayoutNeedsRefuse` se nomment par le propriétaire qui les reçoit | §6.2 |
