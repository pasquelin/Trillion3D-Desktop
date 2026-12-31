# reglages — décision 11
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](001-core-sommaire-et-validation.md)

**Décision 11 (2026-11-23, validé par DEC-233)** : ce que le lot L2 (macros) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | L2 possède aussi, dans `t3dd_settings`, `src/derive_refusals.rs` (compilations refusées, en doctests), `tests/derive_settings.rs` (dérivation réelle : gel, résolution, écriture, publication, zéro allocation), la ligne `#[cfg(doctest)] mod derive_refusals;` de `lib.rs` et `t3dd_settings_macros` dans `public-deps` du manifeste (les tests ne peuvent vivre que là : le graphe refuse un cycle) | §14 |
| 2 | pas de structure imbriquée dérivée : un ensemble a un domaine de plusieurs segments (`domain = "shadow.cascade"`), et un second ensemble remplace la structure imbriquée du §3.3 | §3.3 |
| 3 | le `Default` d'un champ à défaut dérivé tient la valeur de la règle sur une machine sans faits ; si la règle rend une valeur d'un autre genre, le `Default` du type du champ (le type doit l'avoir) | §3.6 |
| 4 | `by_host` : « livré » = `HostProfile::ShippedGame` ; développement et sans affichage prennent la valeur de développement ; le `Default` simple est celui de l'hôte de développement ; une crate qui emploie `by_host` dépend de `t3dd_base` | §3.6 |
| 5 | un `Rate` n'a pas de `range` vérifié à la compilation (pas d'intervalle rationnel dans la réflexion) mais exige son `unit` ; un vecteur des maths exige `range` et `unit` | §3.3 |
| 6 | la longueur d'un nom (`t3dd_base::NAME_MAX_BYTES`) se vérifie à l'ajout de l'ensemble au registre ; la macro vérifie la grammaire par `t3dd_reflect::derive_support::is_name_segment` | §3.3 |
| 7 | syntaxe de la macro, chaque attribut à un champ de `SettingDecl` : `selects = group("…")` ou `free("…")`, `rebuilds = [...]`, `renamed_from = [...]`, `deprecated(replaced_by = "…", removed_in = "…")`, `resource("nom")` pour la cible de rechargement, `domain.field.*` pour un réglage par clé ; un ensemble dit son `domain`, un `group` sur l'ensemble ou sur chaque champ ; `writer`, `sources`, `origin` et une description sont exigés pour chaque réglage | §3.3, §4 |
| 8 | le passage de `own.rs` à la dérivation (la décision 3 (`178-reglages-decision-003-validation.md`) point 8) demandera `extern crate self as t3dd_settings;` | §14 |
| 9 | un ancien nom (`renamed_from`) d'un réglage par clé a la forme `domaine.ancien.*` ; la macro refuse à la compilation un ancien nom par clé sans `.*` final (sans lui, toutes les clés recevraient le même ancien nom et le gel refuserait l'ensemble pour un doublon). Le remplaçant d'un `deprecated` n'a pas cette exigence : un réglage par clé peut être remplacé par un réglage simple | §3.3, §4 |
| 10 | un nom qui n'a qu'un segment (groupe, jeu de clés, `rebuilds`, `selects`, ressource rechargée) se vérifie en entier par `is_name_segment` : un point y est refusé | §3.3 |

