# Ce que `core-L3` et son premier tour de relecture ont trouvé

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 7 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : ce que le lot `core-L3` et son premier tour de
relecture ont trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `PoolFull` perdait la valeur refusée | `PoolFull<T>` la rend à l'appelant | §4 |
| 2 | les types que la façade passe à la crate et qui répondent aux commandes n'étaient pas au §4 | entrent au §4 : `MemorySettingsValues`, `MemoryRuleFacts`, `ArenaPolicy`, `DirectBufferPolicy`, `apply_memory_settings`, `PressureWatcher`, `request_trim`, `AllocatorRelease`, `PoolSizing`, `PoolStats`, `ArenaStats`, `AccountStats`, `AllocatorChoice`, `InstalledAllocator`, `allocator_info`, `memory_status`, les constructeurs `with_policy`, `DEFAULT_POOL_LAYOUT` et `MemorySettingsValues::nudge_after` | §4 |
| 3 | §9 bornait les pools par `memory.allowed_bytes`, §3.16 et §12 par le budget | le budget (`memory.budget_bytes`) ; sur un ordinateur, les deux sont égaux | §9 |
| 4 | §6.2 disait le bloc d'un pool « multiple de la page » à un endroit, « arrondi à la page » à un autre ; tenir le multiple exact donnait des blocs de 16 Mio pour un emplacement de 4 100 octets | le bloc prend le nombre d'emplacements qui remplit `block_bytes`, et son allocation s'arrondit à la page | §6.2 |
| 5 | la lecture de la ligne de cache par `raw-cpuid` sur x86 32 bits n'existe qu'avec SSE ; la mémoire physique illisible n'avait pas de valeur de repli | `raw-cpuid` sur x86-64 seulement, sinon la valeur par défaut de la ligne ; mémoire physique illisible : 2 Gio (`FALLBACK_TOTAL_BYTES`), origine `Fallback` et sa raison | §6.3 |
| 6 | hors macOS, les systèmes d'Apple étaient dits « lus » pour la mémoire permise, qu'ils ne donnent pas | origine `Fallback` avec sa raison, comme Windows | §6.3 |
| 7 | sous Linux sans PSI, la règle de secours comparait la mémoire libre de l'hôte aux seuils du conteneur | la mémoire de travail libre du groupe de contrôle quand une limite existe : la limite moins l'usage, cache de fichiers inactif retiré (`inactive_file`), comme la mesurent les outils de conteneurs | §6.3, §6.4 |
| 8 | sous Windows, `memory.huge_pages = on` donnait le refus `memory.huge_pages_unavailable`, alors que mimalloc y sert les grandes pages | une issue sans erreur, « servies par l'allocateur », seulement pour la mémoire de mimalloc, s'il est installé et que ses grandes pages sont demandées ; un tampon direct, projeté hors de mimalloc, rend le refus avec sa raison, comme sous macOS, iOS et Android | §6.7 |
| 9 | une seule version de mimalloc entre dans un processus | si l'option `mimalloc-v2` est allumée quelque part, `auto` et `mimalloc` donnent la version 2, et `memory.info` le dit | §6.7 |
| 10 | `memory.prefault = off` ne peut rien éviter pour les pools : Rust sûr écrit chaque emplacement à la création d'un bloc | dit tel quel ; le réglage vaut pour les arènes et les tampons directs, `Vec` compris | §6.1, §9 |
| 11 | avec `memory.release.on = trim`, seul un vidage de portée `allocator` donnait le coup de pouce | tout vidage, de pression compris, par `nudge_after` | §9 |
| 12 | l'emplacement d'un pool gardait sa génération hors de l'énumération : 8 octets de trop pour tout type aligné sur 8 | la génération vit dans chaque variante de l'emplacement | §6.2 |
