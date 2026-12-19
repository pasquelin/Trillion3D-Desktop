# Le second tour de relecture de `core-L4`

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 10 de cette spec.

**Précision (2026-11-20, validé par DEC-233)** : ce que le second tour de relecture de
`core-L4` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | les bornes de `name.max_bytes` et `name.intern_shards` n'étaient écrites qu'à la façade ; `apply_name_settings` acceptait n'importe quelle valeur | la crate porte les bornes, publiques : `settings::NAME_MAX_BYTES_LOWEST` (1), `settings::NAME_MAX_BYTES_HIGHEST` (4096), `rules::INTERN_SHARDS_MIN` (1), avec `INTERN_SHARDS_MAX` (256) ; `apply_name_settings` ramène chaque valeur dans ses bornes ; la façade (L7) déclare les bornes des deux réglages avec ces constantes, sans les réécrire, et refuse une valeur hors bornes avant l'appel | §4, §9 |
| 2 | le compteur des octets de texte, écrit à chaque nouveau nom, partageait sa ligne de cache avec la limite lue à chaque `intern` | le compteur est seul sur sa ligne (`CacheAligned`) : un nouveau nom n'invalide plus la ligne que lisent les autres fils | §3.4 |
| 3 | dépendre de `t3dd_alloc` fait compiler le C de mimalloc pour iOS et Android dans l'étape `mobile-targets` de la CI, qui ne règle aucun compilateur Android | demande au lot d'outillage (`workspace.md` amendement [`007-le-c-des-cibles-de-telephone-dans-la-ci`](../../008-modules-et-compilation/amendements/007-le-c-des-cibles-de-telephone-dans-la-ci.md)) ; rien ne change dans ce design | — |
