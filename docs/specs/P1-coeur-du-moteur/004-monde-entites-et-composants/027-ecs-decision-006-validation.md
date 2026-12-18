# ecs — amendement 6
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 6 (2026-11-23, validé par DEC-233)** : ce que le lot `ecs-L2` (la dérivation) a trouvé. Le
statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `export_catalog(&[&'static TypeDesc], &mut dyn fmt::Write)`, `catalog_fingerprint`, `CatalogFingerprint` et `CATALOG_FORMAT` vivent dans `t3dd_reflect` (`src/catalog.rs`), sans `FrozenTypes`, que `t3dd_reflect` ne peut pas nommer : `ecs-L3` ou `ecs-L8` le branche sur `FrozenTypes`. Les types sont rangés par nom stable, aucune clé n'y entre ; l'empreinte couvre le format, puis le nom, la version et l'empreinte de forme de chaque type. `ecs-L2` écrit ces fichiers de `t3dd_reflect`, avec `src/derive_support.rs` | §3.22.7, §4, §14 |
| 2 | `t3dd_reflect::derive_support`, module caché, donne à la dérivation ce qu'elle ne voit pas dans le texte du type (un `Default`, une unité, un espace couleur, une plage qui tient dans le champ, la grammaire des noms), par des constantes vérifiées à la compilation. Son générique public `DefaultProbe<T>` est une exception écrite à la règle « pas de générique public » : il ne sert qu'à la dérivation | §4 |
| 3 | la syntaxe des motifs (lecture et compilation du sous-ensemble) est dans un fichier à part de `t3dd_reflect`, que la crate de macros compile aussi par `#[path]` pour refuser un motif à la compilation : une seule définition du sous-ensemble, sans code mort ni `expect(dead_code)` ; la recherche reste dans `pattern.rs` (ce fichier de syntaxe retiré par l'amendement 31 point 36 : la lecture et la compilation des motifs vivent seulement dans `t3dd_reflect_macros`, sous `src/pattern/`, et le fichier partagé par `#[path]` est `pattern_tables.rs`, la forme des tables et le réglage) | §3.14, §10 |
| 4 | un champ affiché comme couleur (`editor(display = "color")`) exige un `color_space` ; un espace nommé par le projet (`named:<clé>`) est accepté, sa clé vérifiée à la compilation par `NameKey::new`, constante (`core.md` amendement 18) | §3.14 |
| 5 | attributs : `name` obligatoire, `version` à 1 par défaut, variantes nommées en `snake_case`, type à paramètre refusé, `saved = bool` en plus de la liste du §3.14. `replicate = false` ôte le drapeau ; le sens d'un champ non répliqué se tranche en P9 | §3.14 |
| 6 | `t3dd_reflect` dépend de `t3dd_reflect_macros` et réexporte `#[derive(Reflect)]` : qui dérive ne dépend que de `t3dd_reflect` | §3.1, §4, §10 |
| 7 | les exemples de `reglages.md` s'écrivent `unit = "count(workers)"` ; une borne sur un champ `Rate` passe par la forme qu'en donne `reglages-L2` (le §3.14 n'a pas de plage de cadences) | `reglages.md` |

