# Le lot `web-target` des crates centrales

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 20 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que le lot `web-target` des crates centrales a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | dans le navigateur (`all(target_arch = "wasm32", target_os = "unknown")`), la date du monde vient d'une source donnée par l'hôte : `UtcClock::set_host_source(read: fn() -> UtcTime) -> bool`, appelée une fois (une seconde source est refusée, la première reste) ; tant qu'aucune n'est donnée, `now()` rend l'époque (`UtcTime(0)`) ; `WallClock::sample` marque alors sa lecture `WallSource::Given`. P8b choisit comment la page lit la date | §3.3, §3.16 point 8, §4 |
| 2 | dans le navigateur, `journal.file` n'ouvre aucun fichier : la demande est refusée et dite dans le journal, par le chemin d'un fichier qu'on ne peut pas ouvrir ; le journal d'une page part vers la console par l'observateur des enregistrements | §3.5, table « Export web » |
| 3 | WASI (WebAssembly hors navigateur) garde l'horloge et les fichiers du système : la condition du navigateur est celle de `MonotonicClock`, pas `target_family = "wasm"` | §3.3, §3.5 |
